#![cfg(feature = "macros")]
use laravel::testing::prelude::*;
use laravel_rust_openapi::{self as openapi, ApiRouter, OpenApiServiceProvider};

#[openapi::input]
#[validate(anyone)]
struct CreateArticle {
    #[validate(required, max_length(5), one_of("short", "draft", "ééééé"))]
    title: String,
    #[validate(min_value(1), max_value(10))]
    rating: u32,
}

#[openapi::input]
#[derive(openapi::JsonSchema)]
#[validate(anyone)]
struct ExplicitSchema {
    #[validate(required, max_length(5))]
    #[schemars(length(min = 1, max = 5))]
    title: String,
}

#[test]
fn existing_schema_derive_and_constraints_are_preserved() {
    let schema = schemars::schema_for!(ExplicitSchema).to_value();
    assert_eq!(schema["properties"]["title"]["minLength"], 1);
    assert_eq!(schema["properties"]["title"]["maxLength"], 5);
}

#[openapi::query]
struct Filters {
    page: Option<u32>,
}

#[openapi::output]
struct Article {
    title: String,
    rating: u32,
}

async fn store(Valid(input): Valid<CreateArticle>) -> laravel::http::Created<Article> {
    laravel::http::Created(Article {
        title: input.title,
        rating: input.rating,
    })
}
async fn query(Query(filters): Query<Filters>) -> Json<u32> {
    Json(filters.page.unwrap_or(1))
}
struct RequestNumber;
impl openapi::ParameterName for RequestNumber {
    const NAME: &'static str = "x-number";
}
async fn submitted(
    number: openapi::Header<RequestNumber, u32>,
    openapi::Form(input): openapi::Form<CreateArticle>,
) -> openapi::ApiResult<openapi::JsonResponse<202, Article>, openapi::JsonResponse<409, String>> {
    if number.0 == 0 {
        openapi::ApiResult::Err(openapi::JsonResponse("duplicate".into()))
    } else {
        openapi::ApiResult::Ok(openapi::JsonResponse(Article {
            title: input.title,
            rating: input.rating,
        }))
    }
}
async fn multipart(openapi::Multipart(input): openapi::Multipart<CreateArticle>) -> Json<String> {
    Json(input.title)
}
#[openapi::input]
#[validate(anyone)]
struct Upload {
    #[schemars(with = "openapi::BinaryFile")]
    file: laravel::http::UploadedFile,
}
struct Theme;
impl openapi::ParameterName for Theme {
    const NAME: &'static str = "theme";
}
async fn cookie(value: openapi::Cookie<Theme, String>) -> Json<String> {
    Json(value.0)
}
async fn upload(openapi::Multipart(input): openapi::Multipart<Upload>) -> Json<u64> {
    Json(input.file.size())
}
fn routes(router: &mut ApiRouter<'_>) {
    router.post("/articles", store);
    router.get("/articles", query);
    router.post("/form", submitted);
    router.post("/multipart", multipart);
    router.post("/upload", upload);
    router.get("/cookie", cookie);
}
fn test_app() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|p| {
            p.add(OpenApiServiceProvider::new("Test", "1", routes).schema_enabled(true));
        })
        .create()
}

#[laravel::test(app = test_app)]
async fn macro_constraints_match_runtime(app: Application) {
    let response = app.get("/openapi.json").await;
    response
        .assert_ok()
        .assert_header("cache-control", "private, no-cache");
    let etag = response.header("etag").unwrap();
    app.get("/openapi.json")
        .header("if-none-match", etag)
        .await
        .assert_status(304)
        .assert_header("etag", etag);
    let doc = response.json();
    let fields = &doc["components"]["schemas"]["Input_CreateArticle"]["properties"];
    assert_eq!(fields["title"]["maxLength"], 5);
    assert_eq!(fields["title"]["enum"], json!(["short", "draft", "ééééé"]));
    assert_eq!(fields["rating"]["minimum"], 1);
    assert_eq!(fields["rating"]["maximum"], 10);
    app.post("/api/articles")
        .json(json!({"title":"short","rating":5}))
        .await
        .assert_status(201);
    app.post("/api/articles")
        .json(json!({"title":"too long","rating":5}))
        .await
        .assert_status(422);
    app.post("/api/articles")
        .json(json!({"title":"short","rating":11}))
        .await
        .assert_status(422);
    app.post("/api/articles")
        .json(json!({"title":"other","rating":5}))
        .await
        .assert_status(422);
    app.post("/api/articles")
        .json(json!({"title":"ééééé","rating":5}))
        .await
        .assert_status(201);
    assert_eq!(app.get("/api/articles?page=3").await.json(), json!(3));
    let post = &doc["paths"]["/api/form"]["post"];
    assert!(
        post["requestBody"]["content"]
            .get("application/x-www-form-urlencoded")
            .is_some()
    );
    assert!(post["responses"].get("202").is_some());
    assert!(post["responses"].get("409").is_some());
    let response = app
        .post("/api/form")
        .header("x-number", "1")
        .header("content-type", "application/x-www-form-urlencoded")
        .body("title=short&rating=5")
        .await;
    response.assert_status(202);
    assert_eq!(response.json()["title"], "short");
    app.post("/api/form")
        .header("x-number", "0")
        .header("content-type", "application/x-www-form-urlencoded")
        .body("title=short&rating=5")
        .await
        .assert_status(409);
    app.post("/api/form")
        .header("x-number", "1")
        .json(json!({"title":"short","rating":5}))
        .await
        .assert_status(415);
    app.post("/api/form")
        .header("content-type", "application/x-www-form-urlencoded")
        .body("title=short&rating=5")
        .await
        .assert_status(400);
    let body = "--test\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nshort\r\n--test\r\nContent-Disposition: form-data; name=\"rating\"\r\n\r\n5\r\n--test--\r\n";
    let result = app
        .post("/api/multipart")
        .header("content-type", "multipart/form-data; boundary=test")
        .body(body)
        .await;
    result.assert_ok();
    assert_eq!(result.json(), json!("short"));
    let upload_body = "--test\r\nContent-Disposition: form-data; name=\"file\"; filename=\"test.txt\"\r\nContent-Type: text/plain\r\n\r\nhello\r\n--test--\r\n";
    let upload = app
        .post("/api/upload")
        .header("content-type", "multipart/form-data; boundary=test")
        .body(upload_body)
        .await;
    upload.assert_ok();
    assert_eq!(upload.json(), json!(5));
    assert_eq!(
        doc["components"]["schemas"]["Input_Upload"]["properties"]["file"]["format"],
        "binary"
    );
    assert_eq!(
        app.get("/api/cookie").cookie("theme", "dark").await.json(),
        json!("dark")
    );
}
