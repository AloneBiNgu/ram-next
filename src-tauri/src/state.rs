use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard, OnceLock},
};

use ram_core::{AppResult, settings::Settings};
use tauri::{AppHandle, Emitter};

use crate::shell::TrayItems;

pub struct AppState {
    settings: Mutex<Settings>,
    settings_path: PathBuf,
    pub tray: OnceLock<TrayItems>,
}

impl AppState {
    pub fn new(settings: Settings, settings_path: PathBuf) -> Self {
        Self {
            settings: Mutex::new(settings),
            settings_path,
            tray: OnceLock::new(),
        }
    }

    pub fn settings(&self) -> MutexGuard<'_, Settings> {
        self.settings.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Applies `f` to a copy, persists it, and only then commits it to memory, syncs the tray and tells every window.
    /// A failed save leaves memory and disk unchanged.
    pub fn update(&self, app: &AppHandle, f: impl FnOnce(&mut Settings)) -> AppResult<Settings> {
        let snapshot = {
            // Held across the save so concurrent updates cannot overwrite each other.
            let mut current = self.settings();
            let mut next = current.clone();
            f(&mut next);
            next.save(&self.settings_path)?;
            *current = next.clone();
            next
        };
        if let Some(tray) = self.tray.get() {
            tray.sync(&snapshot);
        }
        let _ = app.emit("settings://changed", &snapshot);
        Ok(snapshot)
    }
}
