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

/// Required cookie decoded using Laravel's own cookie parser.
pub struct Cookie<N, T>(pub T, PhantomData<N>);
impl<N: ParameterName, T: FromStr> FromRequestParts<()> for Cookie<N, T> {
    type Rejection = laravel::Error;
    async fn from_request_parts(parts: &mut Parts, _: &()) -> Result<Self, Self::Rejection> {
        // Middleware has already decrypted cookies when appropriate. A header-only
        // request preserves those values without consuming the real request body.
        let mut request = axum::extract::Request::new(axum::body::Body::empty());
        *request.headers_mut() = parts.headers.clone();
        let request = Request::from_http(request);
        request
            .cookie(N::NAME)
            .and_then(|value| value.parse().ok())
            .map(|value| Self(value, PhantomData))
            .ok_or_else(|| {
                laravel::Error::new(
                    StatusCode::BAD_REQUEST,
                    std::io::Error::other("Missing or invalid cookie"),
                )
            })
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
        let mut values = parts.headers.get_all(N::NAME).iter();
        let value = values
            .next()
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok());
        match (value, values.next()) {
            (Some(value), None) => Ok(Self(value, PhantomData)),
            _ => Err(laravel::Error::new(
                StatusCode::BAD_REQUEST,
                std::io::Error::other("Missing or invalid header"),
            )),
        }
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
