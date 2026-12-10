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

/// Accounts page: cookie refresh, bulk checks, presence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Accounts {
    /// Every 5 minutes, give accounts unused for over 20 days a new cookie (upstream `[General] AutoCookieRefresh`,
    /// default on). An account opts out with the field `NoCookieRefresh` = `true`.
    pub auto_cookie_refresh: bool,
    /// Pause between two accounts of a bulk check. 1 s keeps a 100-account run (3 calls each) under Roblox's limits
    /// in about two minutes; 429s are waited out anyway.
    pub bulk_spacing_ms: u32,
    /// Online / in game / in Studio dot in the accounts table (upstream `[General] ShowPresence`, default on).
    pub show_presence: bool,
    /// Seconds between presence reads. Upstream wrote `PresenceUpdateRate=5` but its timer ran every 2 minutes and
    /// never read the key; 120 s keeps that. One request per 50 accounts (Roblox allows 60 a minute).
    pub presence_update_rate: u32,
}

impl Default for Accounts {
    fn default() -> Self {
        Self {
            auto_cookie_refresh: true,
            bulk_spacing_ms: 1000,
            show_presence: true,
            presence_update_rate: 120,
        }
    }
}

/// Upstream `[Watcher]` keys and defaults (`Forms/ServerList.cs`), except `enabled`, which stays off until the
/// user turns it on. What each rule really checks: `procs::watcher`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watcher {
    pub enabled: bool,
    /// Close a client that went back to the home menu (upstream "Exit if beta detected").
    pub exit_on_beta: bool,
    /// Close a client with no game connection for longer than `no_connection_timeout` s.
    pub exit_if_no_connection: bool,
    pub no_connection_timeout: u32,
    /// Remember each account's window position and put its next client there.
    pub save_window_positions: bool,
    /// Home-menu check also requires the game's DataModel to have stopped.
    pub verify_data_model: bool,
    /// Never act on clients that were running before the watcher was turned on.
    pub ignore_existing_processes: bool,
    /// Close a client whose window title is not `expected_window_title`.
    pub close_rbx_window_title: bool,
    pub expected_window_title: String,
    /// Close a client using less than `memory_low_value` MB (a stuck or crashed client).
    pub close_rbx_memory: bool,
    pub memory_low_value: u32,
    /// Seconds between two watcher scans.
    pub scan_interval: u32,
    /// Upstream's log read period (ms); RAM Next reads the logs on each scan and keeps the key for imported settings.
    pub read_interval: u32,
}

impl Default for Watcher {
    fn default() -> Self {
        Self {
            enabled: false,
            exit_on_beta: false,
            exit_if_no_connection: false,
            no_connection_timeout: 60,
            save_window_positions: false,
            verify_data_model: true,
            ignore_existing_processes: true,
            close_rbx_window_title: false,
            expected_window_title: "Roblox".into(),
            close_rbx_memory: false,
            memory_low_value: 200,
            scan_interval: 6,
            read_interval: 250,
        }
    }
}

/// Processes page (new in RAM Next).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Processes {
    /// Milliseconds between two refreshes of the Processes page while it is open.
    pub tick_ms: u32,
}

impl Default for Processes {
    fn default() -> Self {
        Self { tick_ms: 1000 }
    }
}

/// Upstream `[WebServer]` keys and defaults, plus `[Developer] EnableWebServer` as `enabled`: off, port 7963,
/// every allow flag off, loopback only. The password is not kept here: it is DPAPI-encrypted in `data/webapi.key`
/// (`webapi::password`). What each flag opens: `webapi`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebServer {
    pub enabled: bool,
    pub port: u16,
    pub allow_get_cookie: bool,
    pub allow_get_accounts: bool,
    pub allow_launch_account: bool,
    pub allow_account_editing: bool,
    pub every_request_requires_password: bool,
    /// Listen on every interface (`0.0.0.0`) instead of `127.0.0.1`; other machines then need the password.
    pub allow_external_connections: bool,
}

impl Default for WebServer {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 7963,
            allow_get_cookie: false,
            allow_get_accounts: false,
            allow_launch_account: false,
            allow_account_editing: false,
            every_request_requires_password: false,
            allow_external_connections: false,
        }
    }
}

/// Upstream `[AccountControl]` keys and defaults (`Nexus/AccountControl.cs`). Keys upstream left without a default
/// get conservative ones: everything automatic stays off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccountControl {
    /// Listen on every interface (`0.0.0.0`) instead of `127.0.0.1` (`AllowExternalConnections`).
    pub allow_external_connections: bool,
    /// Seconds without a ping before an account with auto-relaunch is relaunched; set on the account after each
    /// relaunch (`RelaunchDelay`).
    pub relaunch_delay: f64,
    /// Seconds between two auto-relaunch checks; at most one account is relaunched per check (`LauncherDelayNumber`).
    pub launcher_delay: u32,
    pub nexus_port: u16,
    /// Start Nexus when the app starts (`StartOnLaunch`).
    pub start_on_launch: bool,
    /// Append each account's script output to `data/nexus-logs/<user>.txt` (`SaveOutput`).
    pub save_output: bool,
    /// Minimize the controlled accounts' clients every `auto_minimize_interval` s (`AutoMinimizeEnabled`).
    pub auto_minimize: bool,
    pub auto_minimize_interval: u32,
    /// Close controlled accounts' clients (`AutoCloseEnabled`): per instance after `auto_close_interval` minutes of
    /// running, or all of them every `auto_close_interval` minutes (`AutoCloseType`); and all of them whenever more
    /// than `max_instances` have a window.
    pub auto_close: bool,
    pub auto_close_interval: u32,
    pub auto_close_type: AutoCloseType,
    pub max_instances: u32,
    /// Skip relaunch checks while the machine is offline (`InternetCheck`).
    pub internet_check: bool,
    /// Relaunch when Roblox presence says "not in game" instead of when pings stop (`UsePresence`).
    pub use_presence: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AutoCloseType {
    #[default]
    PerInstance,
    Global,
}

impl Default for AccountControl {
    fn default() -> Self {
        Self {
            allow_external_connections: false,
            relaunch_delay: 60.0,
            launcher_delay: 9,
            nexus_port: 5242,
            start_on_launch: false,
            save_output: false,
            auto_minimize: false,
            auto_minimize_interval: 15,
            auto_close: false,
            auto_close_interval: 30,
            auto_close_type: AutoCloseType::PerInstance,
            max_instances: 10,
            internet_check: false,
            use_presence: false,
        }
    }
}

/// Group scheduler (new in RAM Next): keeps `target` accounts of a group in game, rotating through the group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scheduler {
    /// Seconds between any two scheduler launches; at least `[launch] join_delay_s` is used.
    pub spacing_s: u32,
    /// Scheduler launches allowed in any 60 s, over all groups.
    pub per_minute: u32,
    pub groups: Vec<GroupSchedule>,
}

impl Default for Scheduler {
    fn default() -> Self {
        Self {
            spacing_s: 15,
            per_minute: 3,
            groups: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupSchedule {
    pub group: String,
    /// Accounts of the group to keep in game at once.
    pub target: u32,
    /// Minutes one account plays before it is closed and the next one starts; 0 = no rotation.
    pub session_min: u32,
    pub place_id: u64,
    pub job_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    pub processes: Processes,
    pub webserver: WebServer,
    pub account_control: AccountControl,
    pub scheduler: Scheduler,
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
            processes: Processes::default(),
            webserver: WebServer::default(),
            account_control: AccountControl::default(),
            scheduler: Scheduler::default(),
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

    #[test]
    fn watcher_keeps_upstream_defaults_but_starts_off() {
        let dir = temp_dir("watcher");
        let path = dir.join("settings.toml");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, "[watcher]\nscan_interval = 3\n").unwrap();
        let s = Settings::load(&path).unwrap();
        let w = &s.watcher;
        assert!(!w.enabled, "off until the user turns it on");
        assert_eq!(w.scan_interval, 3);
        assert!(w.verify_data_model && w.ignore_existing_processes);
        assert_eq!(
            (
                w.no_connection_timeout,
                w.memory_low_value,
                w.read_interval,
                w.expected_window_title.as_str()
            ),
            (60, 200, 250, "Roblox")
        );
        assert_eq!(s.processes.tick_ms, 1000);
        assert!(s.accounts.show_presence);
        assert_eq!(s.webserver.port, 7963);
        assert!(!s.webserver.enabled && !s.webserver.allow_external_connections);
        let ac = &s.account_control;
        assert_eq!((ac.relaunch_delay, ac.launcher_delay, ac.nexus_port), (60.0, 9, 5242));
        assert!(!ac.allow_external_connections && !ac.start_on_launch && !ac.auto_close && !ac.auto_minimize);
        assert!(s.scheduler.groups.is_empty() && s.scheduler.per_minute > 0);
        let _ = fs::remove_dir_all(dir);
    }
}
