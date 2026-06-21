//! Feature modules.
//!
//! Each domain module lives under `modules/<name>/` with its own `mod.rs` that
//! declares and re-exports `controller`, `service`, `dto`, and (when needed)
//! `repository`. Routes are registered via each controller's `configure(cfg)`.
//!
//! Modules: `health`, `users`, `auth`.

pub mod auth;
pub mod health;
pub mod users;
