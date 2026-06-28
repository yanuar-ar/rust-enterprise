# rust-enterprise

An opinionated **Actix-web + PostgreSQL** project template with a layered, modular
architecture — a copy-and-extend starting point for enterprise APIs.

## Features
- Layered modules (controller → service → repository, with DTOs), one folder per
  domain with its own `mod.rs`.
- Async PostgreSQL via **sqlx**; repository pattern behind mockable traits.
- Stateless **JWT** auth (argon2 password hashing) with a protected-route extractor.
- Cross-cutting middleware: request-id logging, **Redis** rate limiting, auth guard.
- Structured **JSON logging** (tracing), **Prometheus** `/metrics`, health/readiness.
- Input validation (`validator`), **OpenAPI/Swagger UI**, sqlx migrations.
- Unit tests per module (mocked repos) + integration tests (real Postgres + Redis,
  third-party HTTP mocked with wiremock).

## Quick start
```bash
cp .env.example .env
docker compose up -d                 # Postgres (:5433) + Redis (:6380)
cargo install sqlx-cli --version ^0.8 --no-default-features --features postgres,rustls
sqlx migrate run                     # uses DATABASE_URL from .env
cargo run                            # serves on http://127.0.0.1:8080
```

Open Swagger UI at <http://localhost:8080/swagger-ui/>.

## Example requests
All module routes are served under the `/api/v1` version prefix (defined once as
`API_V1` in `src/openapi.rs`). `/metrics`, `/swagger-ui`, and `/api-docs` stay
unversioned.
```bash
curl localhost:8080/api/v1/health
curl -X POST localhost:8080/api/v1/auth/register \
  -H 'Content-Type: application/json' \
  -d '{"email":"a@b.com","name":"Alice","password":"supersecret"}'
TOKEN=$(curl -s -X POST localhost:8080/api/v1/auth/login \
  -H 'Content-Type: application/json' \
  -d '{"email":"a@b.com","password":"supersecret"}' | jq -r .access_token)
curl localhost:8080/api/v1/auth/me -H "Authorization: Bearer $TOKEN"
```

## Testing
```bash
set -a && . ./.env && set +a       # tests need DATABASE_URL + REDIS_URL
cargo test                          # unit + integration (parallel-safe)
```

## Layout
```
src/
  main.rs            # thin entrypoint
  lib.rs             # app factory (configure_app / build_server / run)
  config.rs          # typed Settings from env
  error.rs           # AppError + JSON ResponseError
  db.rs redis.rs observability.rs security.rs openapi.rs
  middleware/        # request_logging, rate_limit, auth (AuthUser + JWT)
  modules/           # health, users, auth  (see modules/README.md)
migrations/          # sqlx migrations
tests/integrations/  # full-flow tests (see tests/README.md)
```

See `CLAUDE.md` for architecture, conventions, and the doc-maintenance rule.

## License
MIT
