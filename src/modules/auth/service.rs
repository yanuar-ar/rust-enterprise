//! Authentication business logic: register, login, and current-user lookup.
//!
//! Reuses `UsersRepository` (same users table) rather than a separate auth
//! repository, and depends on `NotificationClient` for the third-party seam.

use std::sync::Arc;

use argon2::Params;
use uuid::Uuid;

use super::dto::{LoginRequest, RegisterRequest, TokenResponse};
use super::jwt::encode_token;
use super::notification::NotificationClient;
use crate::config::Settings;
use crate::error::AppError;
use crate::modules::users::dto::UserResponse;
use crate::modules::users::repository::{NewUser, UsersRepository};
use crate::security;

pub struct AuthService {
    users: Arc<dyn UsersRepository>,
    notifier: Arc<dyn NotificationClient>,
    settings: Settings,
    argon2: Params,
}

impl AuthService {
    pub fn new(
        users: Arc<dyn UsersRepository>,
        notifier: Arc<dyn NotificationClient>,
        settings: Settings,
        argon2: Params,
    ) -> Self {
        Self {
            users,
            notifier,
            settings,
            argon2,
        }
    }

    /// Register a new account, fire a best-effort welcome notification, and issue a token.
    pub async fn register(&self, req: RegisterRequest) -> Result<TokenResponse, AppError> {
        let password = req.password;
        let params = self.argon2.clone();
        let password_hash =
            tokio::task::spawn_blocking(move || security::hash_password(&password, params))
                .await
                .map_err(|e| AppError::Internal(format!("hashing task failed: {e}")))??;

        let user = self
            .users
            .create(NewUser {
                email: req.email,
                password_hash,
                name: req.name,
            })
            .await?;

        // Best-effort: a notification failure must not fail registration.
        if let Err(e) = self.notifier.send_welcome(&user.email, &user.name).await {
            tracing::warn!(error = %e, "welcome notification failed");
        }

        let token = encode_token(user.id, &user.email, &self.settings)?;
        Ok(self.token_response(token))
    }

    /// Verify credentials and issue a token. Unknown email and wrong password
    /// both return `Unauthorized` (no user enumeration).
    pub async fn login(&self, req: LoginRequest) -> Result<TokenResponse, AppError> {
        let user = self
            .users
            .find_by_email(&req.email)
            .await?
            .ok_or(AppError::Unauthorized)?;

        let password = req.password;
        let stored = user.password_hash.clone();
        let valid =
            tokio::task::spawn_blocking(move || security::verify_password(&password, &stored))
                .await
                .map_err(|e| AppError::Internal(format!("verify task failed: {e}")))??;

        if !valid {
            return Err(AppError::Unauthorized);
        }

        let token = encode_token(user.id, &user.email, &self.settings)?;
        Ok(self.token_response(token))
    }

    /// Look up the authenticated user's profile.
    pub async fn me(&self, user_id: Uuid) -> Result<UserResponse, AppError> {
        self.users.find_by_id(user_id).await.map(UserResponse::from)
    }

    fn token_response(&self, token: String) -> TokenResponse {
        TokenResponse {
            access_token: token,
            token_type: "Bearer".to_string(),
            expires_in: self.settings.jwt.expiry_seconds,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Argon2Settings;
    use crate::middleware::auth::decode_token;
    use crate::modules::auth::notification::MockNotificationClient;
    use crate::modules::users::repository::{MockUsersRepository, User};
    use chrono::Utc;

    fn test_params() -> Params {
        Argon2Settings::fast_for_tests().params().unwrap()
    }

    fn test_settings() -> Settings {
        Settings::build(|key| match key {
            "DATABASE_URL" => Some("postgres://app:app@localhost:5433/app".to_string()),
            "REDIS_URL" => Some("redis://localhost:6380".to_string()),
            "JWT_SECRET" => Some("auth-unit-secret".to_string()),
            "JWT_EXPIRY_SECONDS" => Some("3600".to_string()),
            _ => None,
        })
        .unwrap()
    }

    fn user_with_password(email: &str, name: &str, password: &str) -> User {
        User {
            id: Uuid::new_v4(),
            email: email.to_string(),
            password_hash: security::hash_password(password, test_params()).unwrap(),
            name: name.to_string(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    fn register_req(email: &str) -> RegisterRequest {
        RegisterRequest {
            email: email.to_string(),
            name: "Alice".to_string(),
            password: "supersecret".to_string(),
        }
    }

    mod register {
        use super::*;

        mod positives {
            use super::*;

            #[tokio::test]
            async fn creates_user_sends_one_notification_and_issues_token() {
                let mut users = MockUsersRepository::new();
                users
                    .expect_create()
                    .times(1)
                    .returning(|new| Ok(user_with_password(&new.email, &new.name, "supersecret")));

                let mut notifier = MockNotificationClient::new();
                notifier
                    .expect_send_welcome()
                    .times(1)
                    .returning(|_, _| Ok(()));

                let settings = test_settings();
                let svc = AuthService::new(
                    Arc::new(users),
                    Arc::new(notifier),
                    settings.clone(),
                    test_params(),
                );
                let token = svc.register(register_req("a@b.test")).await.unwrap();

                assert_eq!(token.token_type, "Bearer");
                let claims = decode_token(&token.access_token, &settings.jwt.secret).unwrap();
                assert_eq!(claims.email, "a@b.test");
            }
        }

        mod negatives {
            use super::*;

            #[tokio::test]
            async fn duplicate_email_conflicts_and_skips_notification() {
                let mut users = MockUsersRepository::new();
                users
                    .expect_create()
                    .returning(|_| Err(AppError::Conflict("email already exists".into())));

                let mut notifier = MockNotificationClient::new();
                // Notification must NOT be attempted when creation fails.
                notifier.expect_send_welcome().times(0);

                let svc = AuthService::new(
                    Arc::new(users),
                    Arc::new(notifier),
                    test_settings(),
                    test_params(),
                );
                let err = svc.register(register_req("dup@b.test")).await.unwrap_err();
                assert!(matches!(err, AppError::Conflict(_)));
            }
        }

        mod edge_cases {
            use super::*;

            #[test]
            fn rejects_short_password_at_dto_validation() {
                use validator::Validate;
                let mut req = register_req("a@b.test");
                req.password = "short".to_string();
                assert!(req.validate().is_err());
            }
        }
    }

    mod login {
        use super::*;

        mod positives {
            use super::*;

            #[tokio::test]
            async fn correct_password_issues_valid_token() {
                let user = user_with_password("a@b.test", "Alice", "supersecret");
                let uid = user.id;
                let mut users = MockUsersRepository::new();
                users
                    .expect_find_by_email()
                    .returning(move |_| Ok(Some(user.clone())));

                let notifier = MockNotificationClient::new();
                let settings = test_settings();
                let svc = AuthService::new(
                    Arc::new(users),
                    Arc::new(notifier),
                    settings.clone(),
                    test_params(),
                );

                let token = svc
                    .login(LoginRequest {
                        email: "a@b.test".into(),
                        password: "supersecret".into(),
                    })
                    .await
                    .unwrap();
                let claims = decode_token(&token.access_token, &settings.jwt.secret).unwrap();
                assert_eq!(claims.sub, uid);
            }
        }

        mod negatives {
            use super::*;

            #[tokio::test]
            async fn wrong_password_is_unauthorized() {
                let user = user_with_password("a@b.test", "Alice", "supersecret");
                let mut users = MockUsersRepository::new();
                users
                    .expect_find_by_email()
                    .returning(move |_| Ok(Some(user.clone())));

                let svc = AuthService::new(
                    Arc::new(users),
                    Arc::new(MockNotificationClient::new()),
                    test_settings(),
                    test_params(),
                );
                let err = svc
                    .login(LoginRequest {
                        email: "a@b.test".into(),
                        password: "wrong-password".into(),
                    })
                    .await
                    .unwrap_err();
                assert!(matches!(err, AppError::Unauthorized));
            }

            #[tokio::test]
            async fn unknown_email_is_unauthorized() {
                let mut users = MockUsersRepository::new();
                users.expect_find_by_email().returning(|_| Ok(None));

                let svc = AuthService::new(
                    Arc::new(users),
                    Arc::new(MockNotificationClient::new()),
                    test_settings(),
                    test_params(),
                );
                let err = svc
                    .login(LoginRequest {
                        email: "ghost@b.test".into(),
                        password: "whatever".into(),
                    })
                    .await
                    .unwrap_err();
                assert!(matches!(err, AppError::Unauthorized));
            }
        }
    }
}
