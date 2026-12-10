use ram_core::{AppResult, settings::Settings};
use tauri::{AppHandle, Manager, State};

use crate::state::AppState;

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppResult<Settings> {
    Ok(state.settings().clone())
}

/// Multi-instance is applied before saving, so a refused mutex leaves the setting off. The processes loop then
/// picks up watcher and tick changes at once.
#[tauri::command]
pub fn set_settings(app: AppHandle, state: State<'_, AppState>, settings: Settings) -> AppResult<Settings> {
    super::launch::apply_multi(&app, settings.launch.multi_instance)?;
    let saved = state.update(&app, |s| *s = settings)?;
    app.state::<super::procs::ProcsState>().wake();
    Ok(saved)
}
