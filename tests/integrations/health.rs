//! Health endpoint integration tests (real Postgres + Redis).

use crate::helpers::spawn_app;
use sqlx::PgPool;

mod liveness {
    use super::*;

    #[sqlx::test]
    async fn returns_200_ok(pool: PgPool) {
        let app = spawn_app(pool).await;
        let resp = reqwest::get(app.api_url("/health")).await.unwrap();
        assert_eq!(resp.status(), 200);
        let body: serde_json::Value = resp.json().await.unwrap();
        assert_eq!(body["status"], "ok");
    }
}

mod readiness {
    use super::*;

    #[sqlx::test]
    async fn reports_all_dependencies_up(pool: PgPool) {
        let app = spawn_app(pool).await;
        let resp = reqwest::get(app.api_url("/health/ready")).await.unwrap();
        assert_eq!(resp.status(), 200);
        let body: serde_json::Value = resp.json().await.unwrap();
        assert_eq!(body["status"], "ready");
        assert_eq!(body["database"], "up");
        assert_eq!(body["redis"], "up");
    }
}

mod metrics {
    use super::*;

    #[sqlx::test]
    async fn endpoint_serves_prometheus_text(pool: PgPool) {
        let app = spawn_app(pool).await;
        // Make a request first so at least one metric is observed.
        reqwest::get(app.api_url("/health")).await.unwrap();

        // `/metrics` is mounted by actix-web-prom outside the version scope.
        let resp = reqwest::get(app.url("/metrics")).await.unwrap();
        assert_eq!(resp.status(), 200);
        let body = resp.text().await.unwrap();
        assert!(body.contains("# HELP"));
        assert!(body.contains("api_http_requests"));
    }
}
