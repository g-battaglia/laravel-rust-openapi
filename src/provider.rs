use crate::{
    ApiRouter, docs,
    routing::{Registry, join},
};
use laravel::{
    container::Registrar,
    foundation::ServiceProvider,
    routing::{Route, Router},
};
use serde_json::{Value, json};
use std::sync::{Arc, OnceLock};

/// An immutable document belonging to the current Laravel application.
#[derive(Clone)]
pub struct OpenApiDocument {
    value: Arc<OnceLock<Value>>,
    pub(crate) schema_path: String,
    pub(crate) docs_path: String,
}
impl OpenApiDocument {
    pub fn value(&self) -> &Value {
        self.value
            .get()
            .expect("documented routes have not been registered")
    }
}

type Routes = fn(&mut ApiRouter<'_>);

/// Opt in once to typed API routes and optional interactive documentation.
pub struct OpenApiServiceProvider {
    title: String,
    version: String,
    prefix: String,
    routes: Routes,
    enabled: bool,
    schema_path: String,
    docs_path: String,
    protect: fn(&mut Route),
    security_schemes: Value,
    security: Value,
}

impl OpenApiServiceProvider {
    pub fn new(title: impl Into<String>, version: impl Into<String>, routes: Routes) -> Self {
        Self {
            title: title.into(),
            version: version.into(),
            prefix: "/api".into(),
            routes,
            enabled: false,
            schema_path: "/openapi.json".into(),
            docs_path: "/docs".into(),
            protect: |_| {},
            security_schemes: json!({}),
            security: json!([]),
        }
    }
    /// Sets Laravel's application-wide API prefix as well as the documented prefix.
    pub fn api_prefix(mut self, value: &str) -> Self {
        self.prefix = join("", value);
        self
    }
    pub fn docs_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn docs_paths(mut self, schema: &str, ui: &str) -> Self {
        self.schema_path = safe_path(schema);
        self.docs_path = safe_path(ui);
        assert!(
            self.docs_path != "/" && self.schema_path != self.docs_path,
            "distinct non-root documentation paths required"
        );
        self
    }
    pub fn protect_docs(mut self, configure: fn(&mut Route)) -> Self {
        self.protect = configure;
        self
    }
    pub fn security(mut self, schemes: Value, requirements: Value) -> Self {
        self.security_schemes = schemes;
        self.security = requirements;
        self
    }
}

impl ServiceProvider for OpenApiServiceProvider {
    fn register(&self, app: &mut Registrar) {
        let document = OpenApiDocument {
            value: Arc::new(OnceLock::new()),
            schema_path: self.schema_path.clone(),
            docs_path: self.docs_path.clone(),
        };
        app.instance(document.clone());
        app.discover(env!("CARGO_CRATE_NAME"));
        let (prefix, routes, title, version, schemes, security) = (
            self.prefix.clone(),
            self.routes,
            self.title.clone(),
            self.version.clone(),
            self.security_schemes.clone(),
            self.security.clone(),
        );
        let value = Arc::clone(&document.value);
        app.routing().api_prefix(&prefix).api(move |router| {
            let mut registry = Registry::default();
            routes(&mut ApiRouter::new(router, &mut registry, prefix));
            let schemas = registry.schemas.components();
            let mut ids = std::collections::HashSet::new();
            for methods in registry.paths.values() {
                for operation in methods.as_object().unwrap().values() {
                    assert!(ids.insert(operation["operationId"].as_str().unwrap()), "duplicate operation ID");
                }
            }
            let schema = json!({"openapi":"3.1.0", "info":{"title":title,"version":version},"paths":registry.paths,"components":{"schemas":schemas,"securitySchemes":schemes},"security":security});
            assert!(value.set(schema).is_ok(), "documented routes registered twice");
        });
        if self.enabled {
            let protect = self.protect;
            app.routing().routes(move |router: &mut Router| {
                protect(router.get(&document.schema_path, docs::schema));
                protect(router.get(&document.docs_path, docs::index));
                protect(router.get(&join(&document.docs_path, "swagger-ui.css"), docs::style));
                protect(router.get(
                    &join(&document.docs_path, "swagger-ui-bundle.js"),
                    docs::bundle,
                ));
                protect(router.get(&join(&document.docs_path, "init.js"), docs::init));
            });
        }
    }
}

fn safe_path(path: &str) -> String {
    assert!(
        path.starts_with('/')
            && path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.'))
            && !path.split('/').any(|part| matches!(part, "." | "..")),
        "documentation paths must be literal local paths"
    );
    join("", path)
}
