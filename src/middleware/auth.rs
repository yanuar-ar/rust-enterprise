//! JWT issuing/verification and the `AuthUser` request extractor.
//!
//! This is the cross-cutting auth concern: the [`AuthUser`] extractor guards
//! protected routes by decoding the `Authorization: Bearer <jwt>` header. The
//! `auth` feature module issues tokens via [`encode_token`] on login/register.

use std::future::{ready, Ready};

use actix_web::http::header;
use actix_web::{dev::Payload, web, FromRequest, HttpRequest};
use chrono::Utc;
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::config::Settings;
use crate::error::AppError;

/// JWT claims. `sub` is the user id; `exp`/`iat` are seconds since the epoch.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    pub email: String,
    pub exp: usize,
    pub iat: usize,
}

/// Issue a signed HS256 token for the given user.
pub fn encode_token(user_id: Uuid, email: &str, settings: &Settings) -> Result<String, AppError> {
    let now = Utc::now().timestamp();
    let claims = Claims {
        sub: user_id,
        email: email.to_string(),
        iat: now as usize,
        exp: (now + settings.jwt.expiry_seconds) as usize,
    };
    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(settings.jwt.secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(format!("failed to issue token: {e}")))
}

/// Decode and validate a token. Expiry is validated by default; any failure
/// (bad signature, expired, malformed) maps to [`AppError::Unauthorized`].
pub fn decode_token(token: &str, secret: &str) -> Result<Claims, AppError> {
    decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::new(Algorithm::HS256),
    )
    .map(|data| data.claims)
    .map_err(|_| AppError::Unauthorized)
}

/// Authenticated principal extracted from a valid bearer token.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: Uuid,
    pub claims: Claims,
}

impl FromRequest for AuthUser {
    type Error = AppError;
    type Future = Ready<Result<Self, Self::Error>>;

    fn from_request(req: &HttpRequest, _payload: &mut Payload) -> Self::Future {
        ready(extract(req))
    }
}

fn extract(req: &HttpRequest) -> Result<AuthUser, AppError> {
    let settings = req
        .app_data::<web::Data<Settings>>()
        .ok_or_else(|| AppError::Internal("settings not configured in app data".into()))?;

    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .ok_or(AppError::Unauthorized)?;

    let claims = decode_token(token, &settings.jwt.secret)?;
    Ok(AuthUser {
        user_id: claims.sub,
        claims,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::test;

    fn settings_with_expiry(expiry_seconds: i64) -> Settings {
        Settings::build(move |key| match key {
            "DATABASE_URL" => Some("postgres://app:app@localhost:5433/app".to_string()),
            "REDIS_URL" => Some("redis://localhost:6380".to_string()),
            "JWT_SECRET" => Some("unit-test-secret".to_string()),
            "JWT_EXPIRY_SECONDS" => Some(expiry_seconds.to_string()),
            _ => None,
        })
        .unwrap()
    }

    async fn run_extract(
        settings: Settings,
        auth_header: Option<String>,
    ) -> Result<AuthUser, AppError> {
        let mut builder = test::TestRequest::default().app_data(web::Data::new(settings));
        if let Some(value) = auth_header {
            builder = builder.insert_header((header::AUTHORIZATION, value));
        }
        let (req, mut payload) = builder.to_http_parts();
        AuthUser::from_request(&req, &mut payload).await
    }

    mod authentication {
        use super::*;

        mod positives {
            use super::*;

            #[actix_web::test]
            async fn valid_token_yields_auth_user() {
                let settings = settings_with_expiry(3600);
                let uid = Uuid::new_v4();
                let token = encode_token(uid, "a@b.test", &settings).unwrap();
                let user = run_extract(settings, Some(format!("Bearer {token}")))
                    .await
                    .unwrap();
                assert_eq!(user.user_id, uid);
                assert_eq!(user.claims.email, "a@b.test");
            }
        }

        mod negatives {
            use super::*;

            #[actix_web::test]
            async fn missing_header_is_unauthorized() {
                let res = run_extract(settings_with_expiry(3600), None).await;
                assert!(matches!(res, Err(AppError::Unauthorized)));
            }

            #[actix_web::test]
            async fn malformed_header_is_unauthorized() {
                let res =
                    run_extract(settings_with_expiry(3600), Some("NotBearer xyz".into())).await;
                assert!(matches!(res, Err(AppError::Unauthorized)));
            }

            #[actix_web::test]
            async fn wrong_signature_is_unauthorized() {
                let signer = settings_with_expiry(3600);
                let token = encode_token(Uuid::new_v4(), "a@b.test", &signer).unwrap();
                // Verify against a different secret.
                let mut verifier = settings_with_expiry(3600);
                verifier.jwt.secret = "different-secret".to_string();
                let res = run_extract(verifier, Some(format!("Bearer {token}"))).await;
                assert!(matches!(res, Err(AppError::Unauthorized)));
            }
        }

        mod edge_cases {
            use super::*;

            #[actix_web::test]
            async fn expired_token_is_unauthorized() {
                let settings = settings_with_expiry(-3600); // already expired
                let token = encode_token(Uuid::new_v4(), "a@b.test", &settings).unwrap();
                let res = run_extract(settings, Some(format!("Bearer {token}"))).await;
                assert!(matches!(res, Err(AppError::Unauthorized)));
            }
        }
    }
}
