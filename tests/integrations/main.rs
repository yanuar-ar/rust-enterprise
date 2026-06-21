//! Integration test crate (`tests/integrations/`).
//!
//! Each `#[sqlx::test]` gets a fresh, isolated database (migrations auto-applied)
//! and we spawn the real app on a random port (see `helpers::spawn_app`). Redis
//! is real (per-test key prefix); the third-party notification client is mocked
//! with `wiremock`.
//!
//! Requires running Postgres + Redis and `DATABASE_URL` / `REDIS_URL` set.

mod helpers;

mod auth;
mod health;
mod users;
