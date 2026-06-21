//! Health module data-transfer objects.

use serde::Serialize;
use utoipa::ToSchema;

/// Liveness probe response.
#[derive(Debug, Serialize, ToSchema)]
pub struct LivenessResponse {
    /// Always `"ok"` when the process is serving requests.
    pub status: String,
}

/// Readiness probe response with per-dependency status.
#[derive(Debug, Serialize, ToSchema)]
pub struct ReadinessResponse {
    /// `"ready"` when all dependencies are healthy, else `"degraded"`.
    pub status: String,
    /// `"up"` / `"down"` for PostgreSQL.
    pub database: String,
    /// `"up"` / `"down"` for Redis.
    pub redis: String,
}
