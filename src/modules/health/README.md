# `health` module

Liveness and readiness probes. The minimal module shape: **no repository** — it
depends on the shared infra pools (`PgPool`, `RedisPool`) directly.

## Endpoints
| Method | Path             | Auth | Description |
|--------|------------------|------|-------------|
| GET    | `/health`        | none | Liveness — always 200 while the process serves. |
| GET    | `/health/ready`  | none | Readiness — 200 when PostgreSQL and Redis are reachable, else 503. |

## Files
- `controller.rs` — `configure(cfg)` + handlers (`#[utoipa::path]` annotated).
- `service.rs` — `readiness()` aggregates `check_database` + `check_redis`; `ReadinessReport::is_ready()` is the decision.
- `dto.rs` — `LivenessResponse`, `ReadinessResponse`.

## Tests
- Unit: `is_ready()` combinations (positives/negatives/edge); liveness handler returns 200.
- Integration (`tests/integrations/health.rs`): real DB+Redis readiness.
