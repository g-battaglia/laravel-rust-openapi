use crate::Schemas;
use laravel::{
    auth::{Auth, Authenticatable, Authenticated},
    config::Section,
    container::Inject,
    http::{
        Created, Download, File, Json, JsonStream, NoContent, Query, QueryInput, Redirect,
        RequestId, Response, StatusCode, Streamed, sse::EventStream,
    },
    routing::Params,
    validation::{Valid, ValidRequest, ValidatesRequest},
    view::Html,
};
use schemars::JsonSchema;
use serde_json::{Value, json};

/// Metadata produced by the handler's input and output types.
#[derive(Default)]
pub struct Operation {
    pub(crate) body: Option<Value>,
    pub(crate) parameters: Vec<Value>,
    pub(crate) responses: serde_json::Map<String, Value>,
}

impl Operation {
    pub fn json_body<T: JsonSchema>(&mut self, schemas: &mut Schemas) {
        self.body("application/json", schemas.input::<T>(), true);
    }

    pub fn body(&mut self, media_type: &str, schema: Value, required: bool) {
        assert!(self.body.is_none(), "only one body extractor is supported");
        self.body =
            Some(json!({"required": required, "content": {media_type: {"schema": schema}}}));
    }

    pub fn json_response<T: JsonSchema>(&mut self, schemas: &mut Schemas, status: &str) {
        self.responses.insert(status.into(), json!({"description":"Response", "content":{"application/json":{"schema":schemas.output::<T>()}}}));
    }

    pub fn parameter(&mut self, parameter: Value) {
        assert!(
            !self.parameters.iter().any(|existing| {
                if existing["in"] != parameter["in"] {
                    return false;
                }
                if parameter["in"] == "header" {
                    return existing["name"]
                        .as_str()
                        .zip(parameter["name"].as_str())
                        .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b));
                }
                existing["name"] == parameter["name"]
            }),
            "duplicate HTTP parameter"
        );
        self.parameters.push(parameter);
    }

    pub fn response(&mut self, status: &str, response: Value) {
        self.responses.insert(status.into(), response);
    }
}

/// Implement this trait for custom extractors to describe their wire contract.
pub trait ApiInput {
    fn describe(operation: &mut Operation, schemas: &mut Schemas);
}

impl<T: JsonSchema> ApiInput for Json<T> {
    fn describe(op: &mut Operation, schemas: &mut Schemas) {
        op.json_body::<T>(schemas);
        op.response("400", json!({"description":"Malformed JSON"}));
        op.response("413", json!({"description":"Body too large"}));
        op.response("415", json!({"description":"Unsupported media type"}));
        op.response("422", json!({"description":"Invalid input"}));
    }
}
impl<T: JsonSchema + ValidatesRequest> ApiInput for Valid<T> {
    fn describe(op: &mut Operation, schemas: &mut Schemas) {
        op.json_body::<T>(schemas);
        op.response("400", json!({"description":"Malformed request body"}));
        op.response("413", json!({"description":"Body too large"}));
        op.response("422", json!({"description":"Validation failed"}));
    }
}
impl<T: JsonSchema + ValidatesRequest> ApiInput for ValidRequest<T> {
    fn describe(op: &mut Operation, schemas: &mut Schemas) {
        <Valid<T> as ApiInput>::describe(op, schemas);
    }
}
impl<T: JsonSchema + QueryInput> ApiInput for Query<T> {
    fn describe(op: &mut Operation, schemas: &mut Schemas) {
        for parameter in schemas.parameters::<T>("query") {
            op.parameter(parameter);
        }
    }
}
impl<T: JsonSchema> ApiInput for Params<T> {
    fn describe(op: &mut Operation, schemas: &mut Schemas) {
        for parameter in schemas.parameters::<T>("path") {
            op.parameter(parameter);
        }
    }
}
impl<T: ?Sized> ApiInput for Inject<T> {
    fn describe(_: &mut Operation, _: &mut Schemas) {}
}

impl<T> ApiInput for Section<T> {
    fn describe(_: &mut Operation, _: &mut Schemas) {}
}
impl ApiInput for RequestId {
    fn describe(_: &mut Operation, _: &mut Schemas) {}
}
impl<T: Authenticatable> ApiInput for Auth<T> {
    fn describe(_: &mut Operation, _: &mut Schemas) {}
}
impl<T: Authenticatable> ApiInput for Authenticated<T> {
    fn describe(_: &mut Operation, _: &mut Schemas) {}
}

/// Implement this trait for custom responses whose status and format are known.
pub trait ApiOutput {
    fn describe(operation: &mut Operation, schemas: &mut Schemas);
}
impl<T: JsonSchema> ApiOutput for Json<T> {
    fn describe(op: &mut Operation, schemas: &mut Schemas) {
        op.json_response::<T>(schemas, "200");
    }
}
impl<T: JsonSchema> ApiOutput for Created<T> {
    fn describe(op: &mut Operation, schemas: &mut Schemas) {
        op.json_response::<T>(schemas, "201");
    }
}
impl ApiOutput for NoContent {
    fn describe(op: &mut Operation, _: &mut Schemas) {
        op.response("204", json!({"description":"No content"}));
    }
}
impl<T: ApiOutput, E> ApiOutput for Result<T, E> {
    fn describe(op: &mut Operation, schemas: &mut Schemas) {
        T::describe(op, schemas);
        op.responses
            .entry("default".to_owned())
            .or_insert(json!({"description":"Application error (status and body are dynamic)"}));
    }
}
impl ApiOutput for Response {
    fn describe(op: &mut Operation, _: &mut Schemas) {
        op.response("default", json!({"description":"Dynamic HTTP response"}));
    }
}
impl ApiOutput for StatusCode {
    fn describe(op: &mut Operation, _: &mut Schemas) {
        op.response("default", json!({"description":"Dynamic HTTP status"}));
    }
}
impl<T: JsonSchema> ApiOutput for (StatusCode, Json<T>) {
    fn describe(op: &mut Operation, schemas: &mut Schemas) {
        op.json_response::<T>(schemas, "default");
    }
}
impl ApiOutput for String {
    fn describe(op: &mut Operation, _: &mut Schemas) {
        op.response("200", json!({"description":"Response", "content":{"text/plain":{"schema":{"type":"string"}}}}));
    }
}
impl ApiOutput for &'static str {
    fn describe(op: &mut Operation, schemas: &mut Schemas) {
        String::describe(op, schemas);
    }
}

impl ApiOutput for Html {
    fn describe(op: &mut Operation, _: &mut Schemas) {
        op.response("200", json!({"description":"HTML response","content":{"text/html":{"schema":{"type":"string"}}}}));
    }
}
impl ApiOutput for EventStream {
    fn describe(op: &mut Operation, _: &mut Schemas) {
        op.response("200", json!({"description":"Server-sent events","content":{"text/event-stream":{"schema":{"type":"string"}}}}));
    }
}
impl ApiOutput for JsonStream {
    fn describe(op: &mut Operation, _: &mut Schemas) {
        // Laravel also permits `.key(...)`; the handler's return type does not reveal that key.
        op.response("200", json!({"description":"Streaming JSON array or keyed array","content":{"application/json":{"schema":{"oneOf":[{"type":"array","items":{}},{"type":"object","minProperties":1,"maxProperties":1,"additionalProperties":{"type":"array","items":{}}}]}}}}));
    }
}
macro_rules! opaque_response {
    ($ty:ty, $description:literal) => { impl ApiOutput for $ty { fn describe(op: &mut Operation, _: &mut Schemas) { op.response("default", json!({"description":$description})); } } };
}
opaque_response!(Redirect, "Redirect (status and location are dynamic)");
opaque_response!(File, "File response (status and media type are dynamic)");
opaque_response!(Download, "Download (media type is dynamic)");
opaque_response!(Streamed, "Streaming response (media type is dynamic)");

/// Type-level bridge for async functions. It does not call the handler.
#[diagnostic::on_unimplemented(
    message = "handler cannot be documented automatically",
    note = "use supported typed extractors and responses, derive JsonSchema on DTOs, or register the handler on Laravel's ordinary Router"
)]
pub trait ApiHandler<Args> {
    fn describe(schemas: &mut Schemas) -> Operation;
}
macro_rules! handlers {
    ($($arg:ident),*) => {
        impl<F, Fut, $($arg,)*> ApiHandler<($($arg,)*)> for F
        where F: FnOnce($($arg),*) -> Fut, Fut: Future, Fut::Output: ApiOutput, $($arg: ApiInput,)* {
            fn describe(schemas: &mut Schemas) -> Operation {
                let mut op = Operation::default();
                $(<$arg as ApiInput>::describe(&mut op, schemas);)*
                <Fut::Output as ApiOutput>::describe(&mut op, schemas);
                op
            }
        }
    };
}
handlers!();
handlers!(A);
handlers!(A, B);
handlers!(A, B, C);
handlers!(A, B, C, D);
handlers!(A, B, C, D, E);
handlers!(A, B, C, D, E, G);
handlers!(A, B, C, D, E, G, H);
handlers!(A, B, C, D, E, G, H, I);
handlers!(A, B, C, D, E, G, H, I, J);
handlers!(A, B, C, D, E, G, H, I, J, K);
handlers!(A, B, C, D, E, G, H, I, J, K, L);
handlers!(A, B, C, D, E, G, H, I, J, K, L, M);
handlers!(A, B, C, D, E, G, H, I, J, K, L, M, N);
handlers!(A, B, C, D, E, G, H, I, J, K, L, M, N, O);
handlers!(A, B, C, D, E, G, H, I, J, K, L, M, N, O, P);
handlers!(A, B, C, D, E, G, H, I, J, K, L, M, N, O, P, Q);
