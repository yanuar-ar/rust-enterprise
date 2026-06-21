//! Health module: liveness and readiness probes.
//!
//! The simplest module shape — no repository. `controller` exposes `configure`
//! plus the `/health` and `/health/ready` handlers; `service` runs the
//! dependency checks; `dto` holds the response shapes.

pub mod controller;
pub mod dto;
pub mod service;
