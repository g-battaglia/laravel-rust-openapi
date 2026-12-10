# Laravel Rust OpenAPI

![Laravel Rust OpenAPI — Your handlers. Your API docs.](https://raw.githubusercontent.com/kerykeion-labs/laravel-rust-openapi/main/docs/banner.png)

[![crates.io](https://img.shields.io/crates/v/laravel-rust-openapi.svg)](https://crates.io/crates/laravel-rust-openapi) [![docs.rs](https://img.shields.io/docsrs/laravel-rust-openapi)](https://docs.rs/laravel-rust-openapi) [![CI](https://github.com/kerykeion-labs/laravel-rust-openapi/actions/workflows/ci.yml/badge.svg)](https://github.com/kerykeion-labs/laravel-rust-openapi/actions/workflows/ci.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**Your handlers. Your API docs.** Code-first OpenAPI and interactive Swagger UI for Laravel for Rust.

An independent, community package that turns typed Laravel handlers into an OpenAPI 3.1 document at route registration time. Inspired by FastAPI, it keeps the API contract close to the code: no endpoint annotations, duplicated route definitions, or handwritten OpenAPI files.

![Swagger UI generated from the example application's typed Laravel handlers](https://raw.githubusercontent.com/kerykeion-labs/laravel-rust-openapi/main/docs/swagger-ui.png)

- Generate request and response schemas from Rust types with Schemars.
- Register real Laravel routes through a lightweight, opt-in `ApiRouter`.
- Serve interactive Swagger UI locally or export the same OpenAPI document from the CLI.
- Install through a Laravel service provider without modifying or forking the framework.

Experimental, targeting Laravel for Rust 0.3.0. Not an official Laravel package.

## Usage

Add the package to your Laravel for Rust 0.3.0 application:

```sh
cargo add laravel-rust-openapi@0.0.4
cargo add schemars@1.2
cargo add serde --features derive
```

DTOs use `JsonSchema` for schema generation and the usual Laravel and Serde traits for HTTP handling.

Use ordinary Laravel handler signatures:

```rust
use laravel::prelude::*;
use laravel_rust_openapi::{ApiRouter, JsonSchema, OpenApiServiceProvider};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, JsonSchema, laravel::validation::Validate)]
struct CreateArticle { title: String }

#[derive(Serialize, JsonSchema)]
struct Article { id: u64, title: String }

async fn store(Json(input): Json<CreateArticle>) -> Json<Article> {
    Json(Article { id: 1, title: input.title })
}

fn routes(router: &mut ApiRouter<'_>) {
    router.post("/articles", store);
}

fn main() -> std::process::ExitCode {
    Application::configure()
        .with_providers(|providers| {
            providers.add(OpenApiServiceProvider::new("Articles", "1.0.0", routes)
                .docs_enabled(true));
        })
        .run()
}
```

The real route is `POST /api/articles`. There is no request/response declaration per route. `JsonSchema` supplies schema information unavailable through Rust's runtime reflection. Use `#[derive(JsonSchema)]` on DTOs and their nested types; Serde controls their wire representation.

Try the complete demo from this repository:

```sh
cargo run --locked --example demo -- serve --host 127.0.0.1 --port 8000
```

Open `http://127.0.0.1:8000/docs`. The document is available at `/openapi.json`; export it without a server with `cargo run --locked --example demo -- openapi:generate openapi.json`.

## Supported contracts

- `Json<T>`, `Valid<T>`, `ValidRequest<T>`, `Query<T>`, `Params<T>`; `Inject<T>` is not an HTTP parameter.
- `Json<T>`, `Created<T>`, `NoContent`, `Result<T, E>`, text, and dynamic status/response types. Result errors and arbitrary statuses have a generic default response unless overridden.
- Nested models, arrays, enums, nullable fields and Serde renames. Request and response schemas have separate component namespaces because serialization and deserialization may differ.
- Native Laravel API middleware group and nested prefixes via `router.prefix("/v1", |router| { ... })`. `api_prefix` configures the application's API prefix; do not separately override it with Laravel's `Routing::api_prefix`. Ordinary undocumented routes can use the native Laravel router.
- Optional per-route `summary`, `description`, `tags`, `operation_id`, `response`, `security` overrides and `route()` for Laravel middleware. Global security schemes/requirements are configured explicitly on the provider, not inferred from middleware. The provider enables docs only when `.docs_enabled(true)` is set; use `.protect_docs(|route| { ... })` to apply a middleware to every docs route and asset. `.docs_paths("/spec.json", "/reference")` changes the URLs.
- Custom extractors/response types can implement `ApiInput`/`ApiOutput` with the schema registry.

## Model macros and typed responses (0.0.3)

The default `macros` feature combines Laravel's input/query attributes with Schemars. Laravel still owns authorization and validation. You do not need a separate declaration of the endpoint's request or response schema:

```rust
use laravel::prelude::*;
use laravel_rust_openapi::{self as openapi, ApiRouter};

#[openapi::input]
#[validate(anyone)]
struct CreateArticle {
    #[validate(required, max_length(255))]
    title: String,
}

#[openapi::output]
struct Article {
    id: u64,
    title: String,
}

async fn store(Valid(input): Valid<CreateArticle>) -> laravel::http::Created<Article> {
    laravel::http::Created(Article { id: 1, title: input.title })
}

fn routes(router: &mut ApiRouter<'_>) {
    router.post("/articles", store);
}
```

The macros work with a renamed package dependency and re-export the schema and serialization derives. Literal length, collection and numeric bounds and string choices can be reflected; dynamic rules, database constraints and authorization still belong to your application. For non-inferable rules, use explicit Schemars metadata. Schema generation describes canonical input shapes, not every coercion Laravel accepts.

`JsonResponse<STATUS, T>` and `ApiResult<T, E>` document static body/status alternatives, while ordinary `Result` continues to document unknown errors generically. `Form<T>` and `Multipart<T>` use Laravel's validation; `Header<Name, T>` and `Cookie<Name, T>` use an explicit `ParameterName` and `FromStr`. For uploaded files use `#[schemars(with = "openapi::BinaryFile")]` on a Laravel `UploadedFile` field (or the corresponding `Option` or `Vec` marker).

## Additional typed HTTP contracts

Use `OptionalHeader<Name, T>` or `OptionalCookie<Name, T>` when a parameter may be absent. Invalid present values are rejected rather than treated as absent. `TextBody` accepts UTF-8 `text/plain`; `BinaryBody` accepts `application/octet-stream`. Both use Laravel's bounded body reader. `JsonStream` documents both plain and keyed arrays; override its schema when the key or item type is known.

Group documentation with `router.tagged(&["articles"], |router| { ... })` and `router.secured(requirements, |router| { ... })`. Inner groups and explicit route metadata take precedence. These methods change documentation only. Use native Laravel middleware to enforce authentication. Document-level `metadata` and `info_metadata` on the provider accept explicit OpenAPI values.

## Optional documentation renderers

By default the crate includes Swagger UI. Add the `redoc` and/or `scalar` Cargo features and call `.redoc("/redoc")` or `.scalar("/scalar")` on the provider. The UI and its assets are served locally. The JSON document is cached as shared bytes with an ETag; HTTP and CLI use the same document. For a schema-only build, use `default-features = false` and `.schema_enabled(true)`. Use `openapi:check` to compare the generated specification with the finalized Laravel route table.

## Existing OpenAPI contracts

Migrating an API with an established public contract? Import its OpenAPI 3.1 document instead of replacing its detailed schemas with generic JSON inferred from raw handlers. Register every documented operation once through `contract_get`, `contract_post`, or `contract_on`.

```rust
use laravel::prelude::*;
use laravel_rust_openapi::{ApiRouter, OpenApiServiceProvider};
use serde_json::Value;
use std::sync::OnceLock;

fn contract() -> &'static Value {
    static CONTRACT: OnceLock<Value> = OnceLock::new();
    CONTRACT.get_or_init(|| serde_json::from_str(include_str!("openapi.json")).unwrap())
}

async fn store(request: Request) -> Json<Value> {
    Json(serde_json::from_slice(request.content().unwrap().as_ref()).unwrap())
}

fn routes(router: &mut ApiRouter<'_>) {
    router.contract_post("/articles", store);
}

// In with_providers:
// providers.add(OpenApiServiceProvider::new("Articles", "1.0.0", routes)
//     .with_contract(contract())
//     .docs_enabled(true));
```

The imported contract must describe the final route paths, including the API prefix. The package rejects missing, extra, and duplicate documented operations at registration, preserves the imported schemas and metadata, and uses the same document for Swagger and the CLI. It does not validate raw handler payloads against the document; the application still owns runtime validation. Referenced path items are not supported. Typed and imported modes are separate; the normal `get`/`post` methods remain code-first.

Use `.root_routes(...)` for documented routes outside the API group, `.schema_enabled(true)` to expose JSON without Swagger UI, and `.docs_alias(...)` for an additional Swagger URL. `.api_key_headers(&headers, anonymous)` describes alternate API-key headers while preserving public operations in an imported contract. Real authentication remains the application's responsibility. When you deliberately enable anonymous documentation, `OpenApiDocument::is_documentation_path` identifies only the UI, its local assets, and its specification URL.

## Limitations

Laravel 0.3 exposes the compiled route table but not typed handler signatures through it. The opt-in `ApiRouter` wrapper collects type metadata at registration time while delegating the actual route to Laravel. It does not implement an HTTP server or run handlers to discover schemas. The provider owns the documented API prefix; do not change it independently. The package expects named struct query/path parameters and at most one body extractor. The optional DTO macros translate supported literal rules; the plain Schemars derive does not infer Laravel rules. Raw requests, arbitrary model bindings, custom extractors and dynamic response media/status need explicit metadata or imported contracts. Authentication cannot be deduced reliably from types. Opaque routes can remain on the ordinary Laravel router.

| Capability | Documented automatically | Explicit metadata or limitation |
|---|---|---|
| JSON and typed models | Serde/Schemars, literal macro bounds | Dynamic and conditional validation, coercion |
| Query and path | Named structs | Complex query serialization and model binding |
| Form, multipart, headers, cookies | Opt-in typed adapters | File constraints and opaque request bodies |
| Responses | JSON, static status, HTML, SSE, JSON streams | Dynamic media/status, custom errors, response headers |
| Dependency injection and auth | Internal Laravel dependencies omitted | Security requirements are metadata only |
| Routing | Typed methods, prefixes and imported operations | Domain-specific routes and opaque handlers |
| Documentation | Swagger, optional ReDoc/Scalar, cached JSON and CLI | Renderer-specific customization |

Migrating from 0.0.2 requires no DTO rewrite. Existing typed routes and imported contracts remain supported; invalid local references, duplicate operation IDs and unknown security requirements are now diagnosed. Enable additional UI features only if wanted. See [CHANGELOG.md](CHANGELOG.md).

See [upstream proposal](UPSTREAM.md) for the path toward native integration. Feedback and contributions are welcome via [GitHub Issues](https://github.com/kerykeion-labs/laravel-rust-openapi/issues) or [Discussions](https://github.com/kerykeion-labs/laravel-rust-openapi/discussions).

Swagger UI 5.32.6 assets are bundled from the upstream distribution provided by `utoipa-swagger-ui-vendored 0.2.0`. Their Apache-2.0 license and notice are in `assets/`. The UI does not contact a remote validator or load a CDN. Library code is MIT.
