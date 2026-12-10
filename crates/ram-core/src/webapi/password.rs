//! The Web API password: DPAPI-encrypted (current Windows user) in its own file, so it never sits in plain
//! `settings.toml` and is readable while the account store is still locked.

use std::{fs, io::ErrorKind, path::Path};

use super::PASSWORD_MIN;
use crate::{AppError, AppResult, account::Secret, crypto, fsutil};

const ENTROPY: &[u8] = b"RAMNext.WebApi.Password";

/// The saved password; `None` when none is set.
pub fn load(path: &Path) -> AppResult<Option<Secret>> {
    let blob = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let plain = crypto::dpapi_unprotect(&blob, ENTROPY)?;
    let text = std::str::from_utf8(&plain).map_err(|_| AppError::new("webapi_password_corrupt", "unreadable"))?;
    Ok(Some(Secret::new(text)))
}

/// Saves `password` (at least [`PASSWORD_MIN`] characters, upstream's rule); `None` removes it.
pub fn save(path: &Path, password: Option<&str>) -> AppResult<()> {
    let Some(p) = password else {
        return match fs::remove_file(path) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        };
    };
    if p.chars().count() < PASSWORD_MIN {
        return Err(AppError::new(
            "password_too_short",
            format!("the Web API password needs at least {PASSWORD_MIN} characters"),
        ));
    }
    fsutil::write_atomic(path, &crypto::dpapi_protect(p.as_bytes(), ENTROPY)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_encrypted_and_cleared() {
        let dir = std::env::temp_dir().join(format!("ram-core-webapi-pw-{}", std::process::id()));
        let path = dir.join("webapi.key");
        assert!(load(&path).unwrap().is_none());
        assert_eq!(save(&path, Some("12345")).unwrap_err().code, "password_too_short");
        save(&path, Some("hunter22")).unwrap();
        assert!(
            !fs::read(&path).unwrap().windows(8).any(|w| w == b"hunter22"),
            "never stored in plain text"
        );
        assert_eq!(load(&path).unwrap().unwrap().expose(), "hunter22");
        save(&path, None).unwrap();
        assert!(load(&path).unwrap().is_none());
        save(&path, None).unwrap();
        let _ = fs::remove_dir_all(dir);
    }
}
