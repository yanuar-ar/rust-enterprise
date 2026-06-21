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
pub mod redis;
pub mod security;

use actix_web::{App, HttpServer};
use config::Settings;

/// Build and run the HTTP server.
///
/// Wiring (shared `web::Data`, middleware, per-module routes) is fleshed out in
/// later implementation units; this is the minimal compiling skeleton.
pub async fn run(settings: Settings) -> std::io::Result<()> {
    let bind = settings.server.bind_address();
    tracing::info!(address = %bind, "starting HTTP server");

    HttpServer::new(App::new).bind(bind)?.run().await
}
