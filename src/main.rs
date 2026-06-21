//! Thin binary entrypoint.
//!
//! Responsibilities: load `.env`, parse typed [`Settings`], then hand off to the
//! library app factory. All real logic lives in the `rust_enterprise` library.

use rust_enterprise::config::Settings;

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    dotenvy::dotenv().ok();
    rust_enterprise::observability::init_tracing();

    let settings = Settings::from_env().unwrap_or_else(|e| {
        eprintln!("failed to load configuration: {e}");
        std::process::exit(1);
    });

    rust_enterprise::run(settings).await
}
