# `users` module

CRUD over user records — the canonical **repository pattern** reference for this
template. Services depend on the `UsersRepository` *trait* (mockable), with a
concrete sqlx implementation wired at startup.

## Endpoints (`/users` scope, mounted under the `/api/v1` version prefix)
| Method | Path                  | Auth | Description |
|--------|-----------------------|------|-------------|
| POST   | `/api/v1/users`       | none | Create a user (hashes password, validates input). |
| GET    | `/api/v1/users`       | none | List users (paginated: `limit`, `offset`). |
| GET    | `/api/v1/users/{id}`  | none | Fetch one user. |
| PUT    | `/api/v1/users/{id}`  | none | Update name. |
| DELETE | `/api/v1/users/{id}`  | none | Delete a user. |

The controller registers version-relative routes (`/users...`); the `/api/v1`
prefix is applied once in `lib.rs::configure_app` (constant `openapi::API_V1`).

## Layers
- `repository.rs` — `User` entity, `NewUser`, `UsersRepository` trait
  (`#[cfg_attr(test, automock)]` + `#[async_trait]`), `PgUsersRepository`. Unique
  email violation maps to `AppError::Conflict`; `RowNotFound` maps to `NotFound`.
- `service.rs` — `UserService` over `Arc<dyn UsersRepository>`. Password hashing
  runs on a blocking thread (`crate::security`).
- `dto.rs` — `CreateUserRequest`/`UpdateUserRequest` (validated), `UserResponse`
  (never exposes `password_hash`), `Pagination`.
- `controller.rs` — `configure(cfg)` + handlers (`#[utoipa::path]`).

## Tests
- Unit (`service.rs`): create (positives/negatives/edge via mock repo + DTO
  validation), get, update, delete, list. No database.
- Integration (`tests/integrations/users.rs`): full CRUD against real Postgres.

## Note
Passwords: never store plaintext. `UserResponse` deliberately omits the hash.
