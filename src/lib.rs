//! Generate OpenAPI 3.1 from Laravel Rust route registrations and handler types.
//!
//! Opaque request extractors are not silently converted to invented schemas:
//!
//! ```compile_fail
//! use laravel::prelude::*;
//! use laravel_rust_openapi::ApiRouter;
//! async fn opaque(_: Request) -> Json<String> { Json("ok".into()) }
//! fn routes(router: &mut ApiRouter<'_>) {
//!     router.post("/opaque", opaque);
//! }
//! ```
mod contract;
mod docs;
mod input;
mod operation;
mod provider;
mod response;
mod routing;
mod schema;
mod security;

pub use input::{
    BinaryBody, BinaryFile, Cookie, Form, Header, Multipart, OptionalCookie, OptionalHeader,
    ParameterName, TextBody,
};
pub use operation::{ApiHandler, ApiInput, ApiOutput, Operation};
pub use provider::{OpenApiDocument, OpenApiServiceProvider};
pub use response::{ApiResult, JsonResponse};
pub use routing::{ApiRouter, DocumentedRoute};
pub use schema::Schemas;
pub use schemars::JsonSchema;
pub use security::{KeyLocation, OAuthFlows, Security, SecurityRequirement, SecurityScheme};

#[cfg(feature = "macros")]
pub use laravel_rust_openapi_macros::{input, output, query};

#[doc(hidden)]
pub mod __private {
    pub use schemars;
    pub use serde;
}
