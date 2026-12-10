use laravel::testing::prelude::*;
use laravel_rust_openapi::{ApiRouter, JsonSchema, OpenApiServiceProvider};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Serialize, Deserialize, JsonSchema, laravel::validation::Validate)]
struct Article {
    #[serde(rename = "headline")]
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    subtitle: Option<String>,
    related: Option<Box<Article>>,
}
#[derive(Deserialize, JsonSchema)]
struct Path {
    id: u64,
}
#[laravel::query]
#[derive(JsonSchema)]
struct Filter {
    page: Option<u32>,
}
#[laravel::input]
#[validate(anyone)]
#[derive(JsonSchema)]
struct Draft {
    title: String,
}
struct Service;

mod first {
    #[derive(serde::Serialize, schemars::JsonSchema)]
    pub struct Item {
        pub name: String,
    }
}
mod second {
    #[derive(serde::Serialize, schemars::JsonSchema)]
    pub struct Item {
        pub count: u32,
    }
}
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "Special / model")]
struct Collision {
    default: first::Item,
    other: second::Item,
}
async fn created() -> laravel::http::Created<Collision> {
    laravel::http::Created(Collision {
        default: first::Item {
            name: "test".into(),
        },
        other: second::Item { count: 2 },
    })
}

async fn echo(Json(article): Json<Article>) -> Json<Article> {
    Json(article)
}
async fn show(
    _: Inject<Service>,
    Params(path): Params<Path>,
    Query(filter): Query<Filter>,
) -> laravel::Result<Json<Vec<u64>>> {
    Ok(Json(vec![path.id, u64::from(filter.page.unwrap_or(1))]))
}
async fn draft(Valid(input): Valid<Draft>) -> Json<String> {
    Json(input.title)
}
async fn plain() -> &'static str {
    "hello"
}
fn routes(router: &mut ApiRouter<'_>) {
    router.prefix("/v1", |router| {
        router.post("/articles", echo);
        router.get("/articles/{id}", show);
        router.post("/drafts", draft);
        router.post("/created", created);
    });
}
fn create(enabled: bool, prefix: &'static str) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(move |providers| {
            providers.add(
                OpenApiServiceProvider::new("Articles", "1.0.0", routes)
                    .api_prefix(prefix)
                    .schema_enabled(enabled)
                    .docs_enabled(enabled && cfg!(feature = "swagger")),
            );
        })
        .with_services(|app| {
            app.instance(Service);
        })
        .with_routing(|routing, _| {
            routing.routes(|r| {
                r.get("/plain", plain);
                r.post("/ordinary", echo);
            });
        })
        .create()
}
#[cfg(feature = "swagger")]
#[laravel::http::middleware]
async fn protect(request: Request, next: laravel::http::Next) -> Response {
    if request.header("x-docs-test") == Some("allowed") {
        next.run(request).await
    } else {
        Response::new(StatusCode::FORBIDDEN)
    }
}

#[cfg(feature = "swagger")]
fn protected_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(
                OpenApiServiceProvider::new("Protected", "1", |_| {})
                    .docs_enabled(true)
                    .docs_paths("/spec.json", "/reference")
                    .protect_docs(|route| {
                        route.middleware(protect);
                    }),
            );
        })
        .create()
}

#[cfg(feature = "swagger")]
#[laravel::test(app = protected_app)]
async fn docs_and_assets_use_the_same_middleware(app: Application) {
    for path in [
        "/spec.json",
        "/reference",
        "/reference/init.js",
        "/reference/swagger-ui-bundle.js",
        "/reference/swagger-ui.css",
    ] {
        app.get(path).await.assert_forbidden();
        app.get(path)
            .header("x-docs-test", "allowed")
            .await
            .assert_ok();
    }
    app.get("/docs").await.assert_not_found();
}

fn test_app() -> Application {
    create(true, "/service")
}

#[laravel::test(app = test_app)]
async fn generated_contract_matches_runtime(app: Application) {
    let response = app.get("/openapi.json").await;
    response.assert_ok();
    let doc = response.json();
    app.command("openapi:check").await.assert_successful();
    assert_eq!(doc["openapi"], "3.1.0");
    let paths = doc["paths"].as_object().unwrap();
    let table = app.routes();
    for (path, methods) in paths {
        for method in methods.as_object().unwrap().keys() {
            assert!(
                table
                    .iter()
                    .any(|r| &r.uri == path && r.methods.contains(&method.to_uppercase()))
            );
        }
    }
    assert_eq!(paths.len(), 4);
    assert!(!paths.contains_key("/plain"));
    let post = &doc["paths"]["/service/v1/articles"]["post"];
    let input = &post["requestBody"]["content"]["application/json"]["schema"];
    let output = &post["responses"]["200"]["content"]["application/json"]["schema"];
    assert_ne!(input, output);
    let payload = json!({"headline":"Hello"});
    let expected = json!({"headline":"Hello", "related":null});
    for path in ["/service/v1/articles", "/ordinary"] {
        let result = app.post(path).json(payload.clone()).await;
        result.assert_ok();
        assert_eq!(result.json(), expected);
    }
    validate(&doc, input, &payload);
    validate(&doc, output, &expected);
    let created = app.post("/service/v1/created").await;
    created.assert_status(201);
    validate(
        &doc,
        &paths["/service/v1/created"]["post"]["responses"]["201"]["content"]["application/json"]["schema"],
        &created.json(),
    );
    assert_eq!(
        app.get("/service/v1/articles/9?page=3").await.json(),
        json!([9, 3])
    );
    let params = doc["paths"]["/service/v1/articles/{id}"]["get"]["parameters"]
        .as_array()
        .unwrap();
    assert!(
        params.iter().any(|p| p["name"] == "id"
            && p["required"] == true
            && p["schema"]["type"] == "integer")
    );
    assert!(
        params
            .iter()
            .any(|p| p["name"] == "page" && p["required"] == false)
    );
    app.post("/service/v1/drafts")
        .json(json!({"title":"Draft"}))
        .await
        .assert_ok();
    #[cfg(feature = "swagger")]
    {
        app.get("/docs").await.assert_ok();
        app.get("/docs/swagger-ui.css").await.assert_ok();
        app.get("/docs/swagger-ui-bundle.js").await.assert_ok();
        app.get("/docs/init.js").await.assert_ok();
    }
    let path = std::env::temp_dir().join(format!(
        "laravel-openapi-{}-export.json",
        std::process::id()
    ));
    app.command_args(["openapi:generate", path.to_str().unwrap()])
        .await
        .assert_successful();
    let exported: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(exported, doc);
}

fn validate(doc: &Value, schema: &Value, instance: &Value) {
    let root = json!({"$schema":"https://json-schema.org/draft/2020-12/schema", "components":doc["components"], "allOf":[schema]});
    let validator = jsonschema::validator_for(&root).unwrap();
    assert!(
        validator.is_valid(instance),
        "{}",
        validator
            .iter_errors(instance)
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    );
}

#[laravel::test(app = test_app)]
async fn documents_are_per_app_and_docs_are_opt_in(app: Application) {
    let other = create(false, "/other");
    other.get("/openapi.json").await.assert_not_found();
    other.get("/docs").await.assert_not_found();
    other
        .post("/other/v1/articles")
        .json(json!({"headline":"Other"}))
        .await
        .assert_ok();
    assert!(
        app.get("/openapi.json").await.json()["paths"]
            .get("/other/v1/articles")
            .is_none()
    );
}

fn imported_contract() -> &'static Value {
    static DOC: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    DOC.get_or_init(|| json!({
        "openapi":"3.1.0", "info":{"title":"Imported","version":"1"},
        "paths":{
            "/api/echo":{"post":{"operationId":"echo","security":[{"old":[]}],"requestBody":{"required":true,"content":{"application/json":{"schema":{"type":"object"}}}},"responses":{"200":{"description":"OK"}}}},
            "/health":{"get":{"operationId":"health","security":[],"responses":{"200":{"description":"OK"}}}}
        },"components":{"securitySchemes":{"old":{"type":"apiKey","name":"Old-Key","in":"header"}}}
    }))
}
async fn raw_echo(request: Request) -> Json<Value> {
    Json(serde_json::from_slice(request.content().unwrap().as_ref()).unwrap())
}
fn imported_routes(router: &mut ApiRouter<'_>) {
    router.contract_post("/echo", raw_echo);
}
fn imported_root(router: &mut ApiRouter<'_>) {
    router.contract_get("/health", plain);
}
fn imported_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|p| {
            p.add(
                OpenApiServiceProvider::new("Ignored", "1", imported_routes)
                    .with_contract(imported_contract())
                    .root_routes(imported_root)
                    .schema_enabled(true)
                    .api_key_headers(&["X-Key".into(), "X-Other".into()], false),
            );
        })
        .create()
}
#[laravel::test(app = imported_app)]
async fn imported_contract_uses_actual_routes_and_preserves_metadata(app: Application) {
    let doc = app.get("/openapi.json").await.json();
    assert_eq!(doc["info"], imported_contract()["info"]);
    assert_eq!(
        doc["paths"]["/api/echo"]["post"]["requestBody"],
        imported_contract()["paths"]["/api/echo"]["post"]["requestBody"]
    );
    assert_eq!(
        doc["paths"]["/api/echo"]["post"]["security"],
        json!([{"ApiKey0":[]},{"ApiKey1":[]} ])
    );
    assert_eq!(doc["paths"]["/health"]["get"]["security"], json!([]));
    assert_eq!(
        app.post("/api/echo")
            .json(json!({"message":"hello"}))
            .await
            .json(),
        json!({"message":"hello"})
    );
    app.get("/health").await.assert_ok();
    app.get("/docs").await.assert_not_found();
    for (path, methods) in doc["paths"].as_object().unwrap() {
        for method in methods.as_object().unwrap().keys() {
            assert!(
                app.routes()
                    .iter()
                    .any(|row| row.uri == *path && row.methods.contains(&method.to_uppercase()))
            );
        }
    }
}
#[test]
#[should_panic(expected = "unregistered path /health")]
fn missing_imported_route_fails_configuration() {
    let _app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|p| {
            p.add(
                OpenApiServiceProvider::new("Test", "1", imported_routes)
                    .with_contract(imported_contract()),
            );
        })
        .create();
}
