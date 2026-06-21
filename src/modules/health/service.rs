//! Health checks: liveness is implicit (the process answers); readiness pings
//! PostgreSQL and Redis. This module has no repository — it depends on the
//! shared infra pools directly, demonstrating the "repository optional" case.

use deadpool_redis::redis;
use sqlx::PgPool;

use crate::redis::RedisPool;

/// Outcome of a readiness check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadinessReport {
    pub database_ok: bool,
    pub redis_ok: bool,
}

impl ReadinessReport {
    /// The service is ready only when every dependency is healthy.
    pub fn is_ready(&self) -> bool {
        self.database_ok && self.redis_ok
    }
}

/// `true` if a trivial query against PostgreSQL succeeds.
pub async fn check_database(pool: &PgPool) -> bool {
    sqlx::query("SELECT 1").execute(pool).await.is_ok()
}

/// `true` if Redis answers `PING`.
pub async fn check_redis(pool: &RedisPool) -> bool {
    match pool.get().await {
        Ok(mut conn) => redis::cmd("PING")
            .query_async::<String>(&mut conn)
            .await
            .is_ok(),
        Err(_) => false,
    }
}

/// Run all readiness checks concurrently and aggregate.
pub async fn readiness(db: &PgPool, redis_pool: &RedisPool) -> ReadinessReport {
    let (database_ok, redis_ok) = futures_util::join!(check_database(db), check_redis(redis_pool));
    ReadinessReport {
        database_ok,
        redis_ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod is_ready {
        use super::*;

        mod positives {
            use super::*;

            #[test]
            fn ready_when_all_dependencies_up() {
                let report = ReadinessReport {
                    database_ok: true,
                    redis_ok: true,
                };
                assert!(report.is_ready());
            }
        }

        mod negatives {
            use super::*;

            #[test]
            fn not_ready_when_database_down() {
                let report = ReadinessReport {
                    database_ok: false,
                    redis_ok: true,
                };
                assert!(!report.is_ready());
            }

            #[test]
            fn not_ready_when_redis_down() {
                let report = ReadinessReport {
                    database_ok: true,
                    redis_ok: false,
                };
                assert!(!report.is_ready());
            }
        }

        mod edge_cases {
            use super::*;

            #[test]
            fn not_ready_when_all_down() {
                let report = ReadinessReport {
                    database_ok: false,
                    redis_ok: false,
                };
                assert!(!report.is_ready());
            }
        }
    }
}
