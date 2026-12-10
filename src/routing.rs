use crate::{ApiHandler, Schemas};
use laravel::{
    http::{IntoMiddleware, Method},
    routing::{Handler, Route, Router},
};
use serde_json::{Map, Value, json};

#[derive(Default)]
pub(crate) struct Registry {
    pub schemas: Schemas,
    pub paths: Map<String, Value>,
    pub contract: Option<&'static Value>,
}

/// Register documented endpoints on Laravel's actual router.
pub struct ApiRouter<'a> {
    router: &'a mut Router,
    registry: &'a mut Registry,
    prefix: String,
}

impl<'a> ApiRouter<'a> {
    pub(crate) fn new(router: &'a mut Router, registry: &'a mut Registry, prefix: String) -> Self {
        Self {
            router,
            registry,
            prefix,
        }
    }

    pub fn prefix(&mut self, prefix: &str, routes: impl FnOnce(&mut ApiRouter<'_>)) {
        let full = join(&self.prefix, prefix);
        let registry = &mut *self.registry;
        self.router
            .prefix(prefix)
            .group(|router| routes(&mut ApiRouter::new(router, registry, full)));
    }

    /// Apply documentation tags to each operation registered in the group.
    /// Explicit operation tags take precedence.
    pub fn tagged(&mut self, tags: &[&str], routes: impl FnOnce(&mut ApiRouter<'_>)) {
        self.group_metadata("tags", json!(tags), routes);
    }

    /// Describe security for each operation registered in the group; middleware remains explicit.
    pub fn secured(&mut self, requirements: Value, routes: impl FnOnce(&mut ApiRouter<'_>)) {
        self.group_metadata("security", requirements, routes);
    }

    fn group_metadata(&mut self, key: &str, value: Value, routes: impl FnOnce(&mut ApiRouter<'_>)) {
        let before: std::collections::HashSet<_> = self
            .registry
            .paths
            .iter()
            .flat_map(|(path, item)| {
                item.as_object().into_iter().flat_map(move |methods| {
                    methods
                        .keys()
                        .map(move |method| (path.clone(), method.clone()))
                })
            })
            .collect();
        routes(self);
        for (path, item) in &mut self.registry.paths {
            for (method, operation) in item.as_object_mut().expect("path item object") {
                if !before.contains(&(path.clone(), method.clone())) && operation.get(key).is_none()
                {
                    operation[key] = value.clone();
                }
            }
        }
    }

    pub fn middleware(
        &mut self,
        middleware: impl IntoMiddleware,
        routes: impl FnOnce(&mut ApiRouter<'_>),
    ) {
        let prefix = self.prefix.clone();
        let registry = &mut *self.registry;
        self.router
            .middleware(middleware)
            .group(|router| routes(&mut ApiRouter::new(router, registry, prefix)));
    }

    /// Apply a native middleware exclusion to the enclosed documented routes.
    pub fn without_middleware<M: 'static>(&mut self, routes: impl FnOnce(&mut ApiRouter<'_>)) {
        let prefix = self.prefix.clone();
        let registry = &mut *self.registry;
        self.router
            .without_middleware::<M>()
            .group(|router| routes(&mut ApiRouter::new(router, registry, prefix)));
    }

    /// Use Laravel's normal scoped model bindings for this group.
    pub fn scope_bindings(&mut self, routes: impl FnOnce(&mut ApiRouter<'_>)) {
        let prefix = self.prefix.clone();
        let registry = &mut *self.registry;
        self.router
            .scope_bindings()
            .group(|router| routes(&mut ApiRouter::new(router, registry, prefix)));
    }

    pub fn head<H, T, A>(&mut self, path: &str, handler: H) -> DocumentedRoute<'_>
    where
        H: Handler<T> + ApiHandler<A>,
        T: 'static,
    {
        self.on(Method::HEAD, path, handler)
    }

    pub fn trace<H, T, A>(&mut self, path: &str, handler: H) -> DocumentedRoute<'_>
    where
        H: Handler<T> + ApiHandler<A>,
        T: 'static,
    {
        self.on(Method::TRACE, path, handler)
    }

    pub fn get<H, T, A>(&mut self, path: &str, handler: H) -> DocumentedRoute<'_>
    where
        H: Handler<T> + ApiHandler<A>,
        T: 'static,
    {
        self.on(Method::GET, path, handler)
    }
    pub fn post<H, T, A>(&mut self, path: &str, handler: H) -> DocumentedRoute<'_>
    where
        H: Handler<T> + ApiHandler<A>,
        T: 'static,
    {
        self.on(Method::POST, path, handler)
    }
    pub fn put<H, T, A>(&mut self, path: &str, handler: H) -> DocumentedRoute<'_>
    where
        H: Handler<T> + ApiHandler<A>,
        T: 'static,
    {
        self.on(Method::PUT, path, handler)
    }
    pub fn patch<H, T, A>(&mut self, path: &str, handler: H) -> DocumentedRoute<'_>
    where
        H: Handler<T> + ApiHandler<A>,
        T: 'static,
    {
        self.on(Method::PATCH, path, handler)
    }
    pub fn delete<H, T, A>(&mut self, path: &str, handler: H) -> DocumentedRoute<'_>
    where
        H: Handler<T> + ApiHandler<A>,
        T: 'static,
    {
        self.on(Method::DELETE, path, handler)
    }
    pub fn options<H, T, A>(&mut self, path: &str, handler: H) -> DocumentedRoute<'_>
    where
        H: Handler<T> + ApiHandler<A>,
        T: 'static,
    {
        self.on(Method::OPTIONS, path, handler)
    }

    /// Register a handler using the imported contract for its documented shape.
    /// This is explicit because raw requests and responses cannot be inferred.
    pub fn contract_get<H, T>(&mut self, path: &str, handler: H) -> DocumentedRoute<'_>
    where
        H: Handler<T>,
        T: 'static,
    {
        self.contract_on(Method::GET, path, handler)
    }

    pub fn contract_post<H, T>(&mut self, path: &str, handler: H) -> DocumentedRoute<'_>
    where
        H: Handler<T>,
        T: 'static,
    {
        self.contract_on(Method::POST, path, handler)
    }

    pub fn contract_on<H, T>(
        &mut self,
        method: Method,
        path: &str,
        handler: H,
    ) -> DocumentedRoute<'_>
    where
        H: Handler<T>,
        T: 'static,
    {
        let method_name = method.as_str().to_ascii_lowercase();
        assert!(
            crate::contract::is_method(&method_name),
            "method cannot be represented in OpenAPI"
        );
        let (path_key, _) = normalize_path(&join(&self.prefix, path));
        let contract = self
            .registry
            .contract
            .expect("contract routes require an imported OpenAPI document");
        let operation = contract["paths"]
            .get(&path_key)
            .and_then(|item| item.get(&method_name))
            .filter(|value| value.is_object())
            .unwrap_or_else(|| {
                panic!("missing imported OpenAPI operation: {method_name} {path_key}")
            })
            .clone();
        self.register(method, path, path_key, operation, handler)
    }

    /// Register several methods in one native Laravel route. Documentation is emitted per method.
    pub fn on_many<H, T, A>(&mut self, methods: &[Method], path: &str, handler: H) -> &mut Route
    where
        H: Handler<T> + ApiHandler<A>,
        T: 'static,
    {
        assert!(!methods.is_empty(), "at least one method is required");
        for method in methods {
            let (path_key, operation) = self.describe::<H, A>(method, path);
            let entries = self
                .registry
                .paths
                .entry(path_key)
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .unwrap();
            assert!(
                entries
                    .insert(method.as_str().to_ascii_lowercase(), operation)
                    .is_none(),
                "duplicate documented operation"
            );
        }
        self.router.on(methods, path, handler)
    }

    pub fn any<H, T, A>(&mut self, path: &str, handler: H) -> &mut Route
    where
        H: Handler<T> + ApiHandler<A>,
        T: 'static,
    {
        self.on_many(
            &[
                Method::GET,
                Method::POST,
                Method::PUT,
                Method::PATCH,
                Method::DELETE,
                Method::OPTIONS,
            ],
            path,
            handler,
        )
    }

    pub fn on<H, T, A>(&mut self, method: Method, path: &str, handler: H) -> DocumentedRoute<'_>
    where
        H: Handler<T> + ApiHandler<A>,
        T: 'static,
    {
        let (path_key, value) = self.describe::<H, A>(&method, path);
        self.register(method, path, path_key, value, handler)
    }

    fn describe<H: ApiHandler<A>, A>(&mut self, method: &Method, path: &str) -> (String, Value) {
        assert!(
            self.registry.contract.is_none(),
            "use contract_get/contract_post/contract_on in imported-contract mode"
        );
        let method_name = method.as_str().to_ascii_lowercase();
        assert!(
            matches!(
                method_name.as_str(),
                "get" | "post" | "put" | "patch" | "delete" | "options" | "head" | "trace"
            ),
            "method cannot be represented in OpenAPI"
        );
        let (path_key, path_parameters) = normalize_path(&join(&self.prefix, path));
        let mut op = H::describe(&mut self.registry.schemas);
        for parameter in &op.parameters {
            if parameter["in"] == "path" {
                assert!(
                    path_parameters.iter().any(|p| parameter["name"] == *p),
                    "Params field does not appear in {path_key}"
                );
            }
        }
        for name in path_parameters {
            if !op
                .parameters
                .iter()
                .any(|p| p["in"] == "path" && p["name"] == name)
            {
                op.parameters.push(
                    json!({"in":"path","name":name,"required":true,"schema":{"type":"string"}}),
                );
            }
        }
        let mut value =
            json!({"operationId":format!("{method_name} {path_key}"), "responses": op.responses});
        if let Some(body) = op.body {
            value["requestBody"] = body;
        }
        if !op.parameters.is_empty() {
            value["parameters"] = json!(op.parameters);
        }
        (path_key, value)
    }

    fn register<H, T>(
        &mut self,
        method: Method,
        path: &str,
        path_key: String,
        value: Value,
        handler: H,
    ) -> DocumentedRoute<'_>
    where
        H: Handler<T>,
        T: 'static,
    {
        let method_name = method.as_str().to_ascii_lowercase();
        let methods = self
            .registry
            .paths
            .entry(path_key)
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .unwrap();
        assert!(
            !methods.contains_key(&method_name),
            "duplicate documented operation"
        );
        let operation = methods.entry(method_name).or_insert(value);
        let route = self.router.on(&[method], path, handler);
        DocumentedRoute { route, operation }
    }
}

/// Optional documentation overrides, with access to the native route for middleware.
pub struct DocumentedRoute<'a> {
    route: &'a mut Route,
    operation: &'a mut Value,
}
impl DocumentedRoute<'_> {
    pub fn route(&mut self) -> &mut Route {
        self.route
    }
    pub fn summary(&mut self, text: &str) -> &mut Self {
        self.operation["summary"] = json!(text);
        self
    }
    pub fn description(&mut self, text: &str) -> &mut Self {
        self.operation["description"] = json!(text);
        self
    }
    pub fn tags(&mut self, tags: &[&str]) -> &mut Self {
        self.operation["tags"] = json!(tags);
        self
    }
    pub fn security(&mut self, requirements: Value) -> &mut Self {
        self.operation["security"] = requirements;
        self
    }
    pub fn response(&mut self, status: &str, response: Value) -> &mut Self {
        self.operation["responses"][status] = response;
        self
    }
    /// Attach arbitrary specification metadata (for example links or externalDocs).
    pub fn metadata(&mut self, key: &str, value: Value) -> &mut Self {
        self.operation[key] = value;
        self
    }
    pub fn deprecated(&mut self, deprecated: bool) -> &mut Self {
        self.metadata("deprecated", json!(deprecated))
    }
    pub fn operation_id(&mut self, id: &str) -> &mut Self {
        self.operation["operationId"] = json!(id);
        self
    }
}

pub(crate) fn join(prefix: &str, path: &str) -> String {
    let full = format!(
        "{}/{}",
        prefix.trim_end_matches('/'),
        path.trim_start_matches('/')
    );
    format!("/{}", full.trim_matches('/'))
}

pub(crate) fn documented_path(path: &str) -> String {
    path.split('/')
        .map(|segment| {
            if let Some(binding) = segment.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                format!("{{{}}}", binding.split(':').next().unwrap_or(binding))
            } else {
                segment.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn normalize_path(path: &str) -> (String, Vec<String>) {
    let mut names = Vec::new();
    let segments = path
        .split('/')
        .map(|segment| {
            if let Some(binding) = segment.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                let name = binding.split(':').next().unwrap();
                assert!(
                    !name.is_empty() && !name.starts_with('*'),
                    "unsupported path parameter {binding}"
                );
                names.push(name.to_owned());
                format!("{{{name}}}")
            } else {
                segment.to_owned()
            }
        })
        .collect::<Vec<_>>();
    (segments.join("/"), names)
}
