//! OpenAPI security metadata only. The application owns authorization and middleware.
use serde_json::{Map, Value, json};

/// Location of an API key in the HTTP request.
#[derive(Clone, Copy)]
pub enum KeyLocation {
    Header,
    Query,
    Cookie,
}

/// Standard OpenAPI security scheme descriptions. No credentials are stored.
#[derive(Clone)]
pub struct SecurityScheme(Value);
impl SecurityScheme {
    pub fn api_key(location: KeyLocation, name: &str) -> Self {
        let location = match location {
            KeyLocation::Header => "header",
            KeyLocation::Query => "query",
            KeyLocation::Cookie => "cookie",
        };
        Self(json!({"type":"apiKey","in":location,"name":name}))
    }
    pub fn basic() -> Self {
        Self(json!({"type":"http","scheme":"basic"}))
    }
    pub fn bearer(format: Option<&str>) -> Self {
        let mut scheme = json!({"type":"http","scheme":"bearer"});
        if let Some(format) = format {
            scheme["bearerFormat"] = json!(format);
        }
        Self(scheme)
    }
    pub fn open_id_connect(url: &str) -> Self {
        Self(json!({"type":"openIdConnect","openIdConnectUrl":url}))
    }
    pub fn oauth2(flows: OAuthFlows) -> Self {
        Self(json!({"type":"oauth2","flows":flows.0}))
    }
    pub fn value(self) -> Value {
        self.0
    }
}

/// OAuth 2.0 flow descriptions, without implementing any protocol exchanges.
#[derive(Default)]
pub struct OAuthFlows(Map<String, Value>);
impl OAuthFlows {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn authorization_code(
        mut self,
        authorization_url: &str,
        token_url: &str,
        scopes: &[(&str, &str)],
    ) -> Self {
        self.0.insert("authorizationCode".into(),json!({"authorizationUrl":authorization_url,"tokenUrl":token_url,"scopes":scope_map(scopes)}));
        self
    }
    pub fn client_credentials(mut self, token_url: &str, scopes: &[(&str, &str)]) -> Self {
        self.0.insert(
            "clientCredentials".into(),
            json!({"tokenUrl":token_url,"scopes":scope_map(scopes)}),
        );
        self
    }
    pub fn implicit(mut self, authorization_url: &str, scopes: &[(&str, &str)]) -> Self {
        self.0.insert(
            "implicit".into(),
            json!({"authorizationUrl":authorization_url,"scopes":scope_map(scopes)}),
        );
        self
    }
    pub fn password(mut self, token_url: &str, scopes: &[(&str, &str)]) -> Self {
        self.0.insert(
            "password".into(),
            json!({"tokenUrl":token_url,"scopes":scope_map(scopes)}),
        );
        self
    }
}
fn scope_map(scopes: &[(&str, &str)]) -> Map<String, Value> {
    scopes
        .iter()
        .map(|(scope, description)| (scope.to_string(), json!(description)))
        .collect()
}

/// All schemes in one requirement must be satisfied (AND).
#[derive(Default)]
pub struct SecurityRequirement(Map<String, Value>);
impl SecurityRequirement {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn scheme(mut self, name: &str, scopes: &[&str]) -> Self {
        self.0.insert(name.into(), json!(scopes));
        self
    }
    pub fn value(self) -> Value {
        Value::Object(self.0)
    }
}

/// The alternatives in a list of requirements are OR-ed. An empty requirement
/// means anonymous access is one permitted alternative; an empty list means public.
#[derive(Default)]
pub struct Security {
    schemes: Map<String, Value>,
    alternatives: Vec<Value>,
}
impl Security {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn scheme(mut self, name: &str, scheme: SecurityScheme) -> Self {
        self.schemes.insert(name.into(), scheme.value());
        self
    }
    pub fn alternative(mut self, requirement: SecurityRequirement) -> Self {
        self.alternatives.push(requirement.value());
        self
    }
    pub(crate) fn into_parts(self) -> (Value, Value) {
        (Value::Object(self.schemes), Value::Array(self.alternatives))
    }
}
