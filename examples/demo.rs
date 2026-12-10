use laravel::prelude::*;
use laravel_rust_openapi::{ApiRouter, JsonSchema, OpenApiServiceProvider};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, JsonSchema, laravel::validation::Validate)]
struct CreateArticle {
    title: String,
}

#[derive(Serialize, JsonSchema)]
struct Article {
    id: u64,
    title: String,
}

#[derive(Deserialize, JsonSchema)]
struct ArticlePath {
    id: u64,
}

#[laravel::query]
#[derive(JsonSchema)]
struct Filters {
    page: Option<u32>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(JsonSchema)]
struct Draft {
    title: String,
}

struct Articles;

async fn store(Json(input): Json<CreateArticle>) -> Json<Article> {
    Json(Article {
        id: 1,
        title: input.title,
    })
}
async fn show(
    _: Inject<Articles>,
    Params(path): Params<ArticlePath>,
) -> laravel::Result<Json<Article>> {
    Ok(Json(Article {
        id: path.id,
        title: "Example".into(),
    }))
}
async fn index(Query(filters): Query<Filters>) -> Json<Vec<Article>> {
    Json(vec![Article {
        id: u64::from(filters.page.unwrap_or(1)),
        title: "Example".into(),
    }])
}
async fn draft(Valid(input): Valid<Draft>) -> Json<Article> {
    Json(Article {
        id: 2,
        title: input.title,
    })
}
fn routes(router: &mut ApiRouter<'_>) {
    router.prefix("/v1", |router| {
        router.get("/articles", index);
        router.post("/articles", store);
        router.get("/articles/{id}", show);
        router.post("/drafts", draft);
    });
}
fn main() -> std::process::ExitCode {
    Application::configure()
        .with_providers(|providers| {
            let provider = OpenApiServiceProvider::new("Articles", "1.0.0", routes)
                .schema_enabled(true)
                .docs_enabled(cfg!(feature = "swagger"));
            #[cfg(feature = "redoc")]
            let provider = provider.redoc("/redoc");
            #[cfg(feature = "scalar")]
            let provider = provider.scalar("/scalar");
            providers.add(provider);
        })
        .with_services(|services| {
            services.instance(Articles);
        })
        .run()
}
