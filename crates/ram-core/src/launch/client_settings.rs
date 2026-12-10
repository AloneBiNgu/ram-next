//! `ClientAppSettings.json` (FastFlags) for the Roblox player: FPS unlock and custom settings file.
//!
//! Where the player reads it (checked 2026-12-11):
//! - Roblox's own installer: `%LOCALAPPDATA%\Roblox\Versions\version-*\ClientSettings\` (the folder holding
//!   `RobloxPlayerBeta.exe`; upstream located the same folder through `HKCR\roblox\DefaultIcon`).
//! - Bloxstrap / Fishstrap copy `%LOCALAPPDATA%\<name>\Modifications\ClientSettings\ClientAppSettings.json` into
//!   their version folder on every launch, so that is the file to edit there
//!   (https://github.com/bloxstraplabs/bloxstrap/blob/main/Bloxstrap/FastFlagManager.cs, `FileLocation`).
//!
//! `DFIntTaskSchedulerTargetFps` is still on Roblox's FastFlag allowlist (Bloxstrap's FPS preset writes it).

use std::path::{Path, PathBuf};

use crate::{AppError, AppResult};

pub const FILE: &str = "ClientAppSettings.json";
pub const FPS_FLAG: &str = "DFIntTaskSchedulerTargetFps";

/// Every `ClientSettings` folder under `local_app_data` that a player launch reads.
/// shortcut: per-machine installs (`Program Files (x86)\Roblox`) need admin to write and are skipped.
pub fn targets(local_app_data: &Path) -> Vec<PathBuf> {
    let versions = std::fs::read_dir(local_app_data.join("Roblox").join("Versions"))
        .into_iter()
        .flatten()
        .flatten();
    let players = versions
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("version-"))
        })
        .filter(|p| p.join("RobloxPlayerBeta.exe").is_file())
        .map(|p| p.join("ClientSettings"));
    let straps = ["Bloxstrap", "Fishstrap"]
        .into_iter()
        .map(|n| local_app_data.join(n))
        .filter(|p| p.is_dir())
        .map(|p| p.join("Modifications").join("ClientSettings"));
    players.chain(straps).collect()
}

pub type Flags = serde_json::Map<String, serde_json::Value>;

fn object(path: &Path, bytes: &[u8], code: &str) -> AppResult<Flags> {
    match serde_json::from_slice(bytes) {
        Ok(serde_json::Value::Object(m)) => Ok(m),
        _ => Err(AppError::new(code, path.display().to_string())),
    }
}

/// The user's own flags file (upstream `CustomClientSettings`); must be a JSON object.
pub fn read_custom(path: &Path) -> AppResult<Flags> {
    object(path, &std::fs::read(path)?, "client_settings_custom_invalid")
}

/// Reads `dir/ClientAppSettings.json` (missing = empty), lets `f` change it, writes it back. A file that is not a
/// JSON object is the user's: it is left alone (`client_settings_corrupt`).
fn edit(dir: &Path, f: impl FnOnce(&mut Flags)) -> AppResult<()> {
    let path = dir.join(FILE);
    let mut flags = match std::fs::read(&path) {
        Ok(b) => object(&path, &b, "client_settings_corrupt")?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Flags::new(),
        Err(e) => return Err(e.into()),
    };
    f(&mut flags);
    crate::fsutil::write_atomic(&path, &serde_json::to_vec_pretty(&flags).expect("json map serialises"))
}

/// Merges `custom` into `dir/ClientAppSettings.json` (its keys win, every other key stays), then sets the FPS flag
/// when `fps` is given.
pub fn apply(dir: &Path, custom: Option<&Flags>, fps: Option<u32>) -> AppResult<()> {
    edit(dir, |flags| {
        flags.extend(custom.into_iter().flatten().map(|(k, v)| (k.clone(), v.clone())));
        if let Some(fps) = fps {
            flags.insert(FPS_FLAG.into(), fps.into());
        }
    })
}

/// Sets only the FPS flag (`None` removes it), every other key stays. Used between the launches of one batch where
/// an account has its own FPS cap.
pub fn set_fps(dir: &Path, fps: Option<u32>) -> AppResult<()> {
    edit(dir, |flags| match fps {
        Some(f) => _ = flags.insert(FPS_FLAG.into(), f.into()),
        None => _ = flags.remove(FPS_FLAG),
    })
}

/// The FPS flag's value in a flags file, if it is a number.
pub fn fps_of(flags: &Flags) -> Option<u32> {
    flags.get(FPS_FLAG)?.as_u64()?.try_into().ok()
}

/// The FPS flag to write right before one account of a batch launches. `None` = write nothing (no account of the
/// batch has its own cap, so the batch patch stands); `Some(v)` = write `v`, the account's own cap or else the batch
/// value `base` (`None` removes the flag), so one account's cap never leaks into the next launch.
pub fn account_fps(base: Option<u32>, batch_has_caps: bool, own: Option<u32>) -> Option<Option<u32>> {
    batch_has_caps.then_some(own.or(base))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ram-core-cs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn account_fps_only_when_the_batch_has_caps() {
        assert_eq!(account_fps(Some(120), false, None), None);
        assert_eq!(account_fps(Some(120), true, Some(30)), Some(Some(30)));
        assert_eq!(
            account_fps(Some(120), true, None),
            Some(Some(120)),
            "back to the batch value"
        );
        assert_eq!(
            account_fps(None, true, None),
            Some(None),
            "no batch value: the flag is removed"
        );
    }

    #[test]
    fn finds_player_versions_and_bootstrappers() {
        let lad = temp("targets");
        let v = lad.join("Roblox/Versions");
        fs::create_dir_all(v.join("version-aaa")).unwrap();
        fs::write(v.join("version-aaa/RobloxPlayerBeta.exe"), b"").unwrap();
        fs::create_dir_all(v.join("version-studio")).unwrap(); // no player exe: Studio or a half install
        fs::create_dir_all(v.join("other")).unwrap();
        fs::create_dir_all(lad.join("Fishstrap")).unwrap();
        let mut got = targets(&lad);
        got.sort();
        assert_eq!(
            got,
            vec![
                lad.join("Fishstrap/Modifications/ClientSettings"),
                v.join("version-aaa/ClientSettings")
            ]
        );
        assert!(targets(&temp("none")).is_empty());
        let _ = fs::remove_dir_all(lad);
    }

    #[test]
    fn fps_merge_keeps_other_flags() {
        let dir = temp("merge").join("ClientSettings");
        apply(&dir, None, Some(144)).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&fs::read(dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(v, serde_json::json!({ FPS_FLAG: 144 }));
        fs::write(
            dir.join(FILE),
            r#"{"FFlagDebugGraphicsPreferD3D11": true, "DFIntTaskSchedulerTargetFps": 60}"#,
        )
        .unwrap();
        apply(&dir, None, Some(240)).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&fs::read(dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(
            v,
            serde_json::json!({ "FFlagDebugGraphicsPreferD3D11": true, FPS_FLAG: 240 })
        );
    }

    #[test]
    fn custom_file_merges_and_fps_still_applies() {
        let root = temp("custom");
        let dir = root.join("ClientSettings");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(FILE), r#"{"Keep": 1, "Both": "old"}"#).unwrap();
        fs::write(
            root.join("mine.json"),
            r#"{"Both": "new", "Added": true, "DFIntTaskSchedulerTargetFps": 30}"#,
        )
        .unwrap();
        let custom = read_custom(&root.join("mine.json")).unwrap();
        apply(&dir, Some(&custom), Some(90)).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&fs::read(dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(
            v,
            serde_json::json!({ "Keep": 1, "Both": "new", "Added": true, FPS_FLAG: 90 })
        );
        // Without FPS unlock the custom file's own value stands.
        apply(&dir, Some(&custom), None).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&fs::read(dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(v[FPS_FLAG], 30);
        assert_eq!(fps_of(&custom), Some(30));
        set_fps(&dir, Some(25)).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&fs::read(dir.join(FILE)).unwrap()).unwrap();
        assert_eq!((v[FPS_FLAG].as_u64(), v["Keep"].as_u64()), (Some(25), Some(1)));
        set_fps(&dir, None).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&fs::read(dir.join(FILE)).unwrap()).unwrap();
        assert!(
            v.get(FPS_FLAG).is_none() && v["Added"] == true,
            "only the FPS flag goes"
        );
        fs::write(root.join("bad.json"), "[1]").unwrap();
        assert_eq!(
            read_custom(&root.join("bad.json")).unwrap_err().code,
            "client_settings_custom_invalid"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn corrupt_file_is_left_alone() {
        let dir = temp("corrupt");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(FILE), "{not json").unwrap();
        assert_eq!(apply(&dir, None, Some(60)).unwrap_err().code, "client_settings_corrupt");
        assert_eq!(fs::read_to_string(dir.join(FILE)).unwrap(), "{not json");
        let _ = fs::remove_dir_all(dir);
    }
}
