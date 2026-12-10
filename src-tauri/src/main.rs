#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cmd;
mod shell;
mod state;

use ram_core::{paths, settings::Settings};
use tauri::{Manager, RunEvent, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const SHOW_HOTKEY: &str = "ctrl+shift+r";

fn main() {
    ram_core::roblox::install_crypto();
    let settings_path = paths::settings_path();
    let settings = Settings::load(&settings_path).unwrap_or_else(|e| {
        eprintln!("settings: {e}; using defaults");
        Settings::default()
    });

    let app = tauri::Builder::default()
        // Must be the first plugin so a second launch is caught before anything else starts.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| shell::show_main(app)))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state == ShortcutState::Pressed {
                        shell::show_main(app);
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(state::AppState::new(settings, settings_path))
        .manage(cmd::accounts::AccountsState::load(paths::store_path()))
        .manage(cmd::roblox::RobloxState::new())
        .manage(cmd::launch::LaunchState::default())
        .manage(cmd::servers::ServersState::default())
        .manage(cmd::utils::UtilsState::default())
        .manage(cmd::procs::ProcsState::new())
        .manage(cmd::webapi::WebApiState::load())
        .manage(cmd::automation::AutomationState::new())
        .invoke_handler(cmd::handler())
        .setup(|app| {
            cmd::login::sweep();
            let multi = app.state::<state::AppState>().settings().launch.multi_instance;
            if let Err(e) = cmd::launch::apply_multi(app.handle(), multi) {
                eprintln!("multi-instance: {e}");
            }
            cmd::utils::start_refresh_timer(app.handle().clone());
            cmd::procs::start(app.handle().clone());
            cmd::webapi::apply(app.handle());
            cmd::automation::init(app.handle());
            shell::build_tray(app.handle())?;
            if let Err(e) = app.global_shortcut().register(SHOW_HOTKEY) {
                eprintln!("hotkey {SHOW_HOTKEY}: {e}");
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != shell::MAIN {
                return; // only the main window decides about quitting; login/browser windows just close
            }
            let app = window.app_handle();
            match event {
                WindowEvent::CloseRequested { .. } if !app.state::<state::AppState>().settings().close_to_tray => {
                    app.exit(0);
                }
                WindowEvent::Destroyed => app.state::<cmd::procs::ProcsState>().window_gone(),
                _ => {}
            }
        })
        .build(tauri::generate_context!())
        .expect("failed to build RAM Next");

    app.run(|app, event| match event {
        // Closing the last window destroys its webview; the process lives on in the tray.
        // Explicit quits (tray "Thoát", close with close_to_tray off) carry an exit code.
        RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
        RunEvent::Exit => app.state::<cmd::accounts::AccountsState>().flush(app),
        _ => {}
    });
}
