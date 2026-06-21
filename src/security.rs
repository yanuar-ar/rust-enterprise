//! Password hashing with Argon2id.
//!
//! Shared by the `users` and `auth` modules. These functions are CPU-heavy, so
//! callers run them on a blocking thread (`tokio::task::spawn_blocking`) to avoid
//! stalling async workers — see the service layers.

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};

use crate::error::AppError;

/// Hash a plaintext password with the given argon2id cost params, returning a
/// PHC-format string (the params are embedded, so `verify_password` needs none).
pub fn hash_password(password: &str, params: Params) -> Result<String, AppError> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    argon2
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|e| AppError::Internal(format!("password hashing failed: {e}")))
}

/// Verify a plaintext password against a stored PHC hash.
///
/// Returns `Ok(false)` on mismatch; `Err` only when the stored hash is malformed.
pub fn verify_password(password: &str, stored_hash: &str) -> Result<bool, AppError> {
    let parsed = PasswordHash::new(stored_hash)
        .map_err(|e| AppError::Internal(format!("stored password hash is invalid: {e}")))?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Argon2Settings;

    fn params() -> Params {
        Argon2Settings::fast_for_tests().params().unwrap()
    }

    mod hash_and_verify {
        use super::*;

        mod positives {
            use super::*;

            #[test]
            fn verifies_correct_password() {
                let hash = hash_password("correct horse battery staple", params()).unwrap();
                assert!(verify_password("correct horse battery staple", &hash).unwrap());
            }

            #[test]
            fn hash_is_phc_formatted_and_salted() {
                let h1 = hash_password("same-password", params()).unwrap();
                let h2 = hash_password("same-password", params()).unwrap();
                assert!(h1.starts_with("$argon2"));
                // Distinct salts → distinct hashes for the same input.
                assert_ne!(h1, h2);
            }
        }

        mod negatives {
            use super::*;

            #[test]
            fn rejects_wrong_password() {
                let hash = hash_password("right", params()).unwrap();
                assert!(!verify_password("wrong", &hash).unwrap());
            }

            #[test]
            fn errors_on_malformed_stored_hash() {
                let res = verify_password("x", "not-a-phc-string");
                assert!(matches!(res, Err(AppError::Internal(_))));
            }
        }
    }
}
