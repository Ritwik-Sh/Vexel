use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use std::sync::Mutex;

use crate::error::{AppError, AppResult};

/// Default administrator account seeded as a salted Argon2id hash on first launch.
pub const DEFAULT_SETTINGS_USER: &str = "Ritwik";
const DEFAULT_SETTINGS_PASS: &str = "Ritwik0";

/// Tracks whether the locked settings section is currently unlocked for this session.
pub struct AuthSession {
    unlocked: Mutex<bool>,
}

impl Default for AuthSession {
    fn default() -> Self {
        Self {
            unlocked: Mutex::new(false),
        }
    }
}

impl AuthSession {
    pub fn set_unlocked(&self, val: bool) {
        if let Ok(mut guard) = self.unlocked.lock() {
            *guard = val;
        }
    }

    pub fn is_unlocked(&self) -> bool {
        self.unlocked.lock().map(|g| *g).unwrap_or(false)
    }

    pub fn require_unlocked(&self) -> AppResult<()> {
        if self.is_unlocked() {
            Ok(())
        } else {
            Err(AppError::Unauthorized(
                "Settings are locked. Please authenticate first.".to_string(),
            ))
        }
    }
}

/// Generate a salted Argon2id PHC string hash for a password.
pub fn hash_password(password: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| AppError::Other(format!("Password hashing failed: {e}")))?;
    Ok(hash.to_string())
}

/// Hash the default initial password on first database bootstrap.
pub fn hash_default_password() -> AppResult<String> {
    hash_password(DEFAULT_SETTINGS_PASS)
}

/// Constant-time Argon2id password verification against a stored PHC hash.
pub fn verify_password(password: &str, phc_hash: &str) -> bool {
    let Ok(parsed_hash) = PasswordHash::new(phc_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_verifies_password_with_random_salt() {
        let h1 = hash_password("Ritwik0").unwrap();
        let h2 = hash_password("Ritwik0").unwrap();
        assert_ne!(h1, h2, "Salted hashes must be unique");
        assert!(!h1.contains("Ritwik0"));
        assert!(verify_password("Ritwik0", &h1));
        assert!(!verify_password("wrong", &h1));
    }
}
