use crate::{
    ApiRouter, docs,
    routing::{Registry, join},
};
use laravel::{
    container::Registrar,
    foundation::ServiceProvider,
    routing::{Route, Router},
};
use serde_json::{Map, Value, json};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, OnceLock},
};

/// An immutable document belonging to the current Laravel application.
#[derive(Clone)]
pub struct OpenApiDocument {
    value: Arc<OnceLock<Snapshot>>,
    pub(crate) schema_path: String,
    #[cfg(feature = "swagger")]
    pub(crate) docs_path: String,
    #[cfg(feature = "swagger")]
    ui_enabled: bool,
    #[cfg(feature = "swagger")]
    aliases: Vec<String>,
    paths: Arc<Vec<String>>,
    #[cfg(feature = "redoc")]
    pub(crate) redoc_path: Option<String>,
    #[cfg(feature = "scalar")]
    pub(crate) scalar_path: Option<String>,
}

struct Snapshot {
    value: Value,
    bytes: axum::body::Bytes,
    etag: String,
}

impl Snapshot {
    fn new(value: Value) -> Self {
        use sha2::{Digest, Sha256};
        let bytes = axum::body::Bytes::from(serde_json::to_vec(&value).expect("serialize OpenAPI"));
        use std::fmt::Write;
        let mut etag = String::from("\"");
        for byte in Sha256::digest(&bytes) {
            write!(&mut etag, "{byte:02x}").expect("write to string");
        }
        etag.push('"');
        Self { value, bytes, etag }
    }
}
impl OpenApiDocument {
    pub fn value(&self) -> &Value {
        &self.snapshot().value
    }

    /// Compare documented operations against the final method/path table. Useful
    /// when a hosting application also configures its native router or prefix.
    pub fn check_routes(&self, routes: &laravel::routing::RouteTable) -> Result<(), String> {
        for (path, item) in self.value()["paths"]
            .as_object()
            .ok_or("expected paths object")?
        {
            for method in item
                .as_object()
                .ok_or("invalid path item")?
                .keys()
                .filter(|method| crate::contract::is_method(method))
            {
                let method = method.to_ascii_uppercase();
                if !routes.iter().any(|route| {
                    crate::routing::documented_path(&route.uri) == *path
                        && route.methods.contains(&method)
                }) {
                    return Err(format!(
                        "documented operation {method} {path} is not registered"
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn json_bytes(&self) -> axum::body::Bytes {
        self.snapshot().bytes.clone()
    }

    pub fn etag(&self) -> &str {
        &self.snapshot().etag
    }

    fn snapshot(&self) -> &Snapshot {
        self.value
            .get()
            .expect("documented routes have not been registered")
    }

    /// Paths needed to bootstrap the interactive documentation, suitable for an
    /// application's explicit documentation-only authentication exception.
    pub fn is_documentation_path(&self, path: &str) -> bool {
        self.paths.iter().any(|candidate| candidate == path)
    }
}

type Routes = fn(&mut ApiRouter<'_>);

/// Opt in once to typed API routes and optional interactive documentation.
pub struct OpenApiServiceProvider {
    title: String,
    version: String,
    prefix: String,
    routes: Routes,
    root_routes: Option<Routes>,
    contract: Option<&'static Value>,
    enabled: bool,
    schema_enabled: bool,
    #[cfg(feature = "redoc")]
    redoc_path: Option<String>,
    #[cfg(feature = "scalar")]
    scalar_path: Option<String>,
    schema_path: String,
    docs_path: String,
    aliases: Vec<String>,
    protect: fn(&mut Route),
    security: Option<(Value, Value)>,
    metadata: Map<String, Value>,
    info_metadata: Map<String, Value>,
}

impl OpenApiServiceProvider {
    pub fn new(title: impl Into<String>, version: impl Into<String>, routes: Routes) -> Self {
        Self {
            title: title.into(),
            version: version.into(),
            prefix: "/api".into(),
            routes,
            root_routes: None,
            contract: None,
            enabled: false,
            schema_enabled: false,
            #[cfg(feature = "redoc")]
            redoc_path: None,
            #[cfg(feature = "scalar")]
            scalar_path: None,
            schema_path: "/openapi.json".into(),
            docs_path: "/docs".into(),
            aliases: Vec::new(),
            protect: |_| {},
            security: None,
            metadata: Map::new(),
            info_metadata: Map::new(),
        }
    }
    /// Additional OpenAPI document metadata, such as `servers`, `tags` or `externalDocs`.
    /// Managed fields must be configured through the corresponding provider method.
    pub fn metadata(mut self, key: &str, value: Value) -> Self {
        assert!(
            !matches!(
                key,
                "openapi" | "paths" | "components" | "security" | "info"
            ),
            "managed OpenAPI field {key}"
        );
        self.metadata.insert(key.into(), value);
        self
    }

    /// Additional information fields such as `description`, `contact`, and `license`.
    /// The title and version remain owned by the constructor or imported contract.
    pub fn info_metadata(mut self, key: &str, value: Value) -> Self {
        assert!(
            !matches!(key, "title" | "version"),
            "managed OpenAPI info field {key}"
        );
        self.info_metadata.insert(key.into(), value);
        self
    }

    /// Sets Laravel's application-wide API prefix as well as the documented prefix.
    pub fn api_prefix(mut self, value: &str) -> Self {
        self.prefix = join("", value);
        self
    }
    /// Document additional routes outside the API prefix and middleware group.
    pub fn root_routes(mut self, routes: Routes) -> Self {
        self.root_routes = Some(routes);
        self
    }
    /// Import an existing OpenAPI 3.1 contract. Register its operations with
    /// `contract_get`, `contract_post` or `contract_on`. Missing and additional
    /// operations are rejected; schemas and metadata remain authoritative.
    pub fn with_contract(mut self, document: &'static Value) -> Self {
        self.contract = Some(document);
        self
    }
    pub fn docs_enabled(mut self, enabled: bool) -> Self {
        assert!(
            !enabled || cfg!(feature = "swagger"),
            "enable the swagger Cargo feature"
        );
        self.enabled = enabled;
        self
    }
    /// Serve the bundled ReDoc reference at a local path.
    #[cfg(feature = "redoc")]
    pub fn redoc(mut self, path: &str) -> Self {
        self.redoc_path = Some(safe_path(path));
        self
    }

    /// Serve the bundled Scalar API reference at a local path.
    #[cfg(feature = "scalar")]
    pub fn scalar(mut self, path: &str) -> Self {
        self.scalar_path = Some(safe_path(path));
        self
    }

    /// Expose the JSON endpoint even if the interactive UI is disabled.
    pub fn schema_enabled(mut self, enabled: bool) -> Self {
        self.schema_enabled = enabled;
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
    /// Add a second URL for the same locally served Swagger UI.
    pub fn docs_alias(mut self, alias: &str) -> Self {
        self.aliases.push(safe_path(alias));
        self
    }
    pub fn protect_docs(mut self, configure: fn(&mut Route)) -> Self {
        self.protect = configure;
        self
    }
    /// Configure security explicitly; in imported mode replace protected operations'
    /// schemes, retaining operation-level `security: []` for public endpoints.
    pub fn security(mut self, schemes: Value, requirements: Value) -> Self {
        self.security = Some((schemes, requirements));
        self
    }
    /// Install typed OpenAPI security descriptions. Does not install authentication middleware.
    pub fn security_config(self, security: crate::Security) -> Self {
        let (schemes, requirements) = security.into_parts();
        self.security(schemes, requirements)
    }

    /// Describe alternative API-key header names without embedding actual keys.
    pub fn api_key_headers(self, headers: &[String], anonymous: bool) -> Self {
        let schemes: Map<String, Value> = headers
            .iter()
            .enumerate()
            .map(|(i, name)| {
                (
                    format!("ApiKey{i}"),
                    json!({"type":"apiKey","name":name,"in":"header"}),
                )
            })
            .collect();
        let requirements = if anonymous {
            json!([])
        } else {
            json!(
                schemes
                    .keys()
                    .map(|name| json!({name:[]}))
                    .collect::<Vec<_>>()
            )
        };
        self.security(Value::Object(schemes), requirements)
    }
}

impl ServiceProvider for OpenApiServiceProvider {
    fn register(&self, app: &mut Registrar) {
        let mut paths = Vec::new();
        if self.enabled {
            paths.push(self.docs_path.clone());
            paths.extend(self.aliases.iter().cloned());
            paths.extend(
                ["swagger-ui.css", "swagger-ui-bundle.js", "init.js"]
                    .map(|asset| join(&self.docs_path, asset)),
            );
        }
        #[cfg(feature = "redoc")]
        if let Some(path) = &self.redoc_path {
            paths.extend([path.clone(), join(path, "redoc.js"), join(path, "init.js")]);
        }
        #[cfg(feature = "scalar")]
        if let Some(path) = &self.scalar_path {
            paths.extend([path.clone(), join(path, "scalar.js"), join(path, "init.js")]);
        }
        let has_ui = !paths.is_empty();
        if has_ui {
            paths.push(self.schema_path.clone());
        }
        assert_eq!(
            paths.iter().collect::<std::collections::HashSet<_>>().len(),
            paths.len(),
            "documentation paths collide"
        );
        let document = OpenApiDocument {
            value: Arc::new(OnceLock::new()),
            schema_path: self.schema_path.clone(),
            #[cfg(feature = "swagger")]
            docs_path: self.docs_path.clone(),
            #[cfg(feature = "swagger")]
            ui_enabled: self.enabled,
            #[cfg(feature = "swagger")]
            aliases: self.aliases.clone(),
            paths: Arc::new(paths),
            #[cfg(feature = "redoc")]
            redoc_path: self.redoc_path.clone(),
            #[cfg(feature = "scalar")]
            scalar_path: self.scalar_path.clone(),
        };
        app.instance(document.clone());
        app.discover(env!("CARGO_CRATE_NAME"));
        let registry = Rc::new(RefCell::new(Registry {
            contract: self.contract,
            ..Registry::default()
        }));
        let api_registry = Rc::clone(&registry);
        let (prefix, routes) = (self.prefix.clone(), self.routes);
        app.routing().api_prefix(&prefix).api(move |router| {
            routes(&mut ApiRouter::new(
                router,
                &mut api_registry.borrow_mut(),
                prefix,
            ));
        });
        let (root, title, version, security) = (
            self.root_routes,
            self.title.clone(),
            self.version.clone(),
            self.security.clone(),
        );
        let metadata = self.metadata.clone();
        let info_metadata = self.info_metadata.clone();
        let value = Arc::clone(&document.value);
        // Routing files run in registration order, after final prefix configuration.
        app.routing().routes(move |router| {
            let mut registry=registry.borrow_mut();
            if let Some(routes)=root {routes(&mut ApiRouter::new(router,&mut registry,String::new()));}
            let paths=std::mem::take(&mut registry.paths);
            let mut schema=if let Some(contract)=registry.contract {
                crate::contract::assemble(contract, paths, security).unwrap_or_else(|error| panic!("OpenAPI contract mismatch: {error}"))
            } else {
                let (schemes, security)=security.unwrap_or((json!({}),json!([])));
                json!({"openapi":"3.1.0","info":{"title":title,"version":version},"paths":paths,"components":{"schemas":registry.schemas.components(),"securitySchemes":schemes},"security":security})
            };
            schema.as_object_mut().expect("OpenAPI object").extend(metadata);
            schema["info"].as_object_mut().expect("OpenAPI info object").extend(info_metadata);
            crate::contract::check_ids(&schema).unwrap_or_else(|error|panic!("OpenAPI contract mismatch: {error}"));
            assert!(value.set(Snapshot::new(schema)).is_ok(),"documented routes registered twice");
        });
        if has_ui || self.schema_enabled {
            let protect = self.protect;
            app.routing().routes(move |router: &mut Router| {
                protect(router.get(&document.schema_path, docs::schema));
                #[cfg(feature = "swagger")]
                if document.ui_enabled {
                    protect(router.get(&document.docs_path, docs::index));
                    for alias in &document.aliases {
                        protect(router.get(alias, docs::index));
                    }
                    protect(router.get(&join(&document.docs_path, "swagger-ui.css"), docs::style));
                    protect(router.get(
                        &join(&document.docs_path, "swagger-ui-bundle.js"),
                        docs::bundle,
                    ));
                    protect(router.get(&join(&document.docs_path, "init.js"), docs::init));
                }
                #[cfg(feature = "redoc")]
                if let Some(path) = &document.redoc_path {
                    protect(router.get(path, docs::redoc));
                    protect(router.get(&join(path, "redoc.js"), docs::redoc_bundle));
                    protect(router.get(&join(path, "init.js"), docs::redoc_init));
                }
                #[cfg(feature = "scalar")]
                if let Some(path) = &document.scalar_path {
                    protect(router.get(path, docs::scalar));
                    protect(router.get(&join(path, "scalar.js"), docs::scalar_bundle));
                    protect(router.get(&join(path, "init.js"), docs::scalar_init));
                }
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
