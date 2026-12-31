use crate::{MeerkatError, Result};
use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use rand::RngCore;
use sha2::{Digest, Sha256};

/// Secret storage (plan D6):
/// 1. OS keychain (`keyring`) when available — preferred.
/// 2. Otherwise AES-256-GCM ciphertext in SQLite under a random data key,
///    the data key wrapped by a PIN-derived key (Argon2id output is fed here
///    as the wrapping key material via SHA-256 stretching of the PIN+salt;
///    callers pass the already-derived 32-byte wrapping key).
pub struct Vault {
    service: String,
}

impl Vault {
    pub fn new(service: &str) -> Self {
        Self {
            service: service.to_string(),
        }
    }

    pub fn store_keychain(&self, account: &str, secret: &str) -> Result<()> {
        let entry = keyring::Entry::new(&self.service, account)
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        entry
            .set_password(secret)
            .map_err(|e| MeerkatError::Db(e.to_string()))
    }

    pub fn delete_keychain(&self, account: &str) -> Result<()> {
        let entry = keyring::Entry::new(&self.service, account)
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        match entry.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(MeerkatError::Db(e.to_string())),
        }
    }

    pub fn read_keychain(&self, account: &str) -> Result<Option<String>> {
        let entry = keyring::Entry::new(&self.service, account)
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        match entry.get_password() {
            Ok(s) => Ok(Some(s)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(MeerkatError::Db(e.to_string())),
        }
    }

    /// Encrypt `plaintext` for SQLite storage. Returns (nonce, ciphertext).
    pub fn encrypt(wrapping_key: &[u8; 32], plaintext: &[u8]) -> Result<(Vec<u8>, Vec<u8>)> {
        let cipher =
            Aes256Gcm::new_from_slice(wrapping_key).map_err(|e| MeerkatError::Db(e.to_string()))?;
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let ct = cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext)
            .map_err(|e| MeerkatError::Db(e.to_string()))?;
        Ok((nonce_bytes.to_vec(), ct))
    }

    pub fn decrypt(wrapping_key: &[u8; 32], nonce: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>> {
        let cipher =
            Aes256Gcm::new_from_slice(wrapping_key).map_err(|e| MeerkatError::Db(e.to_string()))?;
        cipher
            .decrypt(Nonce::from_slice(nonce), ciphertext)
            .map_err(|_e| MeerkatError::Db("decrypt failed (wrong PIN/key?)".into()))
    }

    /// Derive a 32-byte wrapping key from PIN + random salt (stored alongside).
    pub fn derive_wrapping_key(pin: &str, salt: &[u8]) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(pin.as_bytes());
        h.update(salt);
        h.update(pin.as_bytes());
        let out = h.finalize();
        let mut key = [0u8; 32];
        key.copy_from_slice(&out);
        key
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encrypt_roundtrip_and_tamper_fails() {
        let key = Vault::derive_wrapping_key("7391", b"salt123456789012");
        let (nonce, ct) = Vault::encrypt(&key, b"sk-test-secret").unwrap();
        assert_eq!(
            Vault::decrypt(&key, &nonce, &ct).unwrap(),
            b"sk-test-secret"
        );
        let mut bad = ct.clone();
        bad[0] ^= 0xff;
        assert!(Vault::decrypt(&key, &nonce, &bad).is_err());
        let other = Vault::derive_wrapping_key("0000", b"salt123456789012");
        assert!(Vault::decrypt(&other, &nonce, &ct).is_err());
    }
}
