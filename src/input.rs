//! Opt-in HTTP extractors whose input format is explicit in the signature.
use crate::{ApiInput, Operation, Schemas};
use axum::{
    extract::{FromRequest, FromRequestParts},
    http::request::Parts,
};
use laravel::{
    http::{Request, StatusCode},
    validation::ValidatesRequest,
};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::{marker::PhantomData, str::FromStr};

/// A Laravel-validated URL-encoded form.
pub struct Form<T>(pub T);
/// A Laravel-validated multipart form. Laravel owns uploaded files and their lifetime.
pub struct Multipart<T>(pub T);

fn require_media(request: &Request, expected: &str) -> laravel::Result<()> {
    let actual = request
        .header("content-type")
        .and_then(|header| header.split(';').next())
        .map(str::trim);
    if actual.is_some_and(|actual| actual.eq_ignore_ascii_case(expected)) {
        Ok(())
    } else {
        Err(laravel::Error::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            std::io::Error::other("Unsupported body media type"),
        ))
    }
}

macro_rules! form {
    ($name:ident, $media:literal) => {
        impl<T: DeserializeOwned + ValidatesRequest + Send> FromRequest<()> for $name<T> {
            type Rejection = laravel::Error;
            async fn from_request(request: axum::extract::Request, state: &()) -> Result<Self, Self::Rejection> {
                let request = Request::from_request(request, state).await?;
                require_media(&request, $media)?;
                Ok(Self(request.validate().await?))
            }
        }
        impl<T: JsonSchema> ApiInput for $name<T> {
            fn describe(op: &mut Operation, schemas: &mut Schemas) {
                op.body($media, schemas.input::<T>(), true);
                op.response("415", json!({"description":"Unsupported media type"}));
                op.response("422", json!({"description":"Validation failed"}));
            }
        }
    };
}
form!(Form, "application/x-www-form-urlencoded");
form!(Multipart, "multipart/form-data");

/// The wire name of a single parameter. Use a zero-sized type to declare this once.
pub trait ParameterName {
    const NAME: &'static str;
}

/// Required typed HTTP header. Implement `ParameterName` for its name.
pub struct Header<N, T>(pub T, PhantomData<N>);

/// Optional typed HTTP header; malformed or repeated values still produce HTTP 400.
pub struct OptionalHeader<N, T>(pub Option<T>, PhantomData<N>);

/// Optional typed cookie; malformed values still produce HTTP 400.
pub struct OptionalCookie<N, T>(pub Option<T>, PhantomData<N>);

/// Raw body with `application/octet-stream`, read using Laravel's body limits.
pub struct BinaryBody(pub axum::body::Bytes);

/// UTF-8 body with `text/plain`, read using Laravel's body limits.
pub struct TextBody(pub String);

fn invalid_input(message: &'static str) -> laravel::Error {
    laravel::Error::new(StatusCode::BAD_REQUEST, std::io::Error::other(message))
}

impl FromRequest<()> for BinaryBody {
    type Rejection = laravel::Error;
    async fn from_request(
        request: axum::extract::Request,
        state: &(),
    ) -> Result<Self, Self::Rejection> {
        let request = Request::from_request(request, state).await?;
        require_media(&request, "application/octet-stream")?;
        Ok(Self(
            request
                .content()
                .cloned()
                .ok_or_else(|| invalid_input("Missing binary body"))?,
        ))
    }
}
impl ApiInput for BinaryBody {
    fn describe(op: &mut Operation, _: &mut Schemas) {
        op.body(
            "application/octet-stream",
            json!({"type":"string","format":"binary"}),
            true,
        );
        describe_raw_errors(op);
    }
}
impl FromRequest<()> for TextBody {
    type Rejection = laravel::Error;
    async fn from_request(
        request: axum::extract::Request,
        state: &(),
    ) -> Result<Self, Self::Rejection> {
        let request = Request::from_request(request, state).await?;
        require_media(&request, "text/plain")?;
        let bytes = request
            .content()
            .ok_or_else(|| invalid_input("Missing text body"))?;
        let text =
            std::str::from_utf8(bytes).map_err(|_| invalid_input("Invalid UTF-8 text body"))?;
        Ok(Self(text.to_owned()))
    }
}
impl ApiInput for TextBody {
    fn describe(op: &mut Operation, _: &mut Schemas) {
        op.body("text/plain", json!({"type":"string"}), true);
        describe_raw_errors(op);
    }
}
fn describe_raw_errors(op: &mut Operation) {
    op.response("400", json!({"description":"Invalid body"}));
    op.response("413", json!({"description":"Body too large"}));
    op.response("415", json!({"description":"Unsupported media type"}));
}

/// Required cookie decoded using Laravel's own cookie parser.
pub struct Cookie<N, T>(pub T, PhantomData<N>);

fn parse_cookie<N: ParameterName, T: FromStr>(parts: &Parts) -> laravel::Result<Option<T>> {
    let mut request = axum::extract::Request::new(axum::body::Body::empty());
    *request.headers_mut() = parts.headers.clone();
    Request::from_http(request)
        .cookie(N::NAME)
        .map(|value| value.parse().map_err(|_| invalid_input("Invalid cookie")))
        .transpose()
}
fn parse_header<N: ParameterName, T: FromStr>(parts: &Parts) -> laravel::Result<Option<T>> {
    let mut values = parts.headers.get_all(N::NAME).iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(invalid_input("Repeated header"));
    }
    value
        .to_str()
        .ok()
        .and_then(|value| value.parse().ok())
        .map(Some)
        .ok_or_else(|| invalid_input("Invalid header"))
}

macro_rules! optional_parameter {
    ($name:ident, $parser:ident, $location:literal) => {
        impl<N: ParameterName, T: FromStr> FromRequestParts<()> for $name<N,T> {
            type Rejection = laravel::Error;
            async fn from_request_parts(parts: &mut Parts, _: &()) -> Result<Self, Self::Rejection> {
                Ok(Self($parser::<N,T>(parts)?, PhantomData))
            }
        }
        impl<N: ParameterName, T: JsonSchema> ApiInput for $name<N,T> {
            fn describe(op: &mut Operation, schemas: &mut Schemas) {
                op.parameter(json!({"name":N::NAME,"in":$location,"required":false,"schema":schemas.input::<T>()}));
                op.response("400", json!({"description":"Invalid parameter"}));
            }
        }
    };
}
optional_parameter!(OptionalHeader, parse_header, "header");
optional_parameter!(OptionalCookie, parse_cookie, "cookie");
impl<N: ParameterName, T: FromStr> FromRequestParts<()> for Cookie<N, T> {
    type Rejection = laravel::Error;
    async fn from_request_parts(parts: &mut Parts, _: &()) -> Result<Self, Self::Rejection> {
        Ok(Self(
            parse_cookie::<N, T>(parts)?.ok_or_else(|| invalid_input("Missing cookie"))?,
            PhantomData,
        ))
    }
}
impl<N: ParameterName, T: JsonSchema> ApiInput for Cookie<N, T> {
    fn describe(op: &mut Operation, schemas: &mut Schemas) {
        op.parameter(
            json!({"name":N::NAME,"in":"cookie","required":true,"schema":schemas.input::<T>()}),
        );
        op.response("400", json!({"description":"Missing or invalid cookie"}));
    }
}

/// Schema-only representation of a Laravel uploaded file. Use `#[schemars(with = "BinaryFile")]`
/// on an `UploadedFile` field, or the corresponding `Option`/`Vec` of this marker.
pub struct BinaryFile;
impl JsonSchema for BinaryFile {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "BinaryFile".into()
    }
    fn inline_schema() -> bool {
        true
    }
    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        json!({"type":"string","format":"binary"})
            .try_into()
            .expect("binary file schema")
    }
}
impl<N: ParameterName, T: FromStr> FromRequestParts<()> for Header<N, T> {
    type Rejection = laravel::Error;
    async fn from_request_parts(parts: &mut Parts, _: &()) -> Result<Self, Self::Rejection> {
        Ok(Self(
            parse_header::<N, T>(parts)?.ok_or_else(|| invalid_input("Missing header"))?,
            PhantomData,
        ))
    }
}
impl<N: ParameterName, T: JsonSchema> ApiInput for Header<N, T> {
    fn describe(op: &mut Operation, schemas: &mut Schemas) {
        op.parameter(
            json!({"name":N::NAME,"in":"header","required":true,"schema":schemas.input::<T>()}),
        );
        op.response("400", json!({"description":"Missing or invalid header"}));
    }
}
