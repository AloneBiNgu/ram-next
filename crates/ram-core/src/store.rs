//! Encrypted account store `data/accounts.dat`.
//!
//! Layout: `MAGIC(8) | version(1) | mode(1) | body`.
//! - DPAPI body: CurrentUser DPAPI blob of the JSON payload.
//! - Password body: `salt(16) | m_kib u32le | t u32le | p u32le | nonce(24) | XChaCha20-Poly1305(JSON)`,
//!   with every byte before the nonce authenticated as AAD.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use argon2::Algorithm;
use serde::{Deserialize, Serialize};

use crate::{
    AppError, AppResult,
    account::Account,
    crypto::{self, KdfParams, Key},
};

const MAGIC: &[u8; 8] = b"RAMNEXT\0";
const VERSION: u8 = 1;
const DPAPI_ENTROPY: &[u8] = b"RAM Next account store";
const BACKUP_AGE: Duration = Duration::from_secs(8 * 3600);
const PASSWORD_HEAD: usize = 10 + 16 + 12;
/// Shortest master password accepted; the UI reads it from `store_status`.
pub const MASTER_PASSWORD_MIN: usize = 8;
/// Header KDF costs above these are treated as a corrupt file (no multi-GiB or hour-long unlocks).
const MAX_M_KIB: u32 = 1024 * 1024;
const MAX_T: u32 = 16;
const MAX_P: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Dpapi,
    Password,
}

/// A derived master key with its salt and cost; derive it before locking anything (Argon2 is slow).
#[derive(Clone)]
pub struct MasterKey {
    salt: [u8; 16],
    params: KdfParams,
    key: Key,
}

impl MasterKey {
    /// New key with a fresh salt. Errors: `password_too_short`.
    pub fn derive(password: &str) -> AppResult<Self> {
        if password.chars().count() < MASTER_PASSWORD_MIN {
            return Err(AppError::new(
                "password_too_short",
                format!("a master password needs at least {MASTER_PASSWORD_MIN} characters"),
            ));
        }
        let salt = crypto::random::<16>();
        let params = KdfParams::default();
        let key = crypto::argon2(Algorithm::Argon2id, password.as_bytes(), &salt, params)?;
        Ok(Self { salt, params, key })
    }

    /// True when `password` derives this same key.
    pub fn matches(&self, password: &str) -> bool {
        crypto::argon2(Algorithm::Argon2id, password.as_bytes(), &self.salt, self.params).is_ok_and(|k| *k == *self.key)
    }
}

enum Protection {
    Dpapi,
    Password(MasterKey),
}

#[derive(Deserialize)]
struct Payload {
    accounts: Vec<Account>,
}

#[derive(Serialize)]
struct PayloadRef<'a> {
    accounts: &'a [Account],
}

pub struct Store {
    path: PathBuf,
    /// Kept sorted by `order`, which always equals the index.
    accounts: Vec<Account>,
    protection: Protection,
}

fn corrupt(why: &str) -> AppError {
    AppError::new("store_corrupt", why)
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().expect("4-byte slice"))
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store")
            .field("path", &self.path)
            .field("mode", &self.mode())
            .field("accounts", &self.accounts.len())
            .finish()
    }
}

impl Store {
    /// Opens `path`; a missing file is an empty DPAPI store. Never writes.
    /// Errors: `store_locked` (password mode, no password), `store_wrong_password`, `store_corrupt`.
    pub fn open(path: impl Into<PathBuf>, password: Option<&str>) -> AppResult<Self> {
        let path = path.into();
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    path,
                    accounts: Vec::new(),
                    protection: Protection::Dpapi,
                });
            }
            Err(e) => return Err(e.into()),
        };
        if bytes.len() < 10 || &bytes[..8] != MAGIC {
            return Err(corrupt("not a RAM Next store"));
        }
        if bytes[8] != VERSION {
            return Err(corrupt("unknown store version"));
        }
        let (json, protection) = match bytes[9] {
            0 => {
                let json = crypto::dpapi_unprotect(&bytes[10..], DPAPI_ENTROPY)
                    .map_err(|e| corrupt(&format!("cannot decrypt: {}", e.message)))?;
                (json, Protection::Dpapi)
            }
            1 => {
                if bytes.len() < PASSWORD_HEAD + 24 {
                    return Err(corrupt("truncated store"));
                }
                let password = password.ok_or_else(|| AppError::new("store_locked", "store is locked"))?;
                let salt: [u8; 16] = bytes[10..26].try_into().expect("16-byte slice");
                let params = KdfParams {
                    m_kib: u32_at(&bytes, 26),
                    t: u32_at(&bytes, 30),
                    p: u32_at(&bytes, 34),
                };
                if params.m_kib > MAX_M_KIB || !(1..=MAX_T).contains(&params.t) || !(1..=MAX_P).contains(&params.p) {
                    return Err(corrupt("key derivation cost out of range"));
                }
                let key = crypto::argon2(Algorithm::Argon2id, password.as_bytes(), &salt, params)
                    .map_err(|_| corrupt("key derivation cost out of range"))?;
                let nonce: [u8; 24] = bytes[PASSWORD_HEAD..PASSWORD_HEAD + 24]
                    .try_into()
                    .expect("24-byte slice");
                let json = crypto::open(&key, &nonce, &bytes[..PASSWORD_HEAD], &bytes[PASSWORD_HEAD + 24..])
                    .ok_or_else(|| AppError::new("store_wrong_password", "wrong password"))?;
                (json, Protection::Password(MasterKey { salt, params, key }))
            }
            _ => return Err(corrupt("unknown protection mode")),
        };
        // Line/column only: serde's message can quote values, and values here are cookies.
        let mut payload: Payload = serde_json::from_slice(&json)
            .map_err(|e| corrupt(&format!("bad payload at line {} column {}", e.line(), e.column())))?;
        payload.accounts.sort_by_key(|a| a.order);
        let mut store = Self {
            path,
            accounts: payload.accounts,
            protection,
        };
        store.renumber();
        Ok(store)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn mode(&self) -> Mode {
        match self.protection {
            Protection::Dpapi => Mode::Dpapi,
            Protection::Password(_) => Mode::Password,
        }
    }

    /// The master key in password mode (clone it to check a password outside a lock).
    pub fn master(&self) -> Option<&MasterKey> {
        match &self.protection {
            Protection::Dpapi => None,
            Protection::Password(k) => Some(k),
        }
    }

    pub fn list(&self) -> &[Account] {
        &self.accounts
    }

    pub fn get(&self, id: u64) -> Option<&Account> {
        self.accounts.iter().find(|a| a.user_id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Account> {
        self.accounts.iter_mut().find(|a| a.user_id == id)
    }

    /// Replaces the account with the same id in place, or appends a new one.
    pub fn upsert(&mut self, mut account: Account) {
        match self.accounts.iter().position(|a| a.user_id == account.user_id) {
            Some(i) => {
                account.order = i as u32;
                self.accounts[i] = account;
            }
            None => {
                account.order = self.accounts.len() as u32;
                self.accounts.push(account);
            }
        }
    }

    pub fn remove(&mut self, id: u64) -> Option<Account> {
        let i = self.accounts.iter().position(|a| a.user_id == id)?;
        let removed = self.accounts.remove(i);
        self.renumber();
        Some(removed)
    }

    /// Puts `ids` first, in that order; the rest follow in their current order. Unknown ids are ignored.
    pub fn reorder(&mut self, ids: &[u64]) {
        let rank = |id: u64| ids.iter().position(|&x| x == id).unwrap_or(ids.len());
        self.accounts.sort_by_key(|a| rank(a.user_id)); // stable: the rest keep their order
        self.renumber();
    }

    pub fn set_group(&mut self, ids: &[u64], group: &str) {
        for a in self.accounts.iter_mut().filter(|a| ids.contains(&a.user_id)) {
            a.group = group.to_owned();
        }
    }

    fn renumber(&mut self) {
        for (i, a) in self.accounts.iter_mut().enumerate() {
            a.order = i as u32;
        }
    }

    /// Switches protection (`None` = DPAPI); takes effect on the next `save`.
    pub fn set_mode(&mut self, master: Option<MasterKey>) {
        self.protection = master.map_or(Protection::Dpapi, Protection::Password);
    }

    fn encode(&self) -> AppResult<Vec<u8>> {
        let json = zeroize::Zeroizing::new(
            serde_json::to_vec(&PayloadRef {
                accounts: &self.accounts,
            })
            .map_err(|e| AppError::new("store_encode", e.to_string()))?,
        );
        let mut out = MAGIC.to_vec();
        out.push(VERSION);
        match &self.protection {
            Protection::Dpapi => {
                out.push(0);
                out.extend(crypto::dpapi_protect(&json, DPAPI_ENTROPY)?);
            }
            Protection::Password(MasterKey { salt, params, key }) => {
                out.push(1);
                out.extend(salt);
                for v in [params.m_kib, params.t, params.p] {
                    out.extend(v.to_le_bytes());
                }
                let (nonce, ct) = crypto::seal(key, &out, &json);
                out.extend(nonce);
                out.extend(ct);
            }
        }
        Ok(out)
    }

    /// Atomic write (temp file + rename). The previous file is copied to `<file>.bak` when no
    /// backup exists or the backup is older than 8 hours.
    pub fn save(&self) -> AppResult<()> {
        let bytes = self.encode()?;
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let bak = with_suffix(&self.path, ".bak");
        if self.path.exists() {
            let stale = fs::metadata(&bak).and_then(|m| m.modified()).map_or(true, |t| {
                SystemTime::now().duration_since(t).unwrap_or_default() > BACKUP_AGE
            });
            if stale {
                // Read + write (not fs::copy, which keeps the old mtime) so the backup's age starts now.
                fs::write(&bak, fs::read(&self.path)?)?;
            }
        }
        let tmp = with_suffix(&self.path, ".tmp");
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}
