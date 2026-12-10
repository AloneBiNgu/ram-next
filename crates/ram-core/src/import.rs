//! One-way import of upstream RAM (ic3w0lf22/Roblox-Account-Manager 3.x) `AccountData.json`.

use std::collections::BTreeMap;

use argon2::Algorithm;
use chrono::{DateTime, Local, NaiveDateTime, TimeZone, Utc};
use crypto_secretbox::{KeyInit, Nonce, XSalsa20Poly1305, aead::Aead};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha512};
use zeroize::Zeroizing;

use crate::{
    AppError, AppResult,
    account::{ALIAS_MAX, Account, DEFAULT_GROUP, DESCRIPTION_MAX, Secret},
    crypto::{self, KdfParams},
    store::Store,
};

/// `Cryptography.RAMHeader` (Classes/Cryptography.cs:10).
pub const RAM_HEADER: &[u8; 64] = b"Roblox Account Manager created by ic3w0lf22 @ github.com .......";
/// `AccountManager.Entropy` (AccountManager.cs:93).
pub const DPAPI_ENTROPY: &[u8] = b"ROBLOX ACCOUNT MANAGER | :) | BROUGHT TO YOU BUY ic3w0lf";

/// Upstream password KDF. Upstream references `libsodium-net` 0.10.0 (packages.config:12), whose
/// libsodium-net/PasswordHash.cs (tag v0.10.0, commit b5edd33) passes `ARGON_ALGORITHM_DEFAULT = 1`
/// (line 14, = crypto_pwhash_ALG_ARGON2I13, i.e. Argon2i v1.3, not Argon2id) and maps
/// `StrengthArgon.Moderate` to `ARGON_OPSLIMIT_MODERATE = 6` (line 19) and
/// `ARGON_MEMLIMIT_MODERATE = 134217728` bytes (line 23) in `ArgonHashBinary` (lines 178-181, 134).
/// The input is `CryptoHash.Hash(password)` = crypto_hash = SHA-512 of the UTF-8 password (CryptoHash.cs:15-26).
const UPSTREAM_KDF: KdfParams = KdfParams {
    m_kib: 134_217_728 / 1024,
    t: 6,
    p: 1,
};

pub fn is_password_protected(bytes: &[u8]) -> bool {
    bytes.starts_with(RAM_HEADER)
}

/// Decodes an upstream file: RAMHeader password mode, else DPAPI with the upstream entropy, else plain JSON.
/// Errors: `import_needs_password`, `import_wrong_password`, `import_unreadable`.
pub fn decode(bytes: &[u8], password: Option<&str>) -> AppResult<Vec<Account>> {
    let json = if is_password_protected(bytes) {
        let password = password.ok_or_else(|| AppError::new("import_needs_password", "file is password protected"))?;
        decrypt_password(&bytes[RAM_HEADER.len()..], password)?
    } else {
        match crypto::dpapi_unprotect(bytes, DPAPI_ENTROPY) {
            Ok(json) => json,
            Err(_) => Zeroizing::new(bytes.to_vec()),
        }
    };
    let json = json.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&json);
    // Line/column only: serde's message can quote values, and values here are cookies.
    let upstream: Vec<Upstream> = serde_json::from_slice(json).map_err(|e| {
        AppError::new(
            "import_unreadable",
            format!("not an account list (line {} column {})", e.line(), e.column()),
        )
    })?;
    Ok(upstream.into_iter().filter_map(Upstream::into_account).collect())
}

/// `salt(16) | nonce(24) | crypto_secretbox_easy(json)` after the header.
fn decrypt_password(body: &[u8], password: &str) -> AppResult<Zeroizing<Vec<u8>>> {
    if body.len() < 16 + 24 + 16 {
        return Err(AppError::new("import_unreadable", "truncated password file"));
    }
    let (salt, rest) = body.split_at(16);
    let (nonce, ct) = rest.split_at(24);
    let pw_hash: Zeroizing<[u8; 64]> = Zeroizing::new(Sha512::digest(password.as_bytes()).into());
    let key = crypto::argon2(Algorithm::Argon2i, pw_hash.as_ref(), salt, UPSTREAM_KDF)?;
    XSalsa20Poly1305::new(key.as_ref().into())
        .decrypt(Nonce::from_slice(nonce), ct)
        .map(Zeroizing::new)
        .map_err(|_| AppError::new("import_wrong_password", "wrong password"))
}

/// Newtonsoft `DateTime`: `DateTime.MinValue` means never; no offset means local time.
fn parse_date(s: Option<String>) -> Option<DateTime<Utc>> {
    let s = s?;
    if s.starts_with("0001-01-01") {
        return None;
    }
    if let Ok(d) = DateTime::parse_from_rfc3339(&s) {
        return Some(d.to_utc());
    }
    let naive = NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S%.f").ok()?;
    Local.from_local_datetime(&naive).earliest().map(|d| d.to_utc())
}

fn non_empty(s: Option<String>) -> Option<String> {
    s.filter(|s| !s.is_empty())
}

fn clamp(s: Option<String>, max: usize) -> String {
    s.map(|s| s.chars().take(max).collect()).unwrap_or_default()
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Upstream {
    #[serde(default)]
    valid: bool,
    security_token: Option<String>,
    username: Option<String>,
    last_use: Option<String>,
    group: Option<String>,
    #[serde(rename = "UserID", default)]
    user_id: i64,
    #[serde(default)]
    fields: Option<BTreeMap<String, Option<String>>>,
    last_attempted_refresh: Option<String>,
    #[serde(rename = "BrowserTrackerID")]
    browser_tracker_id: Option<String>,
    alias: Option<String>,
    description: Option<String>,
    password: Option<String>,
}

impl Upstream {
    /// `None` for entries no account can come from (no id or no cookie).
    fn into_account(self) -> Option<Account> {
        let user_id = u64::try_from(self.user_id).ok().filter(|&id| id > 0)?;
        let cookie = non_empty(self.security_token)?;
        let mut a = Account::new(user_id, self.username.unwrap_or_default(), Secret::new(cookie));
        a.valid = self.valid;
        a.alias = clamp(self.alias, ALIAS_MAX);
        a.description = clamp(self.description, DESCRIPTION_MAX);
        a.group = non_empty(self.group).unwrap_or_else(|| DEFAULT_GROUP.into());
        a.password = non_empty(self.password).map(Secret::new);
        a.fields = self
            .fields
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(k, v)| Some((k, v?)))
            .collect();
        a.last_use = parse_date(self.last_use);
        a.last_attempted_refresh = parse_date(self.last_attempted_refresh);
        a.browser_tracker_id = non_empty(self.browser_tracker_id);
        Some(a)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    pub added: u32,
    pub updated: u32,
    pub skipped: u32,
}

/// Same UserId: the side with the newer `last_use` wins (ties keep the local one). New ids are appended.
pub fn merge(store: &mut Store, incoming: Vec<Account>) -> ImportReport {
    let mut report = ImportReport::default();
    for account in incoming {
        match store.get(account.user_id) {
            None => report.added += 1,
            Some(local) if account.last_use > local.last_use => report.updated += 1,
            Some(_) => {
                report.skipped += 1;
                continue;
            }
        }
        store.upsert(account);
    }
    report
}
