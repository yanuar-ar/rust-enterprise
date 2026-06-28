# `health` module

Liveness and readiness probes. The minimal module shape: **no repository** — it
depends on the shared infra pools (`PgPool`, `RedisPool`) directly.

## Endpoints (mounted under the `/api/v1` version prefix)
| Method | Path                    | Auth | Description |
|--------|-------------------------|------|-------------|
| GET    | `/api/v1/health`        | none | Liveness — always 200 while the process serves. |
| GET    | `/api/v1/health/ready`  | none | Readiness — 200 when PostgreSQL and Redis are reachable, else 503. |

The controller registers version-relative routes (`/health`, `/health/ready`);
the `/api/v1` prefix is applied once in `lib.rs::configure_app` (constant
`openapi::API_V1`). The unversioned `/metrics` endpoint is separate (infra).

## Files
- `controller.rs` — `configure(cfg)` + handlers (`#[utoipa::path]` annotated).
- `service.rs` — `readiness()` aggregates `check_database` + `check_redis`; `ReadinessReport::is_ready()` is the decision.
- `dto.rs` — `LivenessResponse`, `ReadinessResponse`.

## Tests
- Unit: `is_ready()` combinations (positives/negatives/edge); liveness handler returns 200.
- Integration (`tests/integrations/health.rs`): real DB+Redis readiness.
