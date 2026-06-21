//! Global application error type and its HTTP representation.
//!
//! Services and repositories return [`AppResult`]. [`AppError`] centralizes the
//! status-code mapping ([`AppError::status_code`]) and renders a consistent JSON
//! envelope ([`AppError::error_response`]). Internal/database details are logged
//! inward and sanitized outward so clients never see implementation specifics.
//! Requests are correlated via the `x-request-id` response header (set by the
//! request-logging middleware), not the error body.

use actix_web::http::StatusCode;
use actix_web::{HttpResponse, ResponseError};
use serde::Serialize;

/// Convenience alias for fallible application operations.
pub type AppResult<T> = Result<T, AppError>;

/// The single error type that flows from repositories and services to handlers.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("resource not found")]
    NotFound,

    #[error("validation failed: {0}")]
    Validation(String),

    #[error("unauthorized")]
    Unauthorized,

    #[error("forbidden")]
    Forbidden,

    #[error("conflict: {0}")]
    Conflict(String),

    #[error("too many requests")]
    RateLimited,

    #[error(transparent)]
    Database(#[from] sqlx::Error),

    #[error("internal error: {0}")]
    Internal(String),
}

impl AppError {
    /// Stable, machine-readable error code for the JSON envelope.
    pub fn code(&self) -> &'static str {
        match self {
            AppError::NotFound => "NOT_FOUND",
            AppError::Validation(_) => "VALIDATION_ERROR",
            AppError::Unauthorized => "UNAUTHORIZED",
            AppError::Forbidden => "FORBIDDEN",
            AppError::Conflict(_) => "CONFLICT",
            AppError::RateLimited => "RATE_LIMITED",
            AppError::Database(_) | AppError::Internal(_) => "INTERNAL_ERROR",
        }
    }
}

/// JSON error envelope: `{ "error": { "code": ..., "message": ... } }`.
#[derive(Serialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Serialize)]
struct ErrorDetail {
    code: &'static str,
    message: String,
}

impl ResponseError for AppError {
    fn status_code(&self) -> StatusCode {
        match self {
            AppError::NotFound => StatusCode::NOT_FOUND,
            AppError::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            AppError::Unauthorized => StatusCode::UNAUTHORIZED,
            AppError::Forbidden => StatusCode::FORBIDDEN,
            AppError::Conflict(_) => StatusCode::CONFLICT,
            AppError::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            AppError::Database(_) | AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn error_response(&self) -> HttpResponse {
        let status = self.status_code();

        // Log the full error inward; sanitize what goes outward.
        if status.is_server_error() {
            tracing::error!(error = %self, code = self.code(), "request failed");
        } else {
            tracing::warn!(error = %self, code = self.code(), "request rejected");
        }

        let message = match self {
            AppError::Database(_) | AppError::Internal(_) => "internal server error".to_string(),
            other => other.to_string(),
        };

        HttpResponse::build(status).json(ErrorBody {
            error: ErrorDetail {
                code: self.code(),
                message,
            },
        })
    }
}

impl From<validator::ValidationErrors> for AppError {
    fn from(errors: validator::ValidationErrors) -> Self {
        AppError::Validation(errors.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::body::to_bytes;

    mod status_code {
        use super::*;

        #[test]
        fn maps_each_variant_to_expected_status() {
            assert_eq!(AppError::NotFound.status_code(), StatusCode::NOT_FOUND);
            assert_eq!(
                AppError::Validation("x".into()).status_code(),
                StatusCode::UNPROCESSABLE_ENTITY
            );
            assert_eq!(
                AppError::Unauthorized.status_code(),
                StatusCode::UNAUTHORIZED
            );
            assert_eq!(AppError::Forbidden.status_code(), StatusCode::FORBIDDEN);
            assert_eq!(
                AppError::Conflict("x".into()).status_code(),
                StatusCode::CONFLICT
            );
            assert_eq!(
                AppError::RateLimited.status_code(),
                StatusCode::TOO_MANY_REQUESTS
            );
            assert_eq!(
                AppError::Internal("x".into()).status_code(),
                StatusCode::INTERNAL_SERVER_ERROR
            );
            assert_eq!(
                AppError::Database(sqlx::Error::RowNotFound).status_code(),
                StatusCode::INTERNAL_SERVER_ERROR
            );
        }
    }

    mod error_response {
        use super::*;

        async fn body_json(err: AppError) -> serde_json::Value {
            let resp = err.error_response();
            let bytes = to_bytes(resp.into_body()).await.unwrap();
            serde_json::from_slice(&bytes).unwrap()
        }

        mod positives {
            use super::*;

            #[actix_web::test]
            async fn renders_envelope_with_code_and_message() {
                let json = body_json(AppError::NotFound).await;
                assert_eq!(json["error"]["code"], "NOT_FOUND");
                assert_eq!(json["error"]["message"], "resource not found");
            }
        }

        mod negatives {
            use super::*;

            #[actix_web::test]
            async fn sanitizes_database_error_message() {
                let json = body_json(AppError::Database(sqlx::Error::RowNotFound)).await;
                assert_eq!(json["error"]["code"], "INTERNAL_ERROR");
                assert_eq!(json["error"]["message"], "internal server error");
            }

            #[actix_web::test]
            async fn sanitizes_internal_error_message() {
                let json = body_json(AppError::Internal("secret detail".into())).await;
                assert_eq!(json["error"]["message"], "internal server error");
                // The sensitive detail must not leak to the client.
                assert!(!json["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("secret detail"));
            }
        }

        mod edge_cases {
            use super::*;

            #[actix_web::test]
            async fn validation_message_is_preserved_for_client() {
                let json = body_json(AppError::Validation("email is invalid".into())).await;
                assert_eq!(json["error"]["code"], "VALIDATION_ERROR");
                assert!(json["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("email is invalid"));
            }
        }
    }

    mod conversions {
        use super::*;

        #[test]
        fn validation_errors_convert_to_validation_variant() {
            let mut errs = validator::ValidationErrors::new();
            errs.add("email", validator::ValidationError::new("email"));
            let app: AppError = errs.into();
            assert!(matches!(app, AppError::Validation(_)));
        }

        #[test]
        fn sqlx_error_converts_to_database_variant() {
            let app: AppError = sqlx::Error::RowNotFound.into();
            assert!(matches!(app, AppError::Database(_)));
        }
    }
}
