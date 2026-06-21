//! JWT helpers for the auth module.
//!
//! The canonical implementation (claims, encode, decode) lives in the
//! cross-cutting `middleware::auth` module, since the `AuthUser` extractor — the
//! primary consumer — is middleware. This re-export gives the auth module a
//! local `jwt` path as the plan intends.

pub use crate::middleware::auth::{decode_token, encode_token, Claims};
