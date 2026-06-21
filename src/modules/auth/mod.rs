//! Auth module: registration, login, JWT-protected routes.
//!
//! Reuses `users::repository::UsersRepository` (same users table) for persistence.
//! `service` holds the flow; `jwt` re-exports the canonical JWT helpers from
//! `middleware::auth`; `notification` is the third-party seam; `controller`
//! exposes `configure` + handlers (`/auth/register`, `/auth/login`, `/auth/me`).

pub mod controller;
pub mod dto;
pub mod jwt;
pub mod notification;
pub mod service;
