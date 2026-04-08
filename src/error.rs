use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("OpenObserve error {code}: {message}")]
    OpenObserve { code: u16, message: String },

    #[error("Invalid parameter: {0}")]
    InvalidParam(String),

    #[error("Internal error: {0}")]
    Internal(String),
}

impl AppError {
    pub fn is_stream_not_found(&self) -> bool {
        match self {
            AppError::OpenObserve { message, .. } => {
                message.contains("Search stream not found")
            }
            _ => false,
        }
    }

    pub fn status_code(&self) -> u16 {
        match self {
            AppError::OpenObserve { code, .. } => *code,
            AppError::InvalidParam(_) => 400,
            AppError::Internal(_) => 500,
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let code = self.status_code();
        let body = json!({
            "data": [],
            "total": 0,
            "limit": 0,
            "offset": 0,
            "errors": [{ "code": code, "msg": self.to_string() }]
        });
        (
            StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            Json(body),
        )
            .into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stream_not_found_detection() {
        let err = AppError::OpenObserve {
            code: 404,
            message: "Search stream not found: my_stream".to_string(),
        };
        assert!(err.is_stream_not_found());

        let err2 = AppError::OpenObserve {
            code: 500,
            message: "Internal server error".to_string(),
        };
        assert!(!err2.is_stream_not_found());
    }
}
