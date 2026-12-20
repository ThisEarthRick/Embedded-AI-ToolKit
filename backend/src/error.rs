use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Clone, Serialize)]
pub struct FieldError {
    pub field: String,
    pub message: String,
}

impl FieldError {
    pub fn new(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Error)]
pub enum AppError {
    #[error("{message}")]
    Validation {
        message: String,
        details: Vec<FieldError>,
    },
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("request body too large")]
    PayloadTooLarge,
    #[error("{0}")]
    Unprocessable(String),
    #[error("{0}")]
    BrokerUnavailable(String),
    #[error("{0}")]
    ProviderUnavailable(String),
    #[error("{0}")]
    ProviderTimeout(String),
    #[error("{0}")]
    ProviderUpstream(String),
    #[error("{0}")]
    Internal(String),
}

impl AppError {
    pub fn validation(message: impl Into<String>) -> Self {
        Self::Validation {
            message: message.into(),
            details: Vec::new(),
        }
    }

    pub fn validation_details(message: impl Into<String>, details: Vec<FieldError>) -> Self {
        Self::Validation {
            message: message.into(),
            details,
        }
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound(message.into())
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::Conflict(message.into())
    }

    pub fn unprocessable(message: impl Into<String>) -> Self {
        Self::Unprocessable(message.into())
    }

    pub fn broker_unavailable(message: impl Into<String>) -> Self {
        Self::BrokerUnavailable(message.into())
    }

    pub fn provider_unavailable(message: impl Into<String>) -> Self {
        Self::ProviderUnavailable(message.into())
    }

    pub fn provider_timeout(message: impl Into<String>) -> Self {
        Self::ProviderTimeout(message.into())
    }

    pub fn provider_upstream(message: impl Into<String>) -> Self {
        Self::ProviderUpstream(message.into())
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::Internal(message.into())
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        tracing::error!(error = %err, "database error");
        AppError::Internal("database error".to_string())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code, message, details) = match self {
            AppError::Validation { message, details } => {
                (StatusCode::BAD_REQUEST, "validation_error", message, details)
            }
            AppError::NotFound(message) => (StatusCode::NOT_FOUND, "not_found", message, vec![]),
            AppError::Conflict(message) => (StatusCode::CONFLICT, "conflict", message, vec![]),
            AppError::PayloadTooLarge => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "payload_too_large",
                "Request body exceeds 64 KiB".to_string(),
                vec![],
            ),
            AppError::Unprocessable(message) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "unprocessable",
                message,
                vec![],
            ),
            AppError::BrokerUnavailable(message) => (
                StatusCode::SERVICE_UNAVAILABLE,
                "broker_unavailable",
                message,
                vec![],
            ),
            AppError::ProviderUnavailable(message) => (
                StatusCode::SERVICE_UNAVAILABLE,
                "provider_unavailable",
                message,
                vec![],
            ),
            AppError::ProviderTimeout(message) => (
                StatusCode::GATEWAY_TIMEOUT,
                "inference_timeout",
                message,
                vec![],
            ),
            AppError::ProviderUpstream(message) => (
                StatusCode::BAD_GATEWAY,
                "inference_error",
                message,
                vec![],
            ),
            AppError::Internal(message) => {
                tracing::error!(error = %message, "internal server error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal_error",
                    "Internal server error".to_string(),
                    vec![],
                )
            }
        };

        let mut error = serde_json::Map::new();
        error.insert("code".to_string(), code.into());
        error.insert("message".to_string(), message.into());
        if !details.is_empty() {
            error.insert(
                "details".to_string(),
                serde_json::to_value(details).unwrap_or_default(),
            );
        }

        (status, Json(serde_json::json!({ "error": error }))).into_response()
    }
}
