# `auth` module

Stateless JWT authentication: register, login, and a protected `/auth/me`.

## Endpoints (`/auth` scope)
| Method | Path             | Auth   | Description |
|--------|------------------|--------|-------------|
| POST   | `/auth/register` | none   | Create account (argon2 hash), fire welcome notification, return JWT. |
| POST   | `/auth/login`    | none   | Verify credentials, return JWT. |
| GET    | `/auth/me`       | Bearer | Current user (guarded by the `AuthUser` extractor). |

## Design notes
- **Reuses `UsersRepository`** (same users table) — no separate auth repository.
- **JWT** lives in `middleware::auth` (Claims/encode/decode); `jwt.rs` re-exports it.
  HS256, `rust_crypto` backend, `exp` enforced.
- **Password hashing/verify** via `crate::security` (argon2) on a blocking thread.
- **Third-party seam**: `NotificationClient` trait + `HttpNotificationClient`
  (`base_url` from config). Welcome notification is **best-effort** — failure is
  logged, never fails registration. Mocked with `mockall` (unit) and `wiremock`
  (integration).
- Login returns `Unauthorized` for both unknown email and wrong password (no
  user enumeration).

## Tests
- Unit (`service.rs`): register (positives/negatives/edge), login (positives/negatives).
- Integration (`tests/integrations/auth.rs`): full flow register → login → `/auth/me`,
  plus rate-limit and expired-token edges; notification asserted via wiremock.
