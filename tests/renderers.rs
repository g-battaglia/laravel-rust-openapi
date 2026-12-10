#![cfg(any(feature = "redoc", feature = "scalar"))]
use laravel::testing::prelude::*;
use laravel_rust_openapi::{ApiRouter, OpenApiServiceProvider};

async fn index() -> Json<String> {
    Json("hello".into())
}
fn routes(router: &mut ApiRouter<'_>) {
    router.get("/message", index);
}
#[laravel::http::middleware]
async fn protect(request: Request, next: laravel::http::Next) -> Response {
    if request.header("x-test") == Some("allowed") {
        next.run(request).await
    } else {
        Response::new(StatusCode::FORBIDDEN)
    }
}
fn test_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|p| {
            let provider =
                OpenApiServiceProvider::new("Renderer test", "1", routes).protect_docs(|r| {
                    r.middleware(protect);
                });
            #[cfg(feature = "redoc")]
            let provider = provider.redoc("/redoc");
            #[cfg(feature = "scalar")]
            let provider = provider.scalar("/scalar");
            p.add(provider);
        })
        .create()
}
#[laravel::test(app = test_app)]
async fn renderers_and_assets_share_the_protected_schema(app: Application) {
    let mut paths = vec!["/openapi.json"];
    #[cfg(feature = "redoc")]
    paths.extend(["/redoc", "/redoc/redoc.js", "/redoc/init.js"]);
    #[cfg(feature = "scalar")]
    paths.extend(["/scalar", "/scalar/scalar.js", "/scalar/init.js"]);
    for path in paths {
        app.get(path).await.assert_forbidden();
        app.get(path).header("x-test", "allowed").await.assert_ok();
    }
    assert_eq!(app.get("/api/message").await.json(), json!("hello"));
    app.get("/docs")
        .header("x-test", "allowed")
        .await
        .assert_not_found();
}
