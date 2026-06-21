---
title: "feat: Actix-web + PostgreSQL Enterprise Template"
type: feat
date: 2026-06-21
depth: deep
origin: docs/brainstorms/2026-06-21-actix-rust-template-requirements.md
status: ready
---

# feat: Actix-web + PostgreSQL Enterprise Template

## Summary

Build a greenfield, runnable **Actix-web + PostgreSQL** project template with a layered modular
architecture (controller → service → repository, with DTOs), single crate (`src/lib.rs` + thin
`src/main.rs`), and three worked example modules — `health`, `users` (CRUD), and `auth` (JWT). The
template ships cross-cutting middleware (request-id logging, Redis rate limiting, JWT auth guard),
structured JSON logging, Prometheus metrics, health/readiness probes, sqlx migrations, OpenAPI/Swagger,
and a full testing discipline: per-module unit tests with mocked repositories and full-flow integration
tests against real Postgres + real Redis with third-party HTTP mocked. The output must `cargo build`
and `cargo test` cleanly and serve as a copy-and-extend starting point for enterprise APIs.

This plan builds entirely from the origin requirements doc
(`docs/brainstorms/2026-06-21-actix-rust-template-requirements.md`) and is grounded in 2026
version-specific research (see Sources & Research).

---

## Problem Frame

There is no canonical "Actix clean-architecture enterprise template" with broad community endorsement —
teams adapt Zero2Prod ad hoc. This template fills that gap with an opinionated, idiomatic, fully-tested
starting point that demonstrates the repository pattern, dependency injection, error handling, and a
test strategy that an AI agent or human can replicate per new module.

**In scope:** the template scaffold, three example modules, cross-cutting infrastructure, tests, Docker
Compose, Dockerfile, CI offline-build wiring, and AI/human context docs.

**Out of scope:** a published crate/library, multi-database support, Cargo workspace multi-crate split,
production secrets management, and any real third-party integration (the third-party client is a mocked
example only).

---

## Requirements

Traced from the origin document. Each implementation unit cites these R-IDs.

- **R1** — Layered modular architecture: each domain module under `src/modules/<name>/` holds
  `controller.rs`, `service.rs`, `dto.rs`, and (when needed) `repository.rs`, declared by a per-folder
  `mod.rs` (no shared `modules.rs`). (see origin: "Keputusan Arsitektur", "Struktur Folder Target")
- **R2** — sqlx async access to PostgreSQL via a shared `PgPool`; repositories own the pool.
- **R3** — Repository pattern: each repo is a **trait** + concrete sqlx impl; services depend on the
  trait so they can be unit-tested with mockall mocks.
- **R4** — Single crate: `src/lib.rs` (logic + app factory) + thin `src/main.rs`; integration tests
  import the crate as a library.
- **R5** — Error handling: `thiserror` `AppError` implementing `actix_web::ResponseError`, returning a
  consistent JSON error envelope with correct status codes.
- **R6** — Routing: each module exposes `fn configure(cfg: &mut ServiceConfig)` **inside `controller.rs`**.
- **R7** — Auth module: JWT stateless, argon2 password hashing, custom extractor for protected routes.
- **R8** — Structured logging: `tracing` + `tracing-subscriber` JSON output with request correlation.
- **R9** — Middleware: request logging (request_id), Redis-backed rate limiting (429 + `Retry-After`),
  JWT auth guard.
- **R10** — Rate limiting backed by Redis.
- **R11** — Observability: `/health` (liveness) + `/health/ready` (readiness: DB + Redis ping); `/metrics`
  Prometheus endpoint; request tracing via request_id propagated to logs and spans.
- **R12** — Migrations via sqlx-cli (`migrations/`), run at startup + available manually.
- **R13** — Config from environment via `dotenvy` + `.env.example`.
- **R14** — DTO validation via `validator`.
- **R15** — OpenAPI/Swagger via `utoipa` + `utoipa-swagger-ui`.
- **R16** — Three example modules: `health` (no repo), `users` (CRUD), `auth` (register/login/protected).
- **R17** — Unit tests inside each module via `#[cfg(test)] mod tests`, structured as
  `mod <method> → mod positives|negatives|edge_cases → test fns`, covering positives, negatives, edge cases.
- **R18** — Integration tests in `tests/integrations/` covering full business-logic flows
  (positives/negatives/edge cases) against **real** Postgres + **real** Redis, with third-party HTTP **mocked**.
- **R19** — Docker Compose (Postgres + Redis) + multi-stage Dockerfile.
- **R20** — Docs: root `CLAUDE.md` + `README.md`, `README.md` in `src/modules/` and each module folder,
  `README.md` in `tests/`. `CLAUDE.md` must state the rule: any code change touching
  architecture/convention/commands must update the relevant `CLAUDE.md`/`README.md` in the same change.

---

## Key Technical Decisions

- **KTD1 — `async-trait` for repository traits (load-bearing).** Repository traits use
  `#[cfg_attr(test, mockall::automock)]` above `#[async_trait::async_trait]`. Native async-fn-in-traits
  is *not* dyn-compatible and is unsupported by mockall's `#[automock]`; both `Arc<dyn Repo>` injection
  and unit mocking require `async-trait`. The boxed-future cost is negligible next to DB latency.
  (Rationale from research; see Sources.)
- **KTD2 — DI via `Arc<dyn Trait>` + `web::Data<Service>`.** Services hold `Arc<dyn XxxRepository + Send + Sync>`;
  each service is registered as its own `web::Data<Service>`. Shared infra (`PgPool`, Redis pool, `Config`)
  is registered as separate `web::Data` entries. No generics-on-service (leaks impl type into controllers),
  no DI-container crate. Build pools/`Data` **once outside** the `HttpServer::new` closure and clone in.
- **KTD3 — Global `AppError`.** One `thiserror` enum with variants (`NotFound`, `Validation`, `Unauthorized`,
  `Forbidden`, `Conflict`, `Database`, `RateLimited`, `Internal`). `status_code()` centralizes status mapping;
  `error_response()` returns a JSON envelope `{ "error": { "code", "message", "request_id" } }`. Internals are
  logged inward (`tracing::error!`) and sanitized outward. `sqlx::Error::RowNotFound` converts to
  `AppError::NotFound` at the repository boundary so services speak domain language.
- **KTD4 — Test isolation via `#[sqlx::test]`.** Integration tests use `#[sqlx::test]` (fresh DB per test,
  auto-runs migrations, parallel-safe) + a `spawn_app(pool)` helper binding to port 0 + `reqwest` client.
  Redis isolation via a **per-test UUID key-prefix** injected through config. Rejected alternatives:
  transaction-rollback (leaks test concerns into prod signatures, can't test code that commits) and
  truncate-between-tests (forces serial execution).
- **KTD5 — JWT crypto backend = `rust_crypto`.** `jsonwebtoken = { version = "10", features = ["rust_crypto"] }`.
  v10 made the crypto backend opt-in; `rust_crypto` is pure-Rust and keeps the multi-stage Docker build
  trivial (no cmake/C toolchain). `aws_lc_rs` is faster/FIPS-friendly but adds build-time native deps —
  documented as a one-line swap in `CLAUDE.md`. HS256 with `EncodingKey::from_secret`; `exp` always set.
- **KTD6 — Argon2 on a blocking pool.** Password hashing/verify runs inside `actix_web::web::block` /
  `spawn_blocking` so CPU-heavy hashing never stalls async workers. `argon2 = "0.5"` (0.6 is still RC).
- **KTD7 — Metrics via `actix-web-prom`.** One middleware auto-instruments HTTP request/duration metrics
  and serves `/metrics`; custom counters register on its underlying `prometheus` registry. Chosen over
  `metrics` + exporter (no auto HTTP instrumentation) for a self-contained template.
- **KTD8 — Redis via `deadpool-redis 0.23`** (over bare `redis 1.x`) for a clean async pool under load.
  Fixed-window limiter: `INCR` + `EXPIRE` keyed by client identity (IP, or user id when authenticated);
  return `429` + `Retry-After` when the window count exceeds the limit.
- **KTD9 — sqlx 0.9 offline builds.** Features `["runtime-tokio","tls-rustls","postgres","macros","migrate","uuid","chrono"]`.
  Commit the `.sqlx/` dir (`cargo sqlx prepare`) and set `SQLX_OFFLINE=true` in CI/Docker so builds need no DB.
- **KTD10 — Migrations at startup + CLI.** `sqlx::migrate!("./migrations").run(&pool)` on boot; `sqlx migrate run`
  available for ops. Multi-replica race is serialized by sqlx's advisory lock (documented caveat).
- **KTD11 — Third-party demo client behind a trait.** A `NotificationClient` trait (default impl: HTTP
  email/notification sender) called on user registration, with `base_url` injected via `Config`. This is the
  seam wiremock mocks in integration tests and mockall mocks in unit tests. It is an illustrative example, not
  a real integration.
- **KTD12 — Graceful shutdown.** Capture `ServerHandle`; on SIGTERM flip `/health/ready` to failing first
  (drain), then `handle.stop(true)`. Default `shutdown_timeout` documented.

---

## Output Structure

```
.
├── Cargo.toml
├── .env.example
├── .sqlx/                       # committed offline query metadata (SQLX_OFFLINE)
├── CLAUDE.md                    # AI guide + self-update rule
├── README.md
├── docker-compose.yml           # Postgres + Redis
├── Dockerfile                   # multi-stage, SQLX_OFFLINE=true
├── .github/workflows/ci.yml     # fmt, clippy, test (offline build)
├── migrations/                  # 0001_users.sql (+ reversible pairs)
├── src/
│   ├── main.rs                  # load config, init observability, build pools, run + graceful shutdown
│   ├── lib.rs                   # app factory: build web::Data, wire module configure() fns
│   ├── config.rs                # Settings from env (dotenvy + config crate)
│   ├── error.rs                 # AppError + ResponseError + JSON envelope
│   ├── db.rs                    # PgPool builder + run migrations
│   ├── redis.rs                 # deadpool-redis pool builder
│   ├── observability.rs         # tracing JSON init + EnvFilter; metrics setup
│   ├── openapi.rs               # #[derive(OpenApi)] ApiDoc aggregating module schemas/paths
│   ├── middleware/
│   │   ├── mod.rs
│   │   ├── request_logging.rs   # request_id + tracing span + structured request/response logs
│   │   ├── rate_limit.rs        # Redis fixed-window limiter; 429 + Retry-After
│   │   └── auth.rs              # AuthUser extractor (FromRequest) decoding JWT
│   └── modules/
│       ├── README.md            # AI context: module list + layered pattern
│       ├── mod.rs               # pub mod health; users; auth;
│       ├── health/
│       │   ├── README.md
│       │   ├── mod.rs
│       │   ├── controller.rs    # configure(cfg) + /health, /health/ready + unit tests
│       │   ├── service.rs       # readiness checks (DB + Redis ping) + unit tests
│       │   └── dto.rs
│       ├── users/
│       │   ├── README.md
│       │   ├── mod.rs
│       │   ├── controller.rs
│       │   ├── service.rs
│       │   ├── dto.rs
│       │   └── repository.rs    # UsersRepository trait + PgUsersRepository
│       └── auth/
│           ├── README.md
│           ├── mod.rs
│           ├── controller.rs    # register/login + configure(cfg)
│           ├── service.rs       # argon2 verify, JWT issue, calls NotificationClient
│           ├── dto.rs           # RegisterRequest, LoginRequest, TokenResponse, Claims
│           ├── repository.rs    # credential access (reuses users table)
│           ├── jwt.rs           # encode/decode helpers
│           └── notification.rs  # NotificationClient trait + HTTP impl (3rd-party demo seam)
└── tests/
    ├── README.md                # integration test strategy + prerequisites
    └── integrations/
        ├── mod.rs
        ├── helpers.rs           # TestApp { address, db_pool, redis_prefix }, spawn_app(pool)
        ├── health.rs
        ├── users.rs
        └── auth.rs              # full flow: register → login → protected; positives/negatives/edge
```

The tree is a scope declaration; per-unit `**Files:**` are authoritative.

---

## High-Level Technical Design

### Request lifecycle (middleware + layering)

```mermaid
flowchart TB
    Client[Client] --> RL[Middleware: rate_limit<br/>Redis INCR+EXPIRE → 429?]
    RL --> RID[Middleware: request_logging<br/>assign request_id + span]
    RID --> Auth{Protected route?}
    Auth -->|yes| Ext[AuthUser extractor<br/>decode JWT → Claims]
    Auth -->|no| Ctrl
    Ext --> Ctrl[Controller handler<br/>parse + validate DTO]
    Ctrl --> Svc[Service<br/>business logic]
    Svc --> Repo[Repository trait<br/>Arc dyn]
    Repo --> PG[(PostgreSQL<br/>sqlx PgPool)]
    Svc -.calls.-> NC[NotificationClient trait<br/>HTTP / wiremock in tests]
    Svc --> Err{Result}
    Err -->|Err AppError| RE[ResponseError<br/>JSON envelope + status]
    Err -->|Ok| Resp[HttpResponse]
    RE --> Client
    Resp --> Client
```

### Dependency injection wiring (startup, in `lib.rs`)

```mermaid
flowchart LR
    Cfg[Config] --> Pool[PgPool]
    Cfg --> RPool[Redis pool]
    Pool --> UR[PgUsersRepository] --> UArc[Arc dyn UsersRepository]
    UArc --> US[UserService] --> UD[web::Data UserService]
    Pool --> AR[PgAuthRepository] --> AArc[Arc dyn AuthRepository]
    Cfg --> NCimpl[HttpNotificationClient] --> NArc[Arc dyn NotificationClient]
    AArc --> AS[AuthService]
    NArc --> AS
    AS --> AD[web::Data AuthService]
    Pool --> PData[web::Data PgPool]
    RPool --> RData[web::Data Redis pool]
    Cfg --> CData[web::Data Config]
```

Both diagrams render authoritative content; prose in the units governs on any disagreement.

---

## Implementation Units

Units are dependency-ordered; each is a candidate atomic commit. Unit tests live beside the code per R17.

### U1. Project foundation: Cargo manifest, crate split, config

**Goal:** Establish a compiling skeleton: `Cargo.toml` with pinned deps, `src/lib.rs` + thin `src/main.rs`,
`config.rs`, and the empty module tree wiring so the project builds and boots.

**Requirements:** R1, R4, R6, R13.

**Dependencies:** none.

**Files:** `Cargo.toml`, `src/main.rs`, `src/lib.rs`, `src/config.rs`, `src/modules/mod.rs`,
`.env.example`, `src/config.rs` tests in `#[cfg(test)]`.

**Approach:** Pin versions per research (KTD9, KTD5, KTD7, KTD8): `actix-web 4.14`, `sqlx 0.9`,
`jsonwebtoken 10 (rust_crypto)`, `argon2 0.5`, `utoipa 5` + `utoipa-swagger-ui 9`, `tracing` +
`tracing-subscriber 0.3 (env-filter,json,fmt)`, `tracing-actix-web 0.7`, `actix-web-prom 0.10`,
`deadpool-redis 0.23` + `redis 1 (tokio-comp)`, `validator 0.20 (derive)`, `async-trait 0.1`,
`thiserror 2`, `dotenvy`, `config`, `uuid`, `chrono`, `serde`; dev-deps `mockall 0.14`, `wiremock 0.6`,
`reqwest`. `lib.rs` exposes a `run(listener, deps) -> Server` app factory (Zero2Prod style) so tests can
call it; `main.rs` calls `dotenvy::dotenv().ok()`, loads `Config`, then delegates. `Config` is a typed
`Settings` struct (DB url, Redis url, JWT secret, bind addr, rate-limit window/max, notification base url).

**Patterns to follow:** Zero2Prod lib/main split and app-factory `run()` (see Sources).

**Test scenarios:**
- Config positives: loads all fields from a complete env set.
- Config negatives: missing `DATABASE_URL` / `JWT_SECRET` returns a clear config error.
- Config edge cases: invalid integer for rate-limit window is rejected; bind addr defaults applied when optional.

**Verification:** `cargo build` succeeds; `cargo run` boots and binds (DB optional at this unit if pool init is deferred to U2).

---

### U2. Shared infrastructure: AppError, DB pool + migrations, Redis pool, observability

**Goal:** Implement the cross-cutting foundation every module depends on.

**Requirements:** R2, R5, R8, R10, R11, R12.

**Dependencies:** U1.

**Files:** `src/error.rs`, `src/db.rs`, `src/redis.rs`, `src/observability.rs`, `migrations/0001_users.sql`,
unit tests in `error.rs` (`#[cfg(test)]`).

**Approach:** `AppError` per KTD3 with `status_code()` + JSON `error_response()`; `From<sqlx::Error>` and
`From<validator::ValidationErrors>` conversions (validation → 422). `db.rs`: `PgPoolOptions` builder +
`run_migrations(pool)` wrapping `sqlx::migrate!`. `redis.rs`: deadpool-redis pool from URL. `observability.rs`:
`init_tracing()` (registry + `EnvFilter` default `info` + JSON fmt layer with current span) and a `metrics()`
builder returning the `actix-web-prom` middleware. First migration creates `users` (id uuid pk, email unique
citext/text, password_hash text, name text, created_at timestamptz). Run `cargo sqlx prepare` to seed `.sqlx/`.

**Patterns to follow:** Actix `ResponseError` JSON override; sqlx `migrate!` macro.

**Test scenarios:**
- `AppError::status_code` positives: each variant maps to the expected status (NotFound→404, Validation→422,
  Unauthorized→401, Forbidden→403, Conflict→409, RateLimited→429, Database/Internal→500).
- `error_response` positives: body is the JSON envelope shape with `code`/`message` fields.
- Negatives: `Database`/`Internal` variants emit a sanitized message (no SQL/internal detail leaked) in the body.
- Edge cases: `From<sqlx::Error::RowNotFound>` maps to `NotFound`; `From<ValidationErrors>` maps to `Validation`.
- `Test expectation: none` for `db.rs`/`redis.rs` pool builders here — real-connection behavior is covered by U8 integration tests.

**Verification:** `cargo build` succeeds with `SQLX_OFFLINE=true`; `error.rs` unit tests pass; `.sqlx/` committed.

---

### U3. Middleware: request logging, rate limiting, auth extractor

**Goal:** Implement the three cross-cutting middleware/extractors.

**Requirements:** R7, R9, R10, R11.

**Dependencies:** U2.

**Files:** `src/middleware/mod.rs`, `src/middleware/request_logging.rs`, `src/middleware/rate_limit.rs`,
`src/middleware/auth.rs`, unit tests in each (`#[cfg(test)]`).

**Approach:** `request_logging` generates/propagates a `request_id` (header `x-request-id` if present, else
new UUID), opens a tracing span, and records method/path/status/latency; the id is stashed in request
extensions so `AppError::error_response` can read it. `rate_limit` (KTD8) computes a client key, runs
`INCR`+`EXPIRE` against the Redis pool, and short-circuits with `429` + `Retry-After` when over the limit;
key prefix comes from `Config` (enables per-test isolation, KTD4). `auth.rs` is an `AuthUser` extractor
implementing `FromRequest` that pulls the `Config`/decoding key from `web::Data`, parses the `Authorization:
Bearer` header, decodes the JWT into `Claims`, and yields a typed `AuthUser`; missing/invalid → `AppError::Unauthorized`.

**Patterns to follow:** Actix `Transform`/`Service` middleware; `FromRequest` extractor returning a future.

**Test scenarios:**
- rate_limit positives: under the limit passes through; counter increments.
- rate_limit negatives: at/over the limit returns 429 with a `Retry-After` header.
- rate_limit edge cases: first request in a new window sets expiry; distinct client keys are independent;
  distinct test prefixes don't collide.
- auth extractor positives: valid `Bearer` token yields `AuthUser` with expected claims.
- auth extractor negatives: missing header / malformed header / expired token / wrong signature → Unauthorized.
- request_logging positives: response carries an `x-request-id`; an incoming id is preserved.
- (rate_limit/request_logging tests that need Redis use a real connection guarded by env, or are deferred to U8 — note which in code.)

**Verification:** unit tests pass; middleware compiles into the app factory without type-mismatch on `web::Data`.

---

### U4. `health` module (liveness + readiness)

**Goal:** First worked module — minimal, repository-less — demonstrating the layered shape and `configure()`.

**Requirements:** R1, R6, R11, R16, R17.

**Dependencies:** U2.

**Files:** `src/modules/health/mod.rs`, `src/modules/health/controller.rs`, `src/modules/health/service.rs`,
`src/modules/health/dto.rs`, `src/modules/health/README.md`.

**Approach:** `controller.rs` exposes `configure(cfg)` registering `GET /health` (always 200) and
`GET /health/ready`. `service.rs` runs readiness checks: `SELECT 1` via `PgPool` and a Redis `PING`,
returning a `ReadinessStatus` DTO. `health` has no repository (R16) — it depends on infra `web::Data`
directly, demonstrating the "repo optional" case.

**Patterns to follow:** per-module `configure(cfg)` in `controller.rs` (KTD2, R6).

**Test scenarios:**
- liveness positives: `/health` returns 200 with `{status:"ok"}` (controller unit test via `actix_web::test`).
- readiness positives: both checks healthy → 200 `ready`.
- readiness negatives: DB check failure → 503 with degraded body; Redis failure → 503.
- readiness edge cases: one healthy + one unhealthy still reports not-ready.
- (Full readiness against real deps is also exercised in U8.)

**Verification:** `/health` and `/health/ready` reachable when wired in `lib.rs`; unit tests pass.

---

### U5. `users` module (CRUD with repository pattern)

**Goal:** The canonical repository-pattern reference: trait + sqlx impl, DTO ↔ entity, validated input,
service unit-tested with a mock repo.

**Requirements:** R1, R2, R3, R5, R6, R14, R16, R17.

**Dependencies:** U2.

**Files:** `src/modules/users/mod.rs`, `src/modules/users/controller.rs`, `src/modules/users/service.rs`,
`src/modules/users/repository.rs`, `src/modules/users/dto.rs`, `src/modules/users/README.md`.

**Approach:** `repository.rs` defines `#[cfg_attr(test, automock)] #[async_trait] trait UsersRepository:
Send + Sync` (create/find_by_id/find_by_email/list/update/delete) + `PgUsersRepository { pool }` (KTD1).
`RowNotFound` → `AppError::NotFound` at this boundary (KTD3). `service.rs` holds
`Arc<dyn UsersRepository + Send + Sync>` and enforces domain rules (e.g., unique email → `Conflict`).
`dto.rs` derives `Deserialize, Validate, ToSchema`; `controller.rs` `configure(cfg)` registers a
`/users` scope, validates DTOs (`.validate()?` → 422), and returns response DTOs (never the DB entity).

**Patterns to follow:** `Arc<dyn Repo>` + `web::Data<Service>` (KTD2); mock-at-trait-boundary (KTD1, KTD4).

**Test scenarios (service, with `MockUsersRepository`):**
- create positives: valid input returns created user DTO; repo `create` called once with mapped values.
- create negatives: duplicate email (repo returns Conflict / unique violation) → `AppError::Conflict`;
  invalid DTO (bad email, empty name) → `Validation`.
- create edge cases: name at max length accepted; email normalized/trimmed.
- get positives: existing id returns user. get negatives: missing id → `NotFound`.
- update/delete positives + negatives (missing id → `NotFound`).
- list edge cases: empty table returns empty list; pagination bounds (limit 0 / large limit) handled.

**Verification:** service unit tests pass with no DB; `/users` endpoints compile and wire via `configure()`.

---

### U6. `auth` module (register, login, JWT, protected route, third-party seam)

**Goal:** Authentication flow demonstrating argon2, JWT issuance, the `AuthUser` guard on a protected
endpoint, and an outbound third-party client behind a trait.

**Requirements:** R1, R3, R5, R6, R7, R14, R16, R17.

**Dependencies:** U3 (auth extractor), U5 (users table/repository pattern).

**Files:** `src/modules/auth/mod.rs`, `src/modules/auth/controller.rs`, `src/modules/auth/service.rs`,
`src/modules/auth/repository.rs`, `src/modules/auth/dto.rs`, `src/modules/auth/jwt.rs`,
`src/modules/auth/notification.rs`, `src/modules/auth/README.md`.

**Approach:** `jwt.rs` wraps encode/decode (HS256, `exp` set, KTD5). `notification.rs` defines
`#[cfg_attr(test, automock)] #[async_trait] trait NotificationClient` + `HttpNotificationClient { base_url, http }`
(KTD11). `service.rs` holds `Arc<dyn AuthRepository>` + `Arc<dyn NotificationClient>`: register hashes the
password with argon2 on a blocking pool (KTD6), persists via repo, fires a notification, and returns a token;
login verifies the hash and issues a JWT; a `GET /auth/me` protected handler takes the `AuthUser` extractor.
`controller.rs` `configure(cfg)` registers `/auth/register`, `/auth/login`, `/auth/me`. Bad credentials →
`Unauthorized`; duplicate registration → `Conflict`.

**Execution note:** Implement the register/login service logic test-first against the `NotificationClient`
and `AuthRepository` mocks — the credential and token-issuance contract is the riskiest surface.

**Patterns to follow:** argon2 PHC string hash/verify; `FromRequest` `AuthUser` (U3); mock-at-trait-boundary.

**Test scenarios (service, mocked repo + mocked NotificationClient):**
- register positives: new email → user persisted, notification sent once, token returned.
- register negatives: duplicate email → `Conflict` and notification NOT sent; invalid DTO → `Validation`.
- register edge cases: password at min length boundary accepted; whitespace-only name rejected.
- login positives: correct password → valid JWT whose decoded claims match the user.
- login negatives: wrong password → `Unauthorized`; unknown email → `Unauthorized` (no user-enumeration signal).
- jwt edge cases: expired token fails decode; tampered signature fails decode.
- `/auth/me` positives: valid token → user; negatives: no/invalid token → `Unauthorized`.

**Verification:** auth service unit tests pass with mocks; protected route rejects missing/invalid tokens.

---

### U7. App assembly + OpenAPI/Swagger

**Goal:** Wire everything in the app factory and expose API docs.

**Requirements:** R4, R6, R11, R15.

**Dependencies:** U3, U4, U5, U6.

**Files:** `src/lib.rs` (final wiring), `src/openapi.rs`, `src/main.rs` (graceful shutdown), updates to each
module `controller.rs` for `#[utoipa::path]` annotations and `dto.rs` for `ToSchema`.

**Approach:** `lib.rs` builds `web::Data` for `Config`, `PgPool`, Redis pool, and each service (KTD2),
`.wrap`s the metrics middleware (KTD7), `TracingLogger`, `request_logging`, and `rate_limit`, then
`.configure`s each module. `openapi.rs` aggregates paths/schemas into `ApiDoc`; mount
`SwaggerUi::new("/swagger-ui/{_:.*}").url("/api-docs/openapi.json", ApiDoc::openapi())`. `main.rs` adds
graceful shutdown (KTD12): capture `ServerHandle`, on SIGTERM flip readiness then `stop(true)`.

**Patterns to follow:** build `Data` once outside the `HttpServer::new` closure (KTD2 pitfall);
utoipa `actix_extras` annotations.

**Test scenarios:**
- App-factory smoke (via `actix_web::test`): app builds; `/swagger-ui/` and `/api-docs/openapi.json` reachable;
  `/metrics` returns Prometheus text.
- Edge: a route registered under a module scope resolves through the assembled app.
- `Test expectation: none` for the graceful-shutdown wiring (runtime-signal behavior; documented, exercised manually).

**Verification:** `cargo run` serves all endpoints + Swagger UI + `/metrics`; OpenAPI JSON validates.

---

### U8. Integration tests (real Postgres + real Redis, third-party mocked)

**Goal:** Full-flow integration coverage per R18 using `#[sqlx::test]` + `spawn_app` + wiremock.

**Requirements:** R4, R7, R10, R11, R16, R18.

**Dependencies:** U7.

**Files:** `tests/integrations/mod.rs`, `tests/integrations/helpers.rs`, `tests/integrations/health.rs`,
`tests/integrations/users.rs`, `tests/integrations/auth.rs`, `tests/README.md`.

**Approach:** `helpers.rs` exposes `TestApp { address, db_pool, redis_prefix }` and
`spawn_app(pool) -> TestApp` (bind port 0, `tokio::spawn` the server with the test's `PgPool`, generate a
UUID Redis key-prefix per test → KTD4). Each test fn is `#[sqlx::test]` (fresh DB, auto-migrated). A
`wiremock::MockServer` stands in for the `NotificationClient` upstream; its `.uri()` is injected via the
test `Config`. Tests drive the app with `reqwest`.

**Execution note:** Start with a failing full-flow auth test (register → login → `/auth/me`) to lock the
HTTP contract before filling finer cases.

**Test scenarios:**
- auth full-flow positives: register → 200 + token; login → 200 + token; `/auth/me` with token → 200 user;
  Covers F-flow register→login→protected. Assert wiremock received exactly one notification call on register.
- auth negatives: login wrong password → 401; `/auth/me` without token → 401; duplicate register → 409 and
  wiremock received zero calls.
- auth edge cases: expired token (short-exp config) → 401; rate-limit exceeded on `/auth/login` → 429 + `Retry-After`.
- users CRUD positives: create → get → list → update → delete round-trip persists in real Postgres.
- users negatives: duplicate email → 409; get missing → 404; invalid DTO → 422.
- health: `/health` 200; `/health/ready` 200 with real DB+Redis up.
- redis isolation edge: two tests with distinct prefixes do not interfere with rate-limit counters.

**Verification:** `cargo test` (with Postgres + Redis from docker-compose) passes all integration tests in parallel;
failing tests leave their DB for inspection (sqlx::test behavior).

---

### U9. Docker, CI, and documentation

**Goal:** Make the template runnable and onboardable; ship AI/human context docs and the CLAUDE.md self-update rule.

**Requirements:** R12, R13, R19, R20.

**Dependencies:** U7 (compose/Docker must run the assembled app); docs reflect U1–U8.

**Files:** `docker-compose.yml`, `Dockerfile`, `.github/workflows/ci.yml`, `README.md`, `CLAUDE.md`,
`src/modules/README.md`, `src/modules/health/README.md`, `src/modules/users/README.md`,
`src/modules/auth/README.md`, `tests/README.md`, `.env.example` (finalize).

**Approach:** `docker-compose.yml` runs Postgres + Redis with healthchecks and dev env. `Dockerfile`
multi-stage (builder with `SQLX_OFFLINE=true` using committed `.sqlx/`, slim runtime image). `ci.yml`:
`cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` with Postgres+Redis services and
`SQLX_OFFLINE=true` for build. Root `README.md`: setup/run/test. Root `CLAUDE.md`: architecture, module
convention (`mod.rs` per folder), layered pattern, test discipline (positives/negatives/edge cases + the
nested-`mod` structure), commands (`cargo build/test`, `sqlx migrate run`, `cargo sqlx prepare`, docker
compose), the `aws_lc_rs` swap note (KTD5), **and the self-update rule (R20)**: any code change touching
architecture/convention/commands must update the relevant `CLAUDE.md`/`README.md` in the same change. Per-folder
READMEs give concise module purpose/scope for AI context.

**Patterns to follow:** multi-stage Rust Docker build with cargo dependency caching; GH Actions service containers.

**Test scenarios:**
- `Test expectation: none` — this unit is config/docs/scaffolding with no behavioral code. Verification is by
  running the toolchain, not unit tests.

**Verification:** `docker compose up` brings up Postgres+Redis; `docker build` produces a runnable image using
offline sqlx data; CI workflow is syntactically valid and the documented commands succeed locally; all required
README/CLAUDE files exist with the self-update rule present.

---

## Scope Boundaries

### In scope
The full template: foundation, three example modules, cross-cutting infra/middleware, observability, unit +
integration tests, Docker Compose, Dockerfile, CI offline build, and context docs (U1–U9).

### Deferred to Follow-Up Work
- Refresh tokens / token revocation (current: JWT stateless only) — origin open question.
- Response caching layer in Redis (Redis currently used for rate limiting only).
- A real third-party integration (the `NotificationClient` is a mocked demo seam).
- A dedicated migration job for strict multi-replica deploys (startup migration with advisory lock ships now).

### Outside this template's identity
- Multi-database support; Cargo workspace multi-crate split; production secrets management; publishing as a crate.

---

## Risks & Dependencies

- **sqlx 0.9 is a fresh major.** Split `runtime-tokio`+`tls-rustls` features; dynamic queries need
  `AssertSqlSafe`/`raw_sql`; re-run `cargo sqlx prepare` and commit `.sqlx/`. *Mitigation:* macros take string
  literals (unaffected); KTD9 pins features and offline flow.
- **jsonwebtoken 10 backend opt-in.** Defaults won't sign/verify. *Mitigation:* KTD5 enables `rust_crypto`
  explicitly. Stay on 10.x (CVE-2026-25537 affected ≤9.3.1).
- **async-trait + mockall macro order.** `#[automock]` must sit above `#[async_trait]`; keep repository
  signatures simple (owned/`Copy` ids, `&self`) to avoid known automock lifetime footguns.
- **Argon2 blocking.** Must run on a blocking pool (KTD6) or it stalls async workers.
- **Integration tests need real services.** `cargo test` requires Postgres + Redis (docker-compose) and
  `SQLX_OFFLINE=true` for the build step. CI must provision service containers.
- **External dependency:** developer machine/CI needs Docker (Postgres + Redis) and the Rust 2024 toolchain
  (rustc ≥ 1.93).

---

## Alternatives Considered

- **Generics (`Service<R: Repo>`) instead of `Arc<dyn Repo>`.** Zero dynamic-dispatch cost but leaks the
  concrete impl type into controllers and `web::Data`, explodes monomorphization, and complicates
  `configure()`. Rejected (KTD2) — dispatch cost is negligible next to DB round-trips.
- **Transaction-rollback-per-test / truncate-between-tests** for DB isolation. Rollback leaks test concerns
  into production signatures and can't test commit paths; truncate forces serial execution. Rejected for
  `#[sqlx::test]` db-per-test (KTD4).
- **`metrics` + `metrics-exporter-prometheus`** instead of `actix-web-prom`. More flexible facade but no
  automatic HTTP instrumentation; more wiring. Rejected for a self-contained template (KTD7).
- **DI-container crate (`coi-actix-web`).** Adds a macro/runtime abstraction that obscures idiomatic Actix and
  is thinly maintained. Rejected for transparent manual `Arc<dyn>` + `web::Data`.
- **`foo.rs` + `foo/` module style** instead of `mod.rs` per folder. Purely stylistic; the origin chose
  `mod.rs` per folder for self-contained, portable module folders (R1).

---

## Sources & Research

External research was **load-bearing** (shaped KTD1, KTD4, KTD5, KTD7, KTD8, KTD9, KTD10, KTD12 and version pins).

- **Zero to Production in Rust** (Luca Palmieri) — lib/main split, `spawn_app`, integration-test skeleton,
  config, graceful shutdown. Primary prior art. <https://www.zero2prod.com/> ·
  <https://lpalmieri.com/posts/skeleton-and-principles-for-a-maintainable-test-suite/>
- **sqlx 0.9** release notes & `#[sqlx::test]` docs — feature split, offline mode, db-per-test isolation.
  <https://docs.rs/sqlx/latest/sqlx/attr.test.html> · <https://github.com/launchbadge/sqlx/blob/main/CHANGELOG.md>
- **jsonwebtoken** docs/CHANGELOG — v10 crypto-backend opt-in. <https://docs.rs/jsonwebtoken>
- **mockall** `#[automock]` on `#[async_trait]`. <https://docs.rs/mockall>
- **Actix-web** errors guide & `ResponseError`. <https://actix.rs/docs/errors/> ·
  <https://docs.rs/actix-web/latest/actix_web/error/trait.ResponseError.html>
- **DI in Actix** (Arc<dyn> via web::Data). <https://leapcell.io/blog/dependency-injection-strategies-in-axum-and-actix-web>
- **utoipa-swagger-ui** mounting in Actix 4. <https://docs.rs/utoipa-swagger-ui/latest/utoipa_swagger_ui/>
- **deadpool-redis / redis 1.x**, **actix-web-prom 0.10**, **argon2 0.5**, **validator 0.20**,
  **tracing-subscriber 0.3** — current versions/idioms (crates.io, queried 2026-06-21).
- Origin requirements: `docs/brainstorms/2026-06-21-actix-rust-template-requirements.md`.
