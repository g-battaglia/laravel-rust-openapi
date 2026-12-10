use crate::OpenApiDocument;
#[cfg(any(feature = "swagger", feature = "redoc", feature = "scalar"))]
use crate::routing::join;
use laravel::{
    console::{Console, command},
    container::Inject,
    http::{Request, Response, StatusCode},
};
pub async fn schema(document: Inject<OpenApiDocument>, request: Request) -> Response {
    let etag = document.etag();
    let fresh = request
        .headers()
        .get_all("if-none-match")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .any(|value| {
            value
                .split(',')
                .map(str::trim)
                .any(|tag| tag == "*" || tag.strip_prefix("W/").unwrap_or(tag) == etag)
        });
    let response = if fresh {
        Response::default().with_status(StatusCode::NOT_MODIFIED)
    } else {
        Response::from_http(axum::http::Response::new(axum::body::Body::from(
            document.json_bytes(),
        )))
        .with_header("content-type", "application/json")
    };
    response
        .with_header("etag", etag)
        .with_header("cache-control", "private, no-cache")
}

#[cfg(feature = "swagger")]
pub async fn index(document: Inject<OpenApiDocument>) -> Response {
    let css = join(&document.docs_path, "swagger-ui.css");
    let bundle = join(&document.docs_path, "swagger-ui-bundle.js");
    let init = join(&document.docs_path, "init.js");
    Response::new(format!("<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>API documentation</title><link rel=\"stylesheet\" href=\"{css}\"></head><body><div id=\"swagger-ui\"></div><script src=\"{bundle}\"></script><script src=\"{init}\"></script></body></html>"))
        .with_header("content-type", "text/html; charset=utf-8")
}

#[cfg(any(feature = "swagger", feature = "redoc", feature = "scalar"))]
fn static_asset(bytes: &'static [u8], media_type: &'static str) -> Response {
    Response::from_http(axum::http::Response::new(axum::body::Body::from(
        axum::body::Bytes::from_static(bytes),
    )))
    .with_header("content-type", media_type)
    .with_header("cache-control", "private, no-cache")
}

#[cfg(feature = "swagger")]
pub async fn bundle() -> Response {
    static_asset(
        include_bytes!("../assets/swagger-ui-bundle.js"),
        "application/javascript; charset=utf-8",
    )
}
#[cfg(feature = "swagger")]
pub async fn style() -> Response {
    static_asset(
        include_bytes!("../assets/swagger-ui.css"),
        "text/css; charset=utf-8",
    )
}
#[cfg(feature = "swagger")]
pub async fn init(document: Inject<OpenApiDocument>) -> Response {
    let url = serde_json::to_string(&document.schema_path).expect("valid string");
    Response::new(format!("SwaggerUIBundle({{dom_id: '#swagger-ui',url:{url},validatorUrl:null,queryConfigEnabled:false,persistAuthorization:false}});"))
        .with_header("content-type","application/javascript; charset=utf-8")
}

#[cfg(any(feature = "redoc", feature = "scalar"))]
fn reference_page(path: &str, bundle: Option<&str>) -> Response {
    let script = bundle
        .map(|file| format!("<script src=\"{}\"></script>", join(path, file)))
        .unwrap_or_default();
    let init = join(path, "init.js");
    Response::new(format!("<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>API reference</title></head><body style=\"margin:0\"><div id=\"reference\"></div>{script}<script type=\"module\" src=\"{init}\"></script></body></html>"))
        .with_header("content-type","text/html; charset=utf-8")
}

#[cfg(feature = "redoc")]
pub async fn redoc(document: Inject<OpenApiDocument>) -> Response {
    reference_page(
        document.redoc_path.as_deref().expect("registered ReDoc"),
        None,
    )
}
#[cfg(feature = "redoc")]
pub async fn redoc_bundle() -> Response {
    static_asset(
        include_bytes!("../assets/redoc/redoc.js"),
        "application/javascript; charset=utf-8",
    )
}
#[cfg(feature = "redoc")]
pub async fn redoc_init(document: Inject<OpenApiDocument>) -> Response {
    let url = serde_json::to_string(&document.schema_path).expect("valid string");
    let bundle = serde_json::to_string(&join(
        document.redoc_path.as_deref().expect("registered ReDoc"),
        "redoc.js",
    ))
    .expect("valid string");
    Response::new(format!("import {{init}} from {bundle}; init({url},{{disableTelemetry:true,theme:{{typography:{{fontFamily:'system-ui, sans-serif',headings:{{fontFamily:'system-ui, sans-serif'}}}}}}}},document.getElementById('reference'));"))
        .with_header("content-type","application/javascript; charset=utf-8")
}
#[cfg(feature = "scalar")]
pub async fn scalar(document: Inject<OpenApiDocument>) -> Response {
    reference_page(
        document.scalar_path.as_deref().expect("registered Scalar"),
        Some("scalar.js"),
    )
}
#[cfg(feature = "scalar")]
pub async fn scalar_bundle() -> Response {
    static_asset(
        include_bytes!("../assets/scalar/scalar.js"),
        "application/javascript; charset=utf-8",
    )
}
#[cfg(feature = "scalar")]
pub async fn scalar_init(document: Inject<OpenApiDocument>) -> Response {
    let url = serde_json::to_string(&document.schema_path).expect("valid string");
    Response::new(format!("Scalar.createApiReference('#reference',{{url:{url},telemetry:false,proxyUrl:'',hideClientButton:true}});"))
        .with_header("content-type","application/javascript; charset=utf-8")
}

/// Compare documented operations with Laravel's finalized route table.
#[command("openapi:check")]
pub async fn check(
    app: &laravel::Application,
    document: Inject<OpenApiDocument>,
    console: &mut Console,
) -> laravel::Result<()> {
    document.check_routes(app.routes()).map_err(|error| {
        laravel::Error::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            std::io::Error::other(error),
        )
    })?;
    console.success("OpenAPI contract matches registered routes");
    Ok(())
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
