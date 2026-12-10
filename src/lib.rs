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
mod operation;
mod provider;
mod routing;
mod schema;

pub use operation::{ApiHandler, ApiInput, ApiOutput, Operation};
pub use provider::{OpenApiDocument, OpenApiServiceProvider};
pub use routing::{ApiRouter, DocumentedRoute};
pub use schema::Schemas;
pub use schemars::JsonSchema;
