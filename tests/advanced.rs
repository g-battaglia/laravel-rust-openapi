use laravel::http::{Download, JsonStream, Streamed, sse::EventStream};
use laravel::testing::prelude::*;
use laravel_rust_openapi::{ApiRouter, JsonSchema, OpenApiServiceProvider};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Node<T> {
    Leaf { value: T },
    Branch { children: Vec<Node<T>> },
}

#[derive(Deserialize, Serialize, JsonSchema)]
struct Tree {
    #[serde(rename = "rootNode")]
    root: Node<String>,
    #[serde(default)]
    labels: Vec<String>,
}

async fn tree() -> Json<Tree> {
    Json(Tree {
        root: Node::Branch {
            children: vec![Node::Leaf {
                value: "sample".into(),
            }],
        },
        labels: vec![],
    })
}

async fn download() -> Download {
    Download::new("example.txt", "sample content")
}

async fn stream() -> Streamed {
    Streamed::channel(async |sender| {
        sender.send("first").await?;
        sender.send("second").await?;
        Ok(())
    })
}

async fn json_stream() -> JsonStream {
    JsonStream::new(laravel::stream::stream! {
        yield 1;
        yield 2;
    })
}

async fn events() -> EventStream {
    EventStream::channel(async |sender| {
        sender.send("sample event").await?;
        Ok(())
    })
}

fn routes(router: &mut ApiRouter<'_>) {
    router.get("/tree", tree);
    router.get("/download", download);
    router.get("/stream", stream);
    router.get("/json-stream", json_stream);
    router.get("/events", events);
}

fn test_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers
                .add(OpenApiServiceProvider::new("Advanced", "1", routes).schema_enabled(true));
        })
        .create()
}

#[laravel::test(app = test_app)]
async fn recursive_generic_tagged_schema_matches_runtime(app: Application) {
    let doc = app.get("/openapi.json").await.json();
    let response = app.get("/api/tree").await;
    response.assert_ok();
    let schema = &doc["paths"]["/api/tree"]["get"]["responses"]["200"]["content"]["application/json"]
        ["schema"];
    let root = json!({"components":doc["components"],"allOf":[schema]});
    let validator = jsonschema::validator_for(&root).unwrap();
    assert!(validator.is_valid(&response.json()));
    assert!(!validator.is_valid(&json!({"rootNode":{"kind":"leaf","value":42},"labels":[]})));
}

#[laravel::test(app = test_app)]
async fn downloads_and_streams_keep_native_runtime(app: Application) {
    let doc = app.get("/openapi.json").await.json();
    app.get("/api/download")
        .await
        .assert_ok()
        .assert_header_contains("content-disposition", "example.txt");
    app.get("/api/stream")
        .await
        .assert_ok()
        .assert_header_contains("content-type", "text/plain");
    let response = app.get("/api/json-stream").await;
    response
        .assert_ok()
        .assert_header_contains("content-type", "application/json");
    assert_eq!(response.json(), json!([1, 2]));
    app.get("/api/events")
        .await
        .assert_ok()
        .assert_header_contains("content-type", "text/event-stream");
    let paths = &doc["paths"];
    assert!(
        paths["/api/download"]["get"]["responses"]
            .get("default")
            .is_some()
    );
    assert!(
        paths["/api/stream"]["get"]["responses"]
            .get("default")
            .is_some()
    );
    assert_eq!(
        paths["/api/json-stream"]["get"]["responses"]["200"]["content"]["application/json"]["schema"]
            ["type"],
        "array"
    );
    assert!(
        paths["/api/events"]["get"]["responses"]["200"]["content"]
            .get("text/event-stream")
            .is_some()
    );
}
