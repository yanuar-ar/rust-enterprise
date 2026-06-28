# Integration tests

End-to-end tests for the full HTTP stack against **real** dependencies.

## Strategy
- **One test binary** — `tests/integrations.rs` is the entry; suites live in
  `tests/integrations/` (`helpers`, `health`, `users`, `auth`).
- **Database**: `#[sqlx::test]` provisions a fresh, isolated database per test
  (migrations auto-applied) and injects a `PgPool`. Failing tests keep their DB
  for inspection; passing tests are cleaned up.
- **App**: `helpers::spawn_app` binds port 0 and runs the real app factory
  (`rust_enterprise::build_server`) with the injected pool. Build request URLs via
  `app.api_url("/auth/login")` for versioned module routes (it prepends the
  `/api/v1` prefix from `openapi::API_V1`) and `app.url("/metrics")` for
  unversioned infra endpoints.
- **Redis**: real, with a unique per-test key prefix for isolation.
- **Third party**: the notification client points at a `wiremock` server
  (`base_url` injected via config), so no real outbound calls are made.

## Parallel-safe by design
Tests run concurrently (default `cargo test`) with no cross-test interference:
- **DB**: each test gets its own database (`#[sqlx::test]`).
- **Redis**: each app uses a unique UUID key prefix, so rate-limit counters never collide.
- **Network**: each app binds port 0 (a free random port).
- **Third party**: each test has its own `wiremock` server.

Verified green at `--test-threads=16`. No `--test-threads=1` needed.

## Prerequisites
Postgres + Redis running (see `docker-compose.yml`) and env set:

```bash
export DATABASE_URL=postgres://app:app@localhost:5433/app
export REDIS_URL=redis://localhost:6380
cargo test
```

`#[sqlx::test]` needs `DATABASE_URL` to create per-test databases.

## Coverage
- `health.rs` — liveness, readiness (DB+Redis up), `/metrics`.
- `users.rs` — full CRUD round-trip; duplicate (409), missing (404), invalid (422).
- `auth.rs` — register → login → `/api/v1/auth/me`; wrong password / no token (401);
  duplicate registration (409, no notification); expired token (401); rate limit
  (429 + `Retry-After`). Notification calls asserted via wiremock.
