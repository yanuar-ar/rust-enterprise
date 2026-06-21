//! PostgreSQL connection pool and migration runner.

use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

/// Build a connection pool to the given database URL.
pub async fn connect(database_url: &str, max_connections: u32) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(max_connections)
        .connect(database_url)
        .await
}

/// Run all pending migrations embedded from the `migrations/` directory.
///
/// `sqlx::migrate!` embeds the migration files at compile time, so the deployed
/// binary needs no access to the source tree. A Postgres advisory lock serializes
/// concurrent runners across replicas.
pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    sqlx::migrate!("./migrations").run(pool).await
}
