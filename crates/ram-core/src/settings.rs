use std::{fs, path::Path};

use serde::{Deserialize, Serialize};

use crate::AppResult;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Vi,
    En,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

/// Per-section settings; later slices add their fields here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// Keep the password typed into a prefilled login (upstream `SavePasswords`, default on).
    pub save_passwords: bool,
    /// Upstream `[Developer] DevMode`: shows tools that expose secrets (copy rbx-player link).
    pub dev_mode: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            save_passwords: true,
            dev_mode: false,
        }
    }
}

/// Upstream `[General]` launch keys; defaults are upstream's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Launch {
    /// Seconds between two accounts (`AccountJoinDelay`).
    pub join_delay_s: u32,
    /// Start the next account without waiting for the previous launch to finish (`AsyncJoin`).
    pub async_join: bool,
    /// Hold `ROBLOX_singletonMutex` so several clients can run (`EnableMultiRbx`).
    pub multi_instance: bool,
    /// Close the account's previous client before joining again (`AutoCloseLastProcess`).
    pub auto_close_last: bool,
    /// Write `DFIntTaskSchedulerTargetFps` before each launch (`UnlockFPS` / `MaxFPSValue`).
    pub unlock_fps: bool,
    pub max_fps: u32,
    /// Copied over `ClientAppSettings.json` before each launch when set (`CustomClientSettings`).
    pub custom_client_settings: String,
    /// Empty JobId → a random public server (`ShuffleJobId`, `ShuffleChoosesLowestServer`, `ShufflePageCount`).
    pub shuffle_job: bool,
    pub shuffle_lowest: bool,
    pub shuffle_pages: u32,
    /// `MaxRecentGames`.
    pub max_recent: u32,
    pub locale: String,
}

impl Default for Launch {
    fn default() -> Self {
        Self {
            join_delay_s: 8,
            async_join: false,
            multi_instance: false,
            auto_close_last: true,
            unlock_fps: false,
            max_fps: 120,
            custom_client_settings: String::new(),
            shuffle_job: false,
            shuffle_lowest: false,
            shuffle_pages: 5,
            max_recent: 8,
            locale: "en_us".into(),
        }
    }
}

/// Servers page (upstream `[General] ServerRegionFormat`, `IPApiLink`; the last two are new).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Servers {
    /// `<key>` = any IP lookup field (`city`, `countryCode`, `regionName`, `address`…).
    pub region_format: String,
    /// IP lookup URL; `<ip>` is replaced by the server address. ip-api's free tier allows about 45 lookups a minute.
    pub ip_api_url: String,
    /// Server pages (100 servers each) Player finder and Small servers read. Roblox allows 3 pages a minute
    /// signed out, so 5 pages take up to about a minute.
    pub finder_pages: u32,
    /// A "small" server has at most this many players.
    pub small_server_max: u32,
}

impl Default for Servers {
    fn default() -> Self {
        Self {
            region_format: "<city>, <countryCode>".into(),
            ip_api_url: "http://ip-api.com/json/<ip>".into(),
            finder_pages: 5,
            small_server_max: 5,
        }
    }
}

/// Accounts page: cookie refresh and bulk checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Accounts {
    /// Every 5 minutes, give accounts unused for over 20 days a new cookie (upstream `[General] AutoCookieRefresh`,
    /// default on). An account opts out with the field `NoCookieRefresh` = `true`.
    pub auto_cookie_refresh: bool,
    /// Pause between two accounts of a bulk check. 1 s keeps a 100-account run (3 calls each) under Roblox's limits
    /// in about two minutes; 429s are waited out anyway.
    pub bulk_spacing_ms: u32,
}

impl Default for Accounts {
    fn default() -> Self {
        Self {
            auto_cookie_refresh: true,
            bulk_spacing_ms: 1000,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watcher {}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebApi {}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Nexus {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    pub theme: Theme,
    pub close_to_tray: bool,
    pub streamer_mode: bool,
    pub general: General,
    pub launch: Launch,
    pub servers: Servers,
    pub accounts: Accounts,
    pub watcher: Watcher,
    pub webapi: WebApi,
    pub nexus: Nexus,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            theme: Theme::default(),
            close_to_tray: true,
            streamer_mode: false,
            general: General::default(),
            launch: Launch::default(),
            servers: Servers::default(),
            accounts: Accounts::default(),
            watcher: Watcher::default(),
            webapi: WebApi::default(),
            nexus: Nexus::default(),
        }
    }
}

impl Settings {
    /// Missing file → defaults. Unparseable file → moved to `<name>.bak`, defaults returned.
    pub fn load(path: &Path) -> AppResult<Self> {
        let parsed = match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).ok(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => None,
            Err(e) => return Err(e.into()),
        };
        if let Some(s) = parsed {
            return Ok(s);
        }
        fs::rename(path, path.with_extension("toml.bak"))?;
        Ok(Self::default())
    }

    /// Atomic write: a crash never leaves half a file.
    pub fn save(&self, path: &Path) -> AppResult<()> {
        crate::fsutil::write_atomic(path, toml::to_string_pretty(self)?.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ram-core-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = temp_dir("missing");
        let s = Settings::load(&dir.join("settings.toml")).unwrap();
        assert_eq!(s, Settings::default());
        assert!(s.close_to_tray);
        assert_eq!((s.language, s.theme), (Language::Vi, Theme::Dark));
    }

    #[test]
    fn round_trip() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("settings.toml");
        let s = Settings {
            language: Language::En,
            theme: Theme::System,
            close_to_tray: false,
            streamer_mode: true,
            ..Settings::default()
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), s);
        assert!(!path.with_extension("toml.tmp").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn partial_file_fills_defaults() {
        let dir = temp_dir("partial");
        let path = dir.join("settings.toml");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, "theme = \"light\"\n[launch]\nmax_fps = 240\n").unwrap();
        let s = Settings::load(&path).unwrap();
        assert_eq!(s.theme, Theme::Light);
        assert!(s.close_to_tray);
        assert!(s.general.save_passwords, "upstream SavePasswords defaults to true");
        // Upstream [General] defaults for every launch key the file leaves out.
        assert_eq!(
            (
                s.launch.max_fps,
                s.launch.join_delay_s,
                s.launch.shuffle_pages,
                s.launch.max_recent
            ),
            (240, 8, 5, 8)
        );
        assert!(s.launch.auto_close_last && !s.launch.multi_instance && !s.launch.unlock_fps);
        assert_eq!(s.launch.locale, "en_us");
        assert_eq!(
            s.servers,
            Servers::default(),
            "a file without [servers] gets its defaults"
        );
        assert_eq!(
            s.servers.region_format, "<city>, <countryCode>",
            "upstream ServerRegionFormat"
        );
        assert!(
            s.accounts.auto_cookie_refresh,
            "upstream AutoCookieRefresh defaults to true"
        );
        assert_eq!(s.accounts.bulk_spacing_ms, 1000);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_file_gives_defaults_and_keeps_backup() {
        let dir = temp_dir("corrupt");
        let path = dir.join("settings.toml");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, "language = [not toml").unwrap();
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());
        assert!(!path.exists());
        let bak = fs::read_to_string(path.with_extension("toml.bak")).unwrap();
        assert_eq!(bak, "language = [not toml");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn wrong_value_type_is_corrupt() {
        let dir = temp_dir("badvalue");
        let path = dir.join("settings.toml");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, "language = \"fr\"\n").unwrap();
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());
        assert!(path.with_extension("toml.bak").exists());
        let _ = fs::remove_dir_all(dir);
    }
}
