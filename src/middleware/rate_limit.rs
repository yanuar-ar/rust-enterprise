//! Redis-backed fixed-window rate limiting.
//!
//! Per client (remote IP) the middleware runs `INCR` + `EXPIRE` on a windowed
//! key. Over the limit → `429 Too Many Requests` with a `Retry-After` header.
//! If Redis is unavailable the middleware fails open (allows the request) rather
//! than taking the whole API down.

use std::future::{ready, Ready};
use std::pin::Pin;
use std::rc::Rc;

use actix_web::body::EitherBody;
use actix_web::dev::{forward_ready, Service, ServiceRequest, ServiceResponse, Transform};
use actix_web::http::header;
use actix_web::{Error, HttpResponse};
use deadpool_redis::redis::AsyncCommands;
use futures_util::future::Future;

use crate::redis::RedisPool;

/// Middleware factory holding the limiter configuration and Redis pool.
#[derive(Clone)]
pub struct RateLimit {
    pool: RedisPool,
    max_requests: u64,
    window_seconds: u64,
    key_prefix: String,
}

impl RateLimit {
    pub fn new(
        pool: RedisPool,
        max_requests: u64,
        window_seconds: u64,
        key_prefix: String,
    ) -> Self {
        Self {
            pool,
            max_requests,
            window_seconds,
            key_prefix,
        }
    }
}

/// Remote-IP identifier for a request, falling back to a constant when unknown.
fn client_identifier(req: &ServiceRequest) -> String {
    req.connection_info()
        .realip_remote_addr()
        .map(|s| s.to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

/// Returns `true` if the request is within the limit. Errors propagate so the
/// caller can decide to fail open.
async fn within_limit(cfg: &RateLimit, key: &str) -> Result<bool, Box<dyn std::error::Error>> {
    let mut conn = cfg.pool.get().await?;
    let count: u64 = conn.incr(key, 1).await?;
    if count == 1 {
        // First hit in this window — set the expiry.
        let _: () = conn.expire(key, cfg.window_seconds as i64).await?;
    }
    Ok(count <= cfg.max_requests)
}

impl<S, B> Transform<S, ServiceRequest> for RateLimit
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    B: 'static,
{
    type Response = ServiceResponse<EitherBody<B>>;
    type Error = Error;
    type Transform = RateLimitMiddleware<S>;
    type InitError = ();
    type Future = Ready<Result<Self::Transform, Self::InitError>>;

    fn new_transform(&self, service: S) -> Self::Future {
        ready(Ok(RateLimitMiddleware {
            service: Rc::new(service),
            cfg: self.clone(),
        }))
    }
}

pub struct RateLimitMiddleware<S> {
    service: Rc<S>,
    cfg: RateLimit,
}

impl<S, B> Service<ServiceRequest> for RateLimitMiddleware<S>
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    B: 'static,
{
    type Response = ServiceResponse<EitherBody<B>>;
    type Error = Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>>>>;

    forward_ready!(service);

    fn call(&self, req: ServiceRequest) -> Self::Future {
        let service = self.service.clone();
        let cfg = self.cfg.clone();

        Box::pin(async move {
            let key = format!("{}:{}", cfg.key_prefix, client_identifier(&req));

            match within_limit(&cfg, &key).await {
                Ok(false) => {
                    let response = HttpResponse::TooManyRequests()
                        .insert_header((header::RETRY_AFTER, cfg.window_seconds.to_string()))
                        .json(serde_json::json!({
                            "error": { "code": "RATE_LIMITED", "message": "too many requests" }
                        }));
                    Ok(req.into_response(response).map_into_right_body())
                }
                // Within limit, or Redis error (fail open).
                _ => {
                    let res = service.call(req).await?;
                    Ok(res.map_into_left_body())
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::test;

    // Behavioral coverage (429 + Retry-After, window expiry, per-client and
    // per-prefix isolation) requires a real Redis connection and lives in the
    // integration suite (tests/integrations/). Here we cover the pure helper.
    #[actix_web::test]
    async fn client_identifier_falls_back_to_unknown_without_peer_addr() {
        let req = test::TestRequest::default().to_srv_request();
        // TestRequest has no real peer address.
        assert_eq!(client_identifier(&req), "unknown");
    }
}
