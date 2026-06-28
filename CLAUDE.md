# CLAUDE.md — guide for AI agents working in this repo

> **Doc-maintenance rule (required):** any code change that affects architecture,
> conventions, or commands MUST update the relevant docs in the **same change** —
> this `CLAUDE.md`, the root `README.md`, and the per-folder `README.md` files in
> `src/modules/`, each module, and `tests/`. Keep docs in sync with the code so
> this context stays accurate.

## What this is
An Actix-web + PostgreSQL enterprise API template with a layered modular
architecture. Single crate: `src/lib.rs` (all logic + app factory) + a thin
`src/main.rs`, so integration tests under `tests/` import the crate as a library.

## Architecture
- **Layers per module**: `controller → service → repository`, with `dto` at the
  HTTP boundary. Flow: handlers parse/validate DTOs → service holds business logic
  → repository does data access. Entities stay in the repository layer.
- **Modules** live in `src/modules/<name>/` each with its own `mod.rs` (no shared
  `modules.rs`). Routes register via each `controller::configure(cfg)`.
- **API versioning**: all module routes are mounted under a single `/api/v1`
  scope in `lib.rs::configure_app`. The prefix is defined **once** as
  `openapi::API_V1` (the single knob — bump it to add `/api/v2`). Controllers keep
  version-relative scopes (`/auth`, `/users`, `/health`) and `#[utoipa::path]`
  attributes stay relative; the OpenAPI doc advertises the prefix via `servers`
  (the `ServerAddon` modifier in `src/openapi.rs`). `/metrics`, `/swagger-ui`, and
  `/api-docs/openapi.json` are **unversioned** (infra / docs).
- **Dependency injection**: services hold `Arc<dyn XxxRepository>` (trait objects);
  each service + shared infra (`PgPool`, Redis pool, `Settings`) is a separate
  `web::Data`. Wired in `lib.rs::configure_app`. No DI-container crate.
- **Errors**: one `AppError` (`src/error.rs`, thiserror) implementing
  `ResponseError` → consistent JSON `{ "error": { "code", "message" } }`. Logs
  inward, sanitizes outward. Request correlation via the `x-request-id` header.
- **Cross-cutting** (`src/middleware/`): `request_logging` (request-id + tracing
  span), `rate_limit` (Redis fixed-window, 429 + Retry-After, fail-open), `auth`
  (`AuthUser` extractor + the canonical JWT encode/decode/Claims).
- **Observability**: JSON tracing (`observability::init_tracing`), Prometheus
  `/metrics` (`actix-web-prom`, unversioned), `/api/v1/health` + `/api/v1/health/ready`.
- **Auth**: stateless JWT (HS256, `jsonwebtoken` `rust_crypto` backend), argon2
  password hashing (`src/security.rs`) run on a blocking thread. Argon2 cost is
  **configurable** via `ARGON2_MEMORY_KIB` / `ARGON2_ITERATIONS` / `ARGON2_PARALLELISM`
  (defaults follow OWASP: 19 MiB, t=2, p=1); params are built once in
  `configure_app` and injected into the services. `auth` reuses `UsersRepository`
  (same users table). `NotificationClient` is an example third-party seam
  (best-effort; failure never fails registration).

## Conventions
- **Tests mirror TS describe/it** via nested modules:
  `mod <method> → mod positives|negatives|edge_cases → #[test]/#[tokio::test]`.
  Every unit must cover positives, negatives, and edge cases where applicable.
- Unit tests live beside code in `#[cfg(test)] mod tests`; services are tested with
  `mockall` mocks (no DB).
- Integration tests (`tests/integrations/`) use **real** Postgres + Redis with the
  third party mocked (`wiremock`). `#[sqlx::test]` gives a fresh DB per test;
  per-test Redis key-prefix + random port keep them **parallel-safe**.
- Repository traits: `#[cfg_attr(test, mockall::automock)]` above
  `#[async_trait::async_trait]` (order matters); native async-fn-in-traits would
  break `Arc<dyn>` injection and `automock`.
- Run `cargo fmt` + `cargo clippy` before every commit; keep the tree warning-clean.

## Commands
```bash
docker compose up -d                       # Postgres :5433, Redis :6380
cp .env.example .env                       # then: set -a && . ./.env && set +a
sqlx migrate run                           # apply migrations (sqlx-cli ^0.8)
cargo run                                  # run the server
cargo test                                 # unit + integration (needs DATABASE_URL + REDIS_URL)
cargo fmt --all && cargo clippy --all-targets --all-features -- -D warnings
cargo sqlx prepare                         # regenerate .sqlx/ after changing queries (commit it)
```

## Environment / version notes
- **sqlx 0.8** (not 0.9): sqlx-cli/lib 0.9 require rustc ≥ 1.94; this repo targets
  rustc 1.93. Revisit when the toolchain moves up.
- **jsonwebtoken 10** with the `rust_crypto` backend (pure Rust → simple Docker
  builds; avoids CVE-2026-25537 in ≤9.3.1). To switch to `aws_lc_rs` (faster,
  FIPS), change the feature in `Cargo.toml` and add cmake/clang to the builder image.
- **deadpool-redis 0.18 / redis 0.27** (0.x line) for rustc 1.93 compatibility.
- Local dev ports are remapped (Postgres **5433**, Redis **6380**) to avoid clashes
  with other local instances; CI uses the default 5432/6379.
- `.sqlx/` is committed; CI/Docker build with `SQLX_OFFLINE=true` (no DB at build).

## Adding a module
See `src/modules/README.md` (declare in `modules/mod.rs`, wire in
`lib.rs::configure_app`, register schemas/paths in `src/openapi.rs`, add tests).
