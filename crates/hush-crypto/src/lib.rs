//! hush-crypto — the cryptography core of hush-pmanager.
//!
//! Design:
//! * Master password -> Argon2id -> KEK (key-encryption key)
//! * Random 32-byte vault key, wrapped (encrypted) by the KEK and stored in the header
//! * Every item is encrypted with the vault key using XChaCha20-Poly1305 (AEAD)
//! * Optional PIN wrap: the vault key is additionally wrapped by a PIN-derived key
//!   (fast unlock). The PIN never replaces the master password for new installs.
//! * A "canary" plaintext is encrypted in the header so a wrong password is
//!   detected immediately on unlock.

use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    XChaCha20Poly1305, XNonce,
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use zeroize::{Zeroize, Zeroizing};

pub const CANARY: &[u8] = b"hush-pmanager-canary-v1";
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 24; // XChaCha20 nonce

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("invalid parameters: {0}")]
    InvalidParams(String),
    #[error("wrong password or corrupted vault header")]
    WrongPassword,
    #[error("decryption failed (tampered or corrupted data)")]
    DecryptFailed,
    #[error("encoding error: {0}")]
    Encoding(String),
    #[error("key derivation failed")]
    KdfFailed,
}
pub type Result<T> = std::result::Result<T, CryptoError>;

/// Argon2id cost parameters. `Prod` follows OWASP interactive guidance.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct KdfParams {
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}
impl KdfParams {
    pub fn prod() -> Self {
        Self {
            m_cost_kib: 19_456,
            t_cost: 2,
            p_cost: 1,
        } // 19 MiB, OWASP interactive
    }
    pub fn strong() -> Self {
        Self {
            m_cost_kib: 65_536,
            t_cost: 3,
            p_cost: 4,
        }
    }
    /// Only for tests / benchmarks — NEVER for real vaults.
    pub fn fast_for_tests() -> Self {
        Self {
            m_cost_kib: 1024,
            t_cost: 1,
            p_cost: 1,
        }
    }
    fn to_argon2(&self) -> std::result::Result<Params, CryptoError> {
        Params::new(self.m_cost_kib, self.t_cost, self.p_cost, Some(KEY_LEN))
            .map_err(|e| CryptoError::InvalidParams(e.to_string()))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PinWrap {
    pub salt_b64: String,
    pub params: KdfParams,
    pub wrapped_key_b64: String, // nonce(24) || ciphertext
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VaultHeader {
    pub version: u32,
    pub kdf: String,
    pub salt_b64: String,
    pub params: KdfParams,
    pub wrapped_key_b64: String, // nonce(24) || ciphertext of vault key under KEK
    pub canary_b64: String,      // nonce(24) || ciphertext of CANARY under vault key
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_wrap: Option<PinWrap>,
    pub created_at: i64,
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    rand::thread_rng().fill_bytes(&mut buf);
    buf
}

pub fn derive_key(
    secret: &[u8],
    salt: &[u8],
    params: &KdfParams,
) -> Result<Zeroizing<[u8; KEY_LEN]>> {
    if secret.is_empty() {
        return Err(CryptoError::InvalidParams(
            "secret must not be empty".into(),
        ));
    }
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params.to_argon2()?);
    let mut out = [0u8; KEY_LEN];
    argon2
        .hash_password_into(secret, salt, &mut out)
        .map_err(|_| CryptoError::KdfFailed)?;
    Ok(Zeroizing::new(out))
}

fn cipher(key: &[u8; KEY_LEN]) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new_from_slice(key).expect("32-byte key")
}

/// Encrypt with a raw 32-byte key. Output: nonce(24) || ciphertext+tag.
pub fn encrypt_with_key(key: &[u8; KEY_LEN], plaintext: &[u8]) -> Result<Vec<u8>> {
    let nonce = random_bytes::<NONCE_LEN>();
    let ct = cipher(key)
        .encrypt(XNonce::from_slice(&nonce), plaintext)
        .map_err(|_| CryptoError::Encoding("encryption failed".into()))?;
    let mut out = Vec::with_capacity(NONCE_LEN + ct.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Ok(out)
}

pub fn decrypt_with_key(key: &[u8; KEY_LEN], data: &[u8]) -> Result<Vec<u8>> {
    if data.len() < NONCE_LEN + 16 {
        return Err(CryptoError::DecryptFailed);
    }
    let (nonce, ct) = data.split_at(NONCE_LEN);
    cipher(key)
        .decrypt(XNonce::from_slice(nonce), ct)
        .map_err(|_| CryptoError::DecryptFailed)
}

fn b64e(data: &[u8]) -> String {
    B64.encode(data)
}
fn b64d(s: &str) -> Result<Vec<u8>> {
    B64.decode(s.trim())
        .map_err(|e| CryptoError::Encoding(e.to_string()))
}

/// An unlocked vault key. Zeroized on drop via `Zeroizing`.
pub struct VaultCrypto {
    key: Zeroizing<[u8; KEY_LEN]>,
}
impl VaultCrypto {
    pub fn from_raw(key: [u8; KEY_LEN]) -> Self {
        Self {
            key: Zeroizing::new(key),
        }
    }
    pub fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>> {
        encrypt_with_key(&self.key, plaintext)
    }
    pub fn decrypt(&self, data: &[u8]) -> Result<Vec<u8>> {
        decrypt_with_key(&self.key, data)
    }
    pub fn wipe(&mut self) {
        self.key.zeroize();
    }
}

/// Create a fresh vault: random vault key + header for `password`.
pub fn create(password: &str, params: &KdfParams) -> Result<(VaultCrypto, VaultHeader)> {
    let salt = random_bytes::<16>();
    let kek = derive_key(password.as_bytes(), &salt, params)?;
    let vault_key = random_bytes::<KEY_LEN>();
    let wrapped = encrypt_with_key(&kek, &vault_key)?;
    let crypto = VaultCrypto::from_raw(vault_key);
    let canary = crypto.encrypt(CANARY)?;
    let header = VaultHeader {
        version: 1,
        kdf: "argon2id".into(),
        salt_b64: b64e(&salt),
        params: params.clone(),
        wrapped_key_b64: b64e(&wrapped),
        canary_b64: b64e(&canary),
        pin_wrap: None,
        created_at: chrono::Utc::now().timestamp(),
    };
    Ok((crypto, header))
}

/// Unlock with the master password. Fails on wrong password (canary check).
pub fn unlock(password: &str, header: &VaultHeader) -> Result<VaultCrypto> {
    let salt = b64d(&header.salt_b64)?;
    let kek = derive_key(password.as_bytes(), &salt, &header.params)?;
    let wrapped = b64d(&header.wrapped_key_b64)?;
    let vault_key_bytes =
        decrypt_with_key(&kek, &wrapped).map_err(|_| CryptoError::WrongPassword)?;
    if vault_key_bytes.len() != KEY_LEN {
        return Err(CryptoError::WrongPassword);
    }
    let mut key = [0u8; KEY_LEN];
    key.copy_from_slice(&vault_key_bytes);
    let crypto = VaultCrypto::from_raw(key);
    verify_canary(&crypto, header)?;
    Ok(crypto)
}

fn verify_canary(crypto: &VaultCrypto, header: &VaultHeader) -> Result<()> {
    let canary = b64d(&header.canary_b64)?;
    let pt = crypto
        .decrypt(&canary)
        .map_err(|_| CryptoError::WrongPassword)?;
    if pt != CANARY {
        return Err(CryptoError::WrongPassword);
    }
    Ok(())
}

/// Set/change the PIN wrap on a header (caller must already be unlocked).
pub fn set_pin(crypto: &VaultCrypto, header: &mut VaultHeader, pin: &str) -> Result<()> {
    if pin.len() < 4 {
        return Err(CryptoError::InvalidParams(
            "PIN must be at least 4 characters".into(),
        ));
    }
    let params = header.params.clone();
    let salt = random_bytes::<16>();
    let pin_key = derive_key(pin.as_bytes(), &salt, &params)?;
    let wrapped = encrypt_with_key(&pin_key, &crypto.key[..])?;
    header.pin_wrap = Some(PinWrap {
        salt_b64: b64e(&salt),
        params,
        wrapped_key_b64: b64e(&wrapped),
    });
    Ok(())
}

pub fn clear_pin(header: &mut VaultHeader) {
    header.pin_wrap = None;
}

/// Unlock with the PIN (fast unlock). Only works if a PIN wrap exists.
pub fn unlock_with_pin(pin: &str, header: &VaultHeader) -> Result<VaultCrypto> {
    let wrap = header
        .pin_wrap
        .as_ref()
        .ok_or(CryptoError::InvalidParams("no PIN set".into()))?;
    let salt = b64d(&wrap.salt_b64)?;
    let pin_key = derive_key(pin.as_bytes(), &salt, &wrap.params)?;
    let wrapped = b64d(&wrap.wrapped_key_b64)?;
    let vault_key_bytes =
        decrypt_with_key(&pin_key, &wrapped).map_err(|_| CryptoError::WrongPassword)?;
    if vault_key_bytes.len() != KEY_LEN {
        return Err(CryptoError::WrongPassword);
    }
    let mut key = [0u8; KEY_LEN];
    key.copy_from_slice(&vault_key_bytes);
    let crypto = VaultCrypto::from_raw(key);
    verify_canary(&crypto, header)?;
    Ok(crypto)
}

/// Re-wrap the vault key under a new master password (password change).
pub fn change_password(
    crypto: &VaultCrypto,
    header: &mut VaultHeader,
    new_password: &str,
    params: &KdfParams,
) -> Result<()> {
    let salt = random_bytes::<16>();
    let kek = derive_key(new_password.as_bytes(), &salt, params)?;
    header.salt_b64 = b64e(&salt);
    header.params = params.clone();
    header.wrapped_key_b64 = b64e(&encrypt_with_key(&kek, &crypto.key[..])?);
    header.version = 1;
    Ok(())
}

/// Encrypt/decrypt an arbitrary blob with a passphrase (shares & encrypted backups).
/// Output bytes: salt(16) || nonce(24) || ct  — caller base64-encodes as needed.
pub fn encrypt_with_passphrase(
    passphrase: &str,
    plaintext: &[u8],
    params: &KdfParams,
) -> Result<Vec<u8>> {
    let salt = random_bytes::<16>();
    let key = derive_key(passphrase.as_bytes(), &salt, params)?;
    let mut out = salt.to_vec();
    out.extend_from_slice(&encrypt_with_key(&key, plaintext)?);
    Ok(out)
}
pub fn decrypt_with_passphrase(
    passphrase: &str,
    data: &[u8],
    params: &KdfParams,
) -> Result<Vec<u8>> {
    if data.len() < 16 + NONCE_LEN + 16 {
        return Err(CryptoError::DecryptFailed);
    }
    let (salt, rest) = data.split_at(16);
    let key = derive_key(passphrase.as_bytes(), salt, params)?;
    decrypt_with_key(&key, rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_wrong_password() {
        let params = KdfParams::fast_for_tests();
        let (crypto, header) = create("correct horse battery staple", &params).unwrap();
        let ct = crypto.encrypt(b"hunter2").unwrap();
        let crypto2 = unlock("correct horse battery staple", &header).unwrap();
        assert_eq!(crypto2.decrypt(&ct).unwrap(), b"hunter2");
        assert!(matches!(
            unlock("wrong", &header),
            Err(CryptoError::WrongPassword)
        ));
    }

    #[test]
    fn tamper_detected() {
        let (crypto, _h) = create("pw12345", &KdfParams::fast_for_tests()).unwrap();
        let mut ct = crypto.encrypt(b"secret").unwrap();
        let n = ct.len() - 1;
        ct[n] ^= 0xff;
        assert!(crypto.decrypt(&ct).is_err());
    }

    #[test]
    fn pin_wrap_roundtrip() {
        let (crypto, mut header) = create("master-pw", &KdfParams::fast_for_tests()).unwrap();
        set_pin(&crypto, &mut header, "2580").unwrap();
        let c2 = unlock_with_pin("2580", &header).unwrap();
        assert_eq!(c2.decrypt(&crypto.encrypt(b"x").unwrap()).unwrap(), b"x");
        assert!(unlock_with_pin("0000", &header).is_err());
    }

    #[test]
    fn passphrase_blob_roundtrip() {
        let p = KdfParams::fast_for_tests();
        let blob = encrypt_with_passphrase("share-code", b"hello", &p).unwrap();
        assert_eq!(
            decrypt_with_passphrase("share-code", &blob, &p).unwrap(),
            b"hello"
        );
        assert!(decrypt_with_passphrase("bad", &blob, &p).is_err());
    }
}
