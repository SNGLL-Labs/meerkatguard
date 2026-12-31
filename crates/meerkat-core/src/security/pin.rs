use crate::{MeerkatError, Result};
use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use serde::{Deserialize, Serialize};
use std::time::Instant;

/// PIN configuration persisted in SQLite (`pin_config` row). Only the Argon2id
/// PHC string is stored — never the PIN itself.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinConfig {
    pub argon2_phc: String,
    pub failed_attempts: u32,
    pub locked_until_unix: Option<i64>,
}

pub fn hash_pin(pin: &str) -> Result<String> {
    validate_pin(pin)?;
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(pin.as_bytes(), &salt)
        .map_err(|e| MeerkatError::InvalidInput(e.to_string()))?;
    Ok(hash.to_string())
}

pub fn verify_pin(pin: &str, phc: &str) -> bool {
    match PasswordHash::new(phc) {
        Ok(parsed) => Argon2::default()
            .verify_password(pin.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

pub fn validate_pin(pin: &str) -> Result<()> {
    if pin.len() < 4 || pin.len() > 12 || !pin.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(MeerkatError::InvalidInput(
            "PIN must be 4-12 alphanumeric characters".into(),
        ));
    }
    Ok(())
}

const MAX_FAILED: u32 = 5;
const LOCKOUT_SECS: i64 = 60;

/// In-memory lock state. The derived unlock key exists only while unlocked
/// and is wiped on lock/auto-lock (see `security::vault`).
pub struct PinLock {
    unlocked_at: Option<Instant>,
    auto_lock_secs: u64,
}

impl PinLock {
    pub fn new(auto_lock_secs: u64) -> Self {
        Self {
            unlocked_at: None,
            auto_lock_secs,
        }
    }
    pub fn unlock(&mut self) {
        self.unlocked_at = Some(Instant::now());
    }
    pub fn lock(&mut self) {
        self.unlocked_at = None;
    }
    pub fn is_unlocked(&self) -> bool {
        match self.unlocked_at {
            Some(t) => self.auto_lock_secs == 0 || t.elapsed().as_secs() < self.auto_lock_secs,
            None => false,
        }
    }
    pub fn require_unlocked(&self) -> Result<()> {
        if self.is_unlocked() {
            Ok(())
        } else {
            Err(MeerkatError::Locked)
        }
    }
    /// Backoff bookkeeping for the persisted counter (pure function for tests).
    pub fn register_failure(failed: u32, now_unix: i64) -> (u32, Option<i64>) {
        let failed = failed + 1;
        if failed >= MAX_FAILED {
            (0, Some(now_unix + LOCKOUT_SECS))
        } else {
            (failed, None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pin_roundtrip_and_wrong_pin() {
        let phc = hash_pin("7391").unwrap();
        assert!(verify_pin("7391", &phc));
        assert!(!verify_pin("7392", &phc));
        assert!(!phc.contains("7391"));
    }
    #[test]
    fn lockout_after_five_failures() {
        let (n, until) = PinLock::register_failure(4, 1_000);
        assert_eq!(n, 0);
        assert_eq!(until, Some(1_060));
    }
    #[test]
    fn short_pin_rejected() {
        assert!(hash_pin("12").is_err());
    }
}
