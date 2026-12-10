//! DPAPI (Windows, CurrentUser) and master-password crypto (Argon2id + XChaCha20-Poly1305).

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use windows::Win32::{
    Foundation::{HLOCAL, LocalFree},
    Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData},
};
use zeroize::Zeroizing;

use crate::{AppError, AppResult};

pub type Key = Zeroizing<[u8; 32]>;

pub fn random<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    getrandom::fill(&mut buf).expect("OS random source is always available on Windows");
    buf
}

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr().cast_mut(),
    }
}

/// Copies DPAPI's output and frees its LocalAlloc buffer.
fn take(out: CRYPT_INTEGER_BLOB) -> Zeroizing<Vec<u8>> {
    // SAFETY: DPAPI filled `out` with a LocalAlloc'd buffer of `cbData` bytes that we own.
    unsafe {
        let v = Zeroizing::new(std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec());
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        v
    }
}

/// Encrypts for the current Windows user.
pub fn dpapi_protect(data: &[u8], entropy: &[u8]) -> AppResult<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    let entropy = blob(entropy);
    // SAFETY: input blobs borrow live slices; `out` is freed by `take`.
    unsafe {
        CryptProtectData(
            &blob(data),
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    }
    .map_err(|e| AppError::new("dpapi", e.to_string()))?;
    Ok(take(out).to_vec())
}

/// Decrypts DPAPI data (any scope the current user can open).
pub fn dpapi_unprotect(data: &[u8], entropy: &[u8]) -> AppResult<Zeroizing<Vec<u8>>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    let entropy = blob(entropy);
    // SAFETY: as in `dpapi_protect`.
    unsafe {
        CryptUnprotectData(
            &blob(data),
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    }
    .map_err(|e| AppError::new("dpapi", e.to_string()))?;
    Ok(take(out))
}

/// Argon2id cost, stored in the file header so it can change later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfParams {
    pub m_kib: u32,
    pub t: u32,
    pub p: u32,
}

impl Default for KdfParams {
    /// RFC 9106 second recommended option (64 MiB, 3 passes, 1 lane).
    fn default() -> Self {
        Self {
            m_kib: 64 * 1024,
            t: 3,
            p: 1,
        }
    }
}

pub fn argon2(alg: Algorithm, password: &[u8], salt: &[u8], params: KdfParams) -> AppResult<Key> {
    let params =
        Params::new(params.m_kib, params.t, params.p, Some(32)).map_err(|e| AppError::new("kdf", e.to_string()))?;
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(alg, Version::V0x13, params)
        .hash_password_into(password, salt, key.as_mut())
        .map_err(|e| AppError::new("kdf", e.to_string()))?;
    Ok(key)
}

/// Encrypts with XChaCha20-Poly1305 under a fresh random nonce; `aad` is authenticated, not encrypted.
pub fn seal(key: &Key, aad: &[u8], plaintext: &[u8]) -> ([u8; 24], Vec<u8>) {
    let nonce = random::<24>();
    let ct = XChaCha20Poly1305::new(key.as_ref().into())
        .encrypt(XNonce::from_slice(&nonce), Payload { msg: plaintext, aad })
        .expect("XChaCha20-Poly1305 encryption cannot fail for in-memory buffers");
    (nonce, ct)
}

/// `None` when the key is wrong or the data was altered.
pub fn open(key: &Key, nonce: &[u8; 24], aad: &[u8], ciphertext: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    XChaCha20Poly1305::new(key.as_ref().into())
        .decrypt(XNonce::from_slice(nonce), Payload { msg: ciphertext, aad })
        .ok()
        .map(Zeroizing::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_round_trip_needs_same_entropy() {
        let sealed = dpapi_protect(b"secret", b"e1").unwrap();
        assert_eq!(dpapi_unprotect(&sealed, b"e1").unwrap().as_slice(), b"secret");
        assert!(dpapi_unprotect(&sealed, b"e2").is_err());
    }

    #[test]
    fn seal_open_round_trip_and_tamper() {
        let key = argon2(
            Algorithm::Argon2id,
            b"pw",
            &[7; 16],
            KdfParams { m_kib: 64, t: 1, p: 1 },
        )
        .unwrap();
        let (nonce, ct) = seal(&key, b"hdr", b"payload");
        assert_eq!(open(&key, &nonce, b"hdr", &ct).unwrap().as_slice(), b"payload");
        assert!(open(&key, &nonce, b"other hdr", &ct).is_none());
        let wrong = argon2(
            Algorithm::Argon2id,
            b"pw2",
            &[7; 16],
            KdfParams { m_kib: 64, t: 1, p: 1 },
        )
        .unwrap();
        assert!(open(&wrong, &nonce, b"hdr", &ct).is_none());
    }
}
