use laravel::http::{Download, JsonStream, Streamed, sse::EventStream};
use laravel::testing::prelude::*;
use laravel_rust_openapi::{
    ApiRouter, BinaryBody, JsonSchema, OpenApiServiceProvider, OptionalCookie, OptionalHeader,
    ParameterName, TextBody,
};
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

async fn keyed_stream() -> JsonStream {
    JsonStream::new(laravel::stream::stream! { yield 1; }).key("items")
}

async fn events() -> EventStream {
    EventStream::channel(async |sender| {
        sender.send("sample event").await?;
        Ok(())
    })
}

struct Count;
impl ParameterName for Count {
    const NAME: &'static str = "x-count";
}
struct Page;
impl ParameterName for Page {
    const NAME: &'static str = "page";
}
async fn text(
    header: OptionalHeader<Count, u32>,
    cookie: OptionalCookie<Page, u32>,
    TextBody(text): TextBody,
) -> Json<serde_json::Value> {
    Json(json!({"header":header.0,"cookie":cookie.0,"text":text}))
}
async fn binary(BinaryBody(bytes): BinaryBody) -> Json<usize> {
    Json(bytes.len())
}
fn routes(router: &mut ApiRouter<'_>) {
    router.post("/text", text);
    router.post("/binary", binary);
    router.get("/tree", tree);
    router.get("/download", download);
    router.get("/stream", stream);
    router.get("/json-stream", json_stream);
    router.get("/keyed-stream", keyed_stream);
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
async fn explicit_body_and_optional_parameters(app: Application) {
    let doc = app.get("/openapi.json").await.json();
    let operation = &doc["paths"]["/api/text"]["post"];
    assert!(
        operation["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["required"] == false)
    );
    assert_eq!(
        operation["requestBody"]["content"]["text/plain"]["schema"]["type"],
        "string"
    );
    let response = app
        .post("/api/text")
        .header("content-type", "text/plain")
        .body("hello")
        .await;
    response.assert_ok();
    assert_eq!(
        response.json(),
        json!({"header":null,"cookie":null,"text":"hello"})
    );
    let response = app
        .post("/api/text")
        .header("content-type", "text/plain; charset=utf-8")
        .header("x-count", "9")
        .cookie("page", "2")
        .body("hello")
        .await;
    response.assert_ok();
    assert_eq!(
        response.json(),
        json!({"header":9,"cookie":2,"text":"hello"})
    );
    app.post("/api/text")
        .header("content-type", "text/plain")
        .header("x-count", "invalid")
        .body("hello")
        .await
        .assert_status(400);
    app.post("/api/text")
        .header("content-type", "text/plain")
        .cookie("page", "invalid")
        .body("hello")
        .await
        .assert_status(400);
    app.post("/api/text")
        .json(json!({}))
        .await
        .assert_status(415);
    let response = app
        .post("/api/binary")
        .header("content-type", "application/octet-stream")
        .body("hello")
        .await;
    response.assert_ok();
    assert_eq!(response.json(), json!(5));
    assert_eq!(
        doc["paths"]["/api/binary"]["post"]["requestBody"]["content"]["application/octet-stream"]["schema"]
            ["format"],
        "binary"
    );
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
    let keyed = app.get("/api/keyed-stream").await;
    keyed.assert_ok();
    assert_eq!(keyed.json(), json!({"items":[1]}));
    for (path, body) in [
        ("/api/json-stream", response.json()),
        ("/api/keyed-stream", keyed.json()),
    ] {
        let schema =
            &paths[path]["get"]["responses"]["200"]["content"]["application/json"]["schema"];
        assert!(jsonschema::validator_for(schema).unwrap().is_valid(&body));
    }
    assert!(
        paths["/api/events"]["get"]["responses"]["200"]["content"]
            .get("text/event-stream")
            .is_some()
    );
}
