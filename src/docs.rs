use crate::{OpenApiDocument, routing::join};
use laravel::{
    console::{Console, command},
    container::Inject,
    http::{Json, Response},
};
use serde_json::Value;

pub async fn schema(document: Inject<OpenApiDocument>) -> Json<Value> {
    Json(document.value().clone())
}

pub async fn index(document: Inject<OpenApiDocument>) -> Response {
    let css = join(&document.docs_path, "swagger-ui.css");
    let bundle = join(&document.docs_path, "swagger-ui-bundle.js");
    let init = join(&document.docs_path, "init.js");
    Response::new(format!("<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>API documentation</title><link rel=\"stylesheet\" href=\"{css}\"></head><body><div id=\"swagger-ui\"></div><script src=\"{bundle}\"></script><script src=\"{init}\"></script></body></html>"))
        .with_header("content-type", "text/html; charset=utf-8")
}

pub async fn bundle() -> Response {
    Response::new(include_str!("../assets/swagger-ui-bundle.js"))
        .with_header("content-type", "application/javascript; charset=utf-8")
}
pub async fn style() -> Response {
    Response::new(include_str!("../assets/swagger-ui.css"))
        .with_header("content-type", "text/css; charset=utf-8")
}
pub async fn init(document: Inject<OpenApiDocument>) -> Response {
    let url = serde_json::to_string(&document.schema_path).expect("valid string");
    Response::new(format!("SwaggerUIBundle({{dom_id: '#swagger-ui',url:{url},validatorUrl:null,queryConfigEnabled:false,persistAuthorization:false}});"))
        .with_header("content-type","application/javascript; charset=utf-8")
}

/// Export the application's generated OpenAPI JSON document.
#[command("openapi:generate")]
pub async fn generate(
    path: String,
    document: Inject<OpenApiDocument>,
    console: &mut Console,
) -> laravel::Result<()> {
    let bytes = serde_json::to_vec_pretty(document.value()).map_err(laravel::Error::from)?;
    std::fs::write(&path, bytes).map_err(laravel::Error::from)?;
    console.success(format!("OpenAPI written to {path}"));
    Ok(())
}
