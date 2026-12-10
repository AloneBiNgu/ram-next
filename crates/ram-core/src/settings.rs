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
}

impl Default for General {
    fn default() -> Self {
        Self { save_passwords: true }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Launch {}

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

    /// Writes a sibling temp file, then renames it over `path` so a crash never leaves half a file.
    pub fn save(&self, path: &Path) -> AppResult<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, toml::to_string_pretty(self)?)?;
        fs::rename(&tmp, path)?;
        Ok(())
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
        fs::write(&path, "theme = \"light\"\n").unwrap();
        let s = Settings::load(&path).unwrap();
        assert_eq!(s.theme, Theme::Light);
        assert!(s.close_to_tray);
        assert!(s.general.save_passwords, "upstream SavePasswords defaults to true");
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
