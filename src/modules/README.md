# `modules/`

Feature modules, each self-contained in its own folder with a `mod.rs` (no shared
`modules.rs`). Move or delete a module by moving/deleting its folder.

## Layered pattern (per module)
```
modules/<name>/
  mod.rs          # declares + re-exports the submodules
  controller.rs   # HTTP handlers + `configure(cfg)` route registration + #[utoipa::path]
                  #   (register version-relative routes, e.g. web::scope("/<name>"))
  service.rs      # business logic; depends on the repository *trait* (mockable)
  repository.rs   # trait (#[automock] + #[async_trait]) + concrete sqlx impl  [optional]
  dto.rs          # request/response shapes (serde + validator + ToSchema)
```
Flow: `controller → service → repository`. DTOs cross the HTTP boundary; entities
stay in the repository layer.

## Modules
- `health/` — liveness + readiness. Minimal shape, **no repository**.
- `users/` — CRUD; the canonical **repository pattern** reference.
- `auth/` — JWT register/login/me; reuses `users` repository; third-party seam.

## Adding a module
1. `mkdir src/modules/<name>` with `mod.rs`, `controller.rs`, `service.rs`, `dto.rs`
   (+ `repository.rs` if it owns data) and a `README.md`.
2. Declare it in `src/modules/mod.rs` (`pub mod <name>;`).
3. Wire its `controller::configure` in `src/lib.rs` (`configure_app`) — inside the
   `web::scope(openapi::API_V1)` block so it inherits the `/api/v1` prefix. Use
   version-relative paths in the controller; the prefix lives only in `API_V1`.
4. Register its DTO schemas + paths in `src/openapi.rs` (paths stay version-relative
   — the `/api/v1` prefix is advertised globally via `servers`/`ServerAddon`).
5. Add unit tests in each file (`mod <method> → positives/negatives/edge_cases`)
   and integration tests under `tests/integrations/`.
