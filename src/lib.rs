//! Application library: configuration, shared infrastructure, cross-cutting
//! middleware, and feature modules, plus the [`run`] app factory.
//!
//! The binary (`src/main.rs`) is intentionally thin; everything testable lives
//! here so integration tests under `tests/` can import the crate as a library.

pub mod config;
pub mod db;
pub mod error;
pub mod middleware;
pub mod modules;
pub mod observability;
pub mod openapi;
pub mod redis;
pub mod security;

use std::net::TcpListener;
use std::sync::Arc;

use actix_web::dev::Server;
use actix_web::{web, App, HttpServer};
use sqlx::PgPool;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

use config::Settings;
use middleware::{RateLimit, RequestLogging};
use modules::auth::notification::{HttpNotificationClient, NotificationClient};
use modules::auth::service::AuthService;
use modules::users::repository::{PgUsersRepository, UsersRepository};
use modules::users::service::UserService;
use redis::RedisPool;

/// Shared application dependencies, assembled once at startup.
pub struct AppDeps {
    pub settings: Settings,
    pub pool: PgPool,
    pub redis: RedisPool,
}

impl AppDeps {
    /// Connect to PostgreSQL (running migrations) and Redis.
    pub async fn initialize(settings: Settings) -> Result<Self, Box<dyn std::error::Error>> {
        let pool = db::connect(&settings.database_url, 10).await?;
        db::run_migrations(&pool).await?;
        let redis = redis::connect(&settings.redis_url)?;
        Ok(Self {
            settings,
            pool,
            redis,
        })
    }
}

/// Configure a fully-wired `App`: shared `web::Data`, middleware, module routes,
/// and Swagger UI. Extracted so both `run` and integration tests build an
/// identical application.
pub fn configure_app(cfg: &mut web::ServiceConfig, deps: &AppDeps) {
    let settings = deps.settings.clone();

    // Repositories (trait objects) wired to concrete sqlx implementations.
    let users_repo: Arc<dyn UsersRepository> = Arc::new(PgUsersRepository::new(deps.pool.clone()));
    let notifier: Arc<dyn NotificationClient> = Arc::new(HttpNotificationClient::new(
        settings.notification.base_url.clone(),
    ));

    // Argon2 cost params from config (built once; cheap to clone).
    let argon2_params = settings
        .argon2
        .params()
        .expect("invalid argon2 configuration");

    // Services registered individually (granular extraction in handlers).
    let user_service = UserService::new(users_repo.clone(), argon2_params.clone());
    let auth_service = AuthService::new(users_repo, notifier, settings.clone(), argon2_params);

    cfg.app_data(web::Data::new(settings))
        .app_data(web::Data::new(deps.pool.clone()))
        .app_data(web::Data::new(deps.redis.clone()))
        .app_data(web::Data::new(user_service))
        .app_data(web::Data::new(auth_service))
        // All module routes are mounted under a single version scope; the prefix
        // is defined once in `openapi::API_V1`. Controllers keep version-relative
        // scopes (`/auth`, `/users`, `/health`). `/metrics`, Swagger UI, and the
        // OpenAPI JSON stay unversioned (infra / docs).
        .service(
            web::scope(openapi::API_V1)
                .configure(modules::health::controller::configure)
                .configure(modules::users::controller::configure)
                .configure(modules::auth::controller::configure),
        )
        .service(
            SwaggerUi::new("/swagger-ui/{_:.*}")
                .url("/api-docs/openapi.json", openapi::ApiDoc::openapi()),
        );
}

/// Build the HTTP server bound to an existing listener. Shared by `run` and the
/// integration tests (which bind port 0 and inject a test pool).
pub fn build_server(listener: TcpListener, deps: AppDeps) -> std::io::Result<Server> {
    let rate_limit = deps.settings.rate_limit.clone();
    let redis = deps.redis.clone();
    let deps = Arc::new(deps);

    // Built once so all workers share a single metrics registry.
    let prometheus = observability::metrics();

    let server = HttpServer::new(move || {
        // Registration order is outermost-first: metrics wrap everything,
        // then per-request logging, then rate limiting closest to handlers.
        App::new()
            .wrap(prometheus.clone())
            .wrap(RequestLogging)
            .wrap(RateLimit::new(
                redis.clone(),
                rate_limit.max_requests,
                rate_limit.window_seconds,
                rate_limit.key_prefix.clone(),
            ))
            .configure(|cfg| configure_app(cfg, &deps))
    })
    .shutdown_timeout(30)
    .listen(listener)?
    .run();

    Ok(server)
}

/// Initialize dependencies and run the HTTP server with graceful shutdown.
pub async fn run(settings: Settings) -> std::io::Result<()> {
    let deps = AppDeps::initialize(settings)
        .await
        .map_err(|e| std::io::Error::other(format!("startup failed: {e}")))?;

    let bind = deps.settings.server.bind_address();
    let listener = TcpListener::bind(&bind)?;
    tracing::info!(address = %bind, "starting HTTP server");

    build_server(listener, deps)?.await
}
