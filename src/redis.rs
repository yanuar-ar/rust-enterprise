//! Redis connection pool (used by the rate-limiting middleware and readiness check).

use deadpool_redis::{Config, Pool, Runtime};

/// Re-export so call sites use `crate::redis::RedisPool` without depending on the
/// `deadpool_redis` crate path directly.
pub type RedisPool = Pool;

/// Build an async Redis connection pool from a URL (e.g. `redis://localhost:6379`).
pub fn connect(redis_url: &str) -> Result<RedisPool, deadpool_redis::CreatePoolError> {
    Config::from_url(redis_url).create_pool(Some(Runtime::Tokio1))
}
