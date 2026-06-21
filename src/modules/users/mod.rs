//! Users module: CRUD with the repository pattern.
//!
//! `repository` defines `UsersRepository` (trait, mockable) + `PgUsersRepository`
//! (sqlx). `service` holds business logic over the trait. `controller` exposes
//! `configure` + handlers. `dto` holds request/response shapes.

pub mod controller;
pub mod dto;
pub mod repository;
pub mod service;
