//! Shared test harness: spawn the real app against an injected pool + real Redis,
//! with a wiremock server standing in for the third-party notification service.

use std::net::TcpListener;

use rust_enterprise::config::Settings;
use rust_enterprise::AppDeps;
use sqlx::PgPool;
use uuid::Uuid;
use wiremock::MockServer;

pub struct TestApp {
    pub address: String,
    pub db_pool: PgPool,
    pub notify: MockServer,
}

impl TestApp {
    /// Absolute URL for an unversioned path (e.g. `/metrics`).
    pub fn url(&self, path: &str) -> String {
        format!("{}{}", self.address, path)
    }

    /// Absolute URL for a versioned module endpoint, prepending the single-source
    /// version prefix (`rust_enterprise::openapi::API_V1`). Pass the path relative
    /// to the version scope, e.g. `api_url("/auth/login")`.
    pub fn api_url(&self, path: &str) -> String {
        format!(
            "{}{}{}",
            self.address,
            rust_enterprise::openapi::API_V1,
            path
        )
    }
}

/// Spawn with default rate limit (100/60s).
pub async fn spawn_app(pool: PgPool) -> TestApp {
    spawn_app_with_rate_limit(pool, 100, 60).await
}

/// Spawn with a custom rate limit — used by the rate-limit test.
pub async fn spawn_app_with_rate_limit(pool: PgPool, max_requests: u64, window: u64) -> TestApp {
    let notify = MockServer::start().await;
    let redis_prefix = format!("test:{}", Uuid::new_v4());
    let redis_url =
        std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6380".to_string());

    let notify_uri = notify.uri();
    let prefix = redis_prefix.clone();
    let max = max_requests.to_string();
    let win = window.to_string();
    let ru = redis_url.clone();

    let settings = Settings::build(move |key| match key {
        "DATABASE_URL" => Some("postgres://unused-in-tests".to_string()),
        "REDIS_URL" => Some(ru.clone()),
        "JWT_SECRET" => Some("integration-test-secret".to_string()),
        "JWT_EXPIRY_SECONDS" => Some("3600".to_string()),
        "RATE_LIMIT_MAX_REQUESTS" => Some(max.clone()),
        "RATE_LIMIT_WINDOW_SECONDS" => Some(win.clone()),
        "RATE_LIMIT_KEY_PREFIX" => Some(prefix.clone()),
        "NOTIFICATION_BASE_URL" => Some(notify_uri.clone()),
        _ => None,
    })
    .expect("test settings");

    let redis = rust_enterprise::redis::connect(&settings.redis_url).expect("redis pool");
    // Migrations were already applied by #[sqlx::test]; construct deps directly.
    let deps = AppDeps {
        settings,
        pool: pool.clone(),
        redis,
    };

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind random port");
    let port = listener.local_addr().unwrap().port();
    let server = rust_enterprise::build_server(listener, deps).expect("build server");
    tokio::spawn(server);

    TestApp {
        address: format!("http://127.0.0.1:{port}"),
        db_pool: pool,
        notify,
    }
}
