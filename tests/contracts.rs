use laravel::testing::prelude::*;
use laravel_rust_openapi::{
    ApiRouter, OAuthFlows, OpenApiServiceProvider, Security, SecurityRequirement, SecurityScheme,
};

async fn text() -> &'static str {
    "ok"
}
fn routes(router: &mut ApiRouter<'_>) {
    use laravel::http::Method;
    router.tagged(&["outer"], |router| {
        router.on_many(&[Method::GET, Method::POST], "/both", text);
        router.secured(json!([]), |router| {
            router.tagged(&["inner"], |router| {
                router.get("/public", text);
                router.get("/override", text).tags(&["explicit"]);
            });
        });
    });
}
fn test_app() -> Application {
    let security = Security::new()
        .scheme("bearer", SecurityScheme::bearer(Some("JWT")))
        .scheme(
            "oauth",
            SecurityScheme::oauth2(OAuthFlows::new().authorization_code(
                "https://example.invalid/authorize",
                "https://example.invalid/token",
                &[("read", "Read")],
            )),
        )
        .alternative(
            SecurityRequirement::new()
                .scheme("bearer", &[])
                .scheme("oauth", &["read"]),
        );
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|p| {
            p.add(
                OpenApiServiceProvider::new("Test", "1", routes)
                    .schema_enabled(true)
                    .security_config(security)
                    .metadata("servers", json!([{"url":"/"}]))
                    .info_metadata("description", json!("Test contract")),
            );
        })
        .create()
}
#[laravel::test(app = test_app)]
async fn multi_method_and_security_metadata_match_registered_operations(app: Application) {
    let response = app.get("/openapi.json").await;
    response.assert_ok();
    let doc = response.json();
    assert_eq!(doc["security"], json!([{"bearer":[],"oauth":["read"]}]));
    assert_eq!(doc["servers"], json!([{"url":"/"}]));
    assert_eq!(doc["info"]["description"], "Test contract");
    assert_eq!(doc["paths"]["/api/public"]["get"]["security"], json!([]));
    assert!(doc["paths"]["/api/both"].get("get").is_some());
    assert!(doc["paths"]["/api/both"].get("post").is_some());
    assert_eq!(doc["paths"]["/api/both"]["post"]["tags"], json!(["outer"]));
    assert_eq!(doc["paths"]["/api/public"]["get"]["tags"], json!(["inner"]));
    assert_eq!(
        doc["paths"]["/api/override"]["get"]["tags"],
        json!(["explicit"])
    );
    app.get("/api/both").await.assert_ok();
    app.post("/api/both").await.assert_ok();
    app.command("openapi:check").await.assert_successful();
}
#[test]
#[should_panic(expected = "unknown security scheme")]
fn bad_security_metadata_is_rejected() {
    let _ = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|p| {
            p.add(
                OpenApiServiceProvider::new("Test", "1", routes)
                    .security(json!({}), json!([{"missing":[]}])),
            );
        })
        .create();
}
#[test]
#[should_panic(expected = "unresolved local reference")]
fn bad_reference_is_rejected() {
    fn broken(router: &mut ApiRouter<'_>) {
        router
            .get("/bad", text)
            .response("200", json!({"$ref":"#/components/responses/Missing"}));
    }
    let _ = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|p| {
            p.add(OpenApiServiceProvider::new("Test", "1", broken));
        })
        .create();
}
#[laravel::test(app = test_app)]
async fn check_reports_prefix_mismatch(_: Application) {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|p| {
            p.add(OpenApiServiceProvider::new("Test", "1", routes).schema_enabled(true));
        })
        .with_routing(|r, _| {
            r.api_prefix("/actual");
        })
        .create();
    app.command("openapi:check").await.assert_failed();
}
