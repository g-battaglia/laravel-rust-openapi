//! Explicit response types for cases where the status cannot be inferred from `Json<T>`.
use crate::{ApiOutput, Operation, Schemas};
use laravel::http::{IntoResponse, Json, Response, StatusCode};
use schemars::JsonSchema;
use serde::Serialize;

/// A JSON response with a statically documented HTTP status.
pub struct JsonResponse<const STATUS: u16, T>(pub T);

impl<const STATUS: u16, T: Serialize> IntoResponse for JsonResponse<STATUS, T> {
    fn into_response(self) -> Response {
        let status = json_status::<STATUS>();
        let response = Json(self.0).into_response();
        if response.status() == StatusCode::OK {
            response.with_status(status)
        } else {
            response
        }
    }
}
impl<const STATUS: u16, T: JsonSchema> ApiOutput for JsonResponse<STATUS, T> {
    fn describe(operation: &mut Operation, schemas: &mut Schemas) {
        operation.json_response::<T>(schemas, json_status::<STATUS>().as_str());
    }
}
fn json_status<const STATUS: u16>() -> StatusCode {
    let status = StatusCode::from_u16(STATUS).expect("valid HTTP status");
    assert!(
        (200..=599).contains(&STATUS) && !matches!(STATUS, 204 | 205 | 304),
        "JSON response status must permit a body"
    );
    status
}

/// A result whose success and error alternatives both have static HTTP contracts.
/// Ordinary Rust `Result` remains available for dynamically rendered errors.
pub enum ApiResult<T, E> {
    Ok(T),
    Err(E),
}
impl<T, E> From<Result<T, E>> for ApiResult<T, E> {
    fn from(result: Result<T, E>) -> Self {
        match result {
            Ok(value) => Self::Ok(value),
            Err(error) => Self::Err(error),
        }
    }
}
impl<T: IntoResponse, E: IntoResponse> IntoResponse for ApiResult<T, E> {
    fn into_response(self) -> Response {
        match self {
            Self::Ok(value) => value.into_response(),
            Self::Err(error) => error.into_response(),
        }
    }
}
impl<T: ApiOutput, E: ApiOutput> ApiOutput for ApiResult<T, E> {
    fn describe(operation: &mut Operation, schemas: &mut Schemas) {
        T::describe(operation, schemas);
        let mut errors = Operation::default();
        E::describe(&mut errors, schemas);
        for (status, response) in errors.responses {
            assert!(
                !operation.responses.contains_key(&status),
                "overlapping typed response status {status}; declare a union schema explicitly"
            );
            operation.response(&status, response);
        }
    }
}
