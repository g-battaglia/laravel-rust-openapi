//! DTO attributes combining Laravel validation and Schemars derives.
use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote};
use syn::{DeriveInput, Expr, Meta, Token, parse_macro_input, punctuated::Punctuated};

fn package_path() -> syn::Result<Tokens> {
    match crate_name("laravel-rust-openapi") {
        Ok(FoundCrate::Name(name)) => {
            let name = format_ident!("{name}");
            Ok(quote!(::#name))
        }
        // The library also aliases itself for use in examples and doctests.
        Ok(FoundCrate::Itself) => Ok(quote!(::laravel_rust_openapi)),
        Err(error) => Err(syn::Error::new(proc_macro2::Span::call_site(), error)),
    }
}

#[proc_macro_attribute]
pub fn input(args: TokenStream, item: TokenStream) -> TokenStream {
    expand(args, item, Kind::Input)
}
#[proc_macro_attribute]
pub fn query(args: TokenStream, item: TokenStream) -> TokenStream {
    expand(args, item, Kind::Query)
}
#[proc_macro_attribute]
pub fn output(args: TokenStream, item: TokenStream) -> TokenStream {
    expand(args, item, Kind::Output)
}

#[derive(Clone, Copy)]
enum Kind {
    Input,
    Query,
    Output,
}

fn expand(args: TokenStream, item: TokenStream, kind: Kind) -> TokenStream {
    let item = parse_macro_input!(item as DeriveInput);
    expand_item(args.into(), item, kind)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn expand_item(args: Tokens, mut item: DeriveInput, kind: Kind) -> syn::Result<Tokens> {
    let path = package_path()?;
    let schemars_path = format!("{}::__private::schemars", path.to_string().replace(' ', ""));
    let serde_path = format!("{}::__private::serde", path.to_string().replace(' ', ""));
    if !matches!(kind, Kind::Input) && !args.is_empty() {
        return Err(syn::Error::new_spanned(args, "unexpected macro arguments"));
    }
    if !matches!(kind, Kind::Output) {
        let syn::Data::Struct(data) = &mut item.data else {
            return Err(syn::Error::new_spanned(
                &item.ident,
                "Laravel input/query requires a struct",
            ));
        };
        for field in &mut data.fields {
            translate_rules(field)?;
        }
    }
    // Laravel owns its Deserialize/Validate expansion. Avoid adding a second
    // JsonSchema derive when the user has already declared one.
    let has_schema_derive = item
        .attrs
        .iter()
        .filter(|a| a.path().is_ident("derive"))
        .any(|a| {
            a.parse_args_with(Punctuated::<syn::Path, Token![,]>::parse_terminated)
                .is_ok_and(|paths| {
                    paths
                        .iter()
                        .any(|p| p.segments.last().is_some_and(|s| s.ident == "JsonSchema"))
                })
        });
    if !has_schema_derive {
        item.attrs
            .push(syn::parse_quote!(#[derive(#path::JsonSchema)]));
        item.attrs
            .push(syn::parse_quote!(#[schemars(crate = #schemars_path)]));
    }
    let attr = match kind {
        Kind::Input => quote!(#[::laravel::input(#args)]),
        Kind::Query => quote!(#[::laravel::query]),
        Kind::Output => {
            quote!(#[derive(#path::__private::serde::Serialize)] #[serde(crate = #serde_path)])
        }
    };
    Ok(quote!(#attr #item))
}

// Only map rules whose canonical JSON semantics match Schemars. Laravel still
// executes the original rules; unsupported/dynamic rules are not converted.
fn translate_rules(field: &mut syn::Field) -> syn::Result<()> {
    let plain_string = matches!(&field.ty, syn::Type::Path(path) if path.path.segments.last().is_some_and(|segment| segment.ident == "String" && matches!(segment.arguments, syn::PathArguments::None)));
    let attrs = &mut field.attrs;
    // Explicit schema constraints are authoritative. Avoid duplicate Schemars
    // attributes or applying inferred validation to a custom wire schema.
    if attrs
        .iter()
        .filter(|attr| attr.path().is_ident("schemars"))
        .any(|attr| {
            attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                .is_ok_and(|items| {
                    items.iter().any(|item| {
                        [
                            "with",
                            "schema_with",
                            "transform",
                            "extend",
                            "length",
                            "range",
                        ]
                        .iter()
                        .any(|name| item.path().is_ident(name))
                    })
                })
        })
    {
        return Ok(());
    }
    let mut allowed = None;
    let mut min_length: Option<Expr> = None;
    let mut max_length: Option<Expr> = None;
    let mut min_value: Option<Expr> = None;
    let mut max_value: Option<Expr> = None;
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("validate")) {
        let Meta::List(list) = &attr.meta else {
            continue;
        };
        // Laravel permits arbitrary expressions in custom rule syntax. Do not
        // reject syntax that only Laravel understands or attempt to execute it.
        let Ok(rules) = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
        else {
            continue;
        };
        for rule in rules {
            let Meta::List(rule) = rule else {
                continue;
            };
            if plain_string && rule.path.is_ident("one_of") {
                if let Ok(values) =
                    rule.parse_args_with(Punctuated::<syn::LitStr, Token![,]>::parse_terminated)
                {
                    let values: Vec<_> = values.into_iter().collect();
                    if !values.is_empty() {
                        allowed = Some(values);
                    }
                }
                continue;
            }
            let target = if rule.path.is_ident("min_length") || rule.path.is_ident("min_items") {
                &mut min_length
            } else if rule.path.is_ident("max_length") || rule.path.is_ident("max_items") {
                &mut max_length
            } else if rule.path.is_ident("min_value") {
                &mut min_value
            } else if rule.path.is_ident("max_value") {
                &mut max_value
            } else {
                continue;
            };
            if let Ok(value) = syn::parse2::<Expr>(rule.tokens)
                && (matches!(&value, Expr::Lit(lit) if matches!(lit.lit, syn::Lit::Int(_) | syn::Lit::Float(_)))
                    || matches!(&value, Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Neg(_)) && matches!(&*unary.expr, Expr::Lit(lit) if matches!(lit.lit, syn::Lit::Int(_) | syn::Lit::Float(_)))))
            {
                *target = Some(value);
            }
        }
    }
    if let Some(values) = allowed {
        attrs.push(syn::parse_quote!(#[schemars(extend("enum" = [#(#values),*]))]));
    }
    for (kind, min, max) in [
        ("length", min_length, max_length),
        ("range", min_value, max_value),
    ] {
        let kind = format_ident!("{kind}");
        let min = min.map(|v| quote!(min = #v));
        let max = max.map(|v| quote!(max = #v));
        match (min, max) {
            (Some(min), Some(max)) => attrs.push(syn::parse_quote!(#[schemars(#kind(#min, #max))])),
            (Some(bound), None) | (None, Some(bound)) => {
                attrs.push(syn::parse_quote!(#[schemars(#kind(#bound))]))
            }
            _ => {}
        }
    }
    Ok(())
}
