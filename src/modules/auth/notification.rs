//! Outbound third-party notification client (example seam).
//!
//! This is an *illustrative* integration — a welcome notification on registration.
//! It sits behind a trait so the auth service can be unit-tested with a mock and
//! the integration suite can point it at a `wiremock` server via `base_url`.

use async_trait::async_trait;

use crate::error::AppError;

/// Sends user notifications to an external service.
#[cfg_attr(test, mockall::automock)]
#[async_trait]
pub trait NotificationClient: Send + Sync {
    /// Send a welcome message to a newly registered user.
    async fn send_welcome(&self, email: &str, name: &str) -> Result<(), AppError>;
}

/// HTTP implementation. `base_url` is injected from config (real URL in prod,
/// a `wiremock` URL in tests).
pub struct HttpNotificationClient {
    base_url: String,
    http: reqwest::Client,
}

impl HttpNotificationClient {
    pub fn new(base_url: String) -> Self {
        Self {
            base_url,
            http: reqwest::Client::new(),
        }
    }
}

#[async_trait]
impl NotificationClient for HttpNotificationClient {
    async fn send_welcome(&self, email: &str, name: &str) -> Result<(), AppError> {
        let url = format!("{}/notifications/welcome", self.base_url);
        self.http
            .post(url)
            .json(&serde_json::json!({ "email": email, "name": name }))
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("notification request failed: {e}")))?
            .error_for_status()
            .map_err(|e| AppError::Internal(format!("notification returned error: {e}")))?;
        Ok(())
    }
}
