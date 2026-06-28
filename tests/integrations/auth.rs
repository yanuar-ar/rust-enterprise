//! Auth flow integration tests: register → login → protected route, plus
//! rate-limit and expired-token edges. Notification is mocked with wiremock.

use crate::helpers::{spawn_app, spawn_app_with_rate_limit};
use rust_enterprise::config::Settings;
use rust_enterprise::middleware::auth::encode_token;
use serde_json::json;
use sqlx::PgPool;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

fn client() -> reqwest::Client {
    reqwest::Client::new()
}

/// Count notification requests wiremock received at the welcome endpoint.
async fn welcome_calls(app: &crate::helpers::TestApp) -> usize {
    app.notify
        .received_requests()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|r| r.url.path() == "/notifications/welcome")
        .count()
}

async fn mount_welcome_ok(app: &crate::helpers::TestApp) {
    Mock::given(method("POST"))
        .and(path("/notifications/welcome"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&app.notify)
        .await;
}

mod full_flow {
    use super::*;

    #[sqlx::test]
    async fn register_then_login_then_access_protected(pool: PgPool) {
        let app = spawn_app(pool).await;
        mount_welcome_ok(&app).await;
        let c = client();

        // Register → 201 + token, exactly one welcome notification sent.
        let resp = c
            .post(app.api_url("/auth/register"))
            .json(&json!({"email": "flow@test.com", "name": "Flow", "password": "supersecret"}))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 201);
        assert_eq!(welcome_calls(&app).await, 1);

        // Login → 200 + token.
        let login: serde_json::Value = c
            .post(app.api_url("/auth/login"))
            .json(&json!({"email": "flow@test.com", "password": "supersecret"}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let token = login["access_token"].as_str().unwrap();

        // Protected /auth/me with token → 200.
        let me = c
            .get(app.api_url("/auth/me"))
            .bearer_auth(token)
            .send()
            .await
            .unwrap();
        assert_eq!(me.status(), 200);
        let body: serde_json::Value = me.json().await.unwrap();
        assert_eq!(body["email"], "flow@test.com");
    }
}

mod negatives {
    use super::*;

    #[sqlx::test]
    async fn login_with_wrong_password_is_401(pool: PgPool) {
        let app = spawn_app(pool).await;
        mount_welcome_ok(&app).await;
        let c = client();

        c.post(app.api_url("/auth/register"))
            .json(&json!({"email": "wp@test.com", "name": "WP", "password": "supersecret"}))
            .send()
            .await
            .unwrap();

        let resp = c
            .post(app.api_url("/auth/login"))
            .json(&json!({"email": "wp@test.com", "password": "wrong-password"}))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 401);
    }

    #[sqlx::test]
    async fn me_without_token_is_401(pool: PgPool) {
        let app = spawn_app(pool).await;
        let resp = client().get(app.api_url("/auth/me")).send().await.unwrap();
        assert_eq!(resp.status(), 401);
    }

    #[sqlx::test]
    async fn duplicate_registration_conflicts_without_notifying(pool: PgPool) {
        let app = spawn_app(pool).await;
        mount_welcome_ok(&app).await;

        // Pre-insert the user directly so the registration is a pure duplicate.
        sqlx::query("INSERT INTO users (email, password_hash, name) VALUES ($1, $2, $3)")
            .bind("dupe@test.com")
            .bind("$argon2id$dummy")
            .bind("Existing")
            .execute(&app.db_pool)
            .await
            .unwrap();

        let resp = client()
            .post(app.api_url("/auth/register"))
            .json(&json!({"email": "dupe@test.com", "name": "Dupe", "password": "supersecret"}))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 409);
        // The duplicate attempt must not have notified anyone.
        assert_eq!(welcome_calls(&app).await, 0);
    }
}

mod edge_cases {
    use super::*;

    #[sqlx::test]
    async fn expired_token_is_rejected(pool: PgPool) {
        let app = spawn_app(pool).await;

        // Craft an already-expired token signed with the test secret.
        let expired_settings = Settings::build(|key| match key {
            "DATABASE_URL" => Some("postgres://unused".to_string()),
            "REDIS_URL" => Some("redis://localhost:6380".to_string()),
            "JWT_SECRET" => Some("integration-test-secret".to_string()),
            "JWT_EXPIRY_SECONDS" => Some("-3600".to_string()),
            _ => None,
        })
        .unwrap();
        let token =
            encode_token(uuid::Uuid::new_v4(), "ghost@test.com", &expired_settings).unwrap();

        let resp = client()
            .get(app.api_url("/auth/me"))
            .bearer_auth(token)
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 401);
    }

    #[sqlx::test]
    async fn rate_limit_returns_429_with_retry_after(pool: PgPool) {
        // Allow only 2 requests per window.
        let app = spawn_app_with_rate_limit(pool, 2, 60).await;
        let c = client();

        assert_eq!(
            c.get(app.api_url("/health")).send().await.unwrap().status(),
            200
        );
        assert_eq!(
            c.get(app.api_url("/health")).send().await.unwrap().status(),
            200
        );

        let third = c.get(app.api_url("/health")).send().await.unwrap();
        assert_eq!(third.status(), 429);
        assert!(third.headers().contains_key("retry-after"));
    }
}
