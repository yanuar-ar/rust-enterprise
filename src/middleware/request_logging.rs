//! Request-logging middleware: assigns/propagates a request id, opens a tracing
//! span, logs completion with status + latency, and echoes `x-request-id`.

use std::future::{ready, Ready};
use std::pin::Pin;
use std::rc::Rc;
use std::time::Instant;

use actix_web::dev::{forward_ready, Service, ServiceRequest, ServiceResponse, Transform};
use actix_web::http::header::{HeaderName, HeaderValue};
use actix_web::{Error, HttpMessage};
use futures_util::future::Future;
use tracing::Instrument;
use uuid::Uuid;

const REQUEST_ID_HEADER: &str = "x-request-id";

/// Request id stored in request extensions for downstream access.
#[derive(Debug, Clone)]
pub struct RequestId(pub String);

/// Middleware factory. Register with `App::wrap(RequestLogging)`.
pub struct RequestLogging;

impl<S, B> Transform<S, ServiceRequest> for RequestLogging
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    B: 'static,
{
    type Response = ServiceResponse<B>;
    type Error = Error;
    type Transform = RequestLoggingMiddleware<S>;
    type InitError = ();
    type Future = Ready<Result<Self::Transform, Self::InitError>>;

    fn new_transform(&self, service: S) -> Self::Future {
        ready(Ok(RequestLoggingMiddleware {
            service: Rc::new(service),
        }))
    }
}

pub struct RequestLoggingMiddleware<S> {
    service: Rc<S>,
}

impl<S, B> Service<ServiceRequest> for RequestLoggingMiddleware<S>
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    B: 'static,
{
    type Response = ServiceResponse<B>;
    type Error = Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>>>>;

    forward_ready!(service);

    fn call(&self, req: ServiceRequest) -> Self::Future {
        let service = self.service.clone();

        // Reuse an inbound request id if present, else generate one.
        let request_id = req
            .headers()
            .get(REQUEST_ID_HEADER)
            .and_then(|h| h.to_str().ok())
            .map(|s| s.to_string())
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        req.extensions_mut().insert(RequestId(request_id.clone()));

        let span = tracing::info_span!(
            "request",
            request_id = %request_id,
            method = %req.method(),
            path = %req.path(),
        );
        let start = Instant::now();

        Box::pin(
            async move {
                let mut res = service.call(req).await?;
                let latency_ms = start.elapsed().as_millis();
                tracing::info!(
                    status = res.status().as_u16(),
                    latency_ms = latency_ms as u64,
                    "request completed"
                );
                if let Ok(value) = HeaderValue::from_str(&request_id) {
                    res.headers_mut()
                        .insert(HeaderName::from_static(REQUEST_ID_HEADER), value);
                }
                Ok(res)
            }
            .instrument(span),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::{test, web, App, HttpResponse};

    async fn ok_handler() -> HttpResponse {
        HttpResponse::Ok().finish()
    }

    mod request_id {
        use super::*;

        #[actix_web::test]
        async fn response_carries_a_generated_request_id() {
            let app = test::init_service(
                App::new()
                    .wrap(RequestLogging)
                    .route("/", web::get().to(ok_handler)),
            )
            .await;
            let req = test::TestRequest::get().uri("/").to_request();
            let res = test::call_service(&app, req).await;
            assert!(res.headers().contains_key(REQUEST_ID_HEADER));
        }

        #[actix_web::test]
        async fn inbound_request_id_is_preserved() {
            let app = test::init_service(
                App::new()
                    .wrap(RequestLogging)
                    .route("/", web::get().to(ok_handler)),
            )
            .await;
            let req = test::TestRequest::get()
                .uri("/")
                .insert_header((REQUEST_ID_HEADER, "abc-123"))
                .to_request();
            let res = test::call_service(&app, req).await;
            assert_eq!(
                res.headers()
                    .get(REQUEST_ID_HEADER)
                    .unwrap()
                    .to_str()
                    .unwrap(),
                "abc-123"
            );
        }
    }
}
