use ram_core::{AppResult, settings::Settings};
use tauri::{AppHandle, State};

use crate::state::AppState;

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppResult<Settings> {
    Ok(state.settings().clone())
}

/// Multi-instance is applied before saving, so a refused mutex leaves the setting off.
#[tauri::command]
pub fn set_settings(app: AppHandle, state: State<'_, AppState>, settings: Settings) -> AppResult<Settings> {
    super::launch::apply_multi(&app, settings.launch.multi_instance)?;
    state.update(&app, |s| *s = settings)
}
