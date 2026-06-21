//! Health endpoints and their route registration.

use actix_web::{web, HttpResponse};
use sqlx::PgPool;

use super::dto::{LivenessResponse, ReadinessResponse};
use super::service;
use crate::redis::RedisPool;

/// Register health routes. Composed by the app factory via `.configure(...)`.
pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(web::resource("/health").route(web::get().to(liveness)))
        .service(web::resource("/health/ready").route(web::get().to(readiness)));
}

/// Liveness probe — returns 200 as long as the process is serving.
#[utoipa::path(
    get,
    path = "/health",
    tag = "health",
    responses((status = 200, description = "Process is alive", body = LivenessResponse))
)]
pub async fn liveness() -> HttpResponse {
    HttpResponse::Ok().json(LivenessResponse {
        status: "ok".to_string(),
    })
}

/// Readiness probe — 200 when DB and Redis are reachable, else 503.
#[utoipa::path(
    get,
    path = "/health/ready",
    tag = "health",
    responses(
        (status = 200, description = "All dependencies healthy", body = ReadinessResponse),
        (status = 503, description = "One or more dependencies unhealthy", body = ReadinessResponse)
    )
)]
pub async fn readiness(db: web::Data<PgPool>, redis: web::Data<RedisPool>) -> HttpResponse {
    let report = service::readiness(db.get_ref(), redis.get_ref()).await;
    let body = ReadinessResponse {
        status: if report.is_ready() {
            "ready"
        } else {
            "degraded"
        }
        .to_string(),
        database: status_label(report.database_ok),
        redis: status_label(report.redis_ok),
    };

    if report.is_ready() {
        HttpResponse::Ok().json(body)
    } else {
        HttpResponse::ServiceUnavailable().json(body)
    }
}

fn status_label(ok: bool) -> String {
    if ok { "up" } else { "down" }.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::{test, App};

    mod liveness {
        use super::*;

        #[actix_web::test]
        async fn returns_200_ok_status() {
            let app =
                test::init_service(App::new().route("/health", web::get().to(super::liveness)))
                    .await;
            let req = test::TestRequest::get().uri("/health").to_request();
            let resp = test::call_service(&app, req).await;
            assert!(resp.status().is_success());

            let body: serde_json::Value = test::read_body_json(resp).await;
            assert_eq!(body["status"], "ok");
        }
    }
}
