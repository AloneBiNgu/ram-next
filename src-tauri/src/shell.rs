use ram_core::settings::{Language, Settings};
use tauri::{
    AppHandle, Manager, WebviewWindowBuilder, Wry,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

use crate::state::AppState;

pub const MAIN: &str = "main";

/// Shows the main window, recreating it from config when close-to-tray destroyed it.
pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let Some(cfg) = app.config().app.windows.iter().find(|w| w.label == MAIN) else {
        return;
    };
    match WebviewWindowBuilder::from_config(app, cfg).and_then(|b| b.build()) {
        Ok(w) => {
            let _ = w.set_focus();
        }
        Err(e) => eprintln!("reopen window: {e}"),
    }
}

pub struct TrayItems {
    open: MenuItem<Wry>,
    streamer: CheckMenuItem<Wry>,
    quit: MenuItem<Wry>,
}

impl TrayItems {
    pub fn sync(&self, s: &Settings) {
        let (open, streamer, quit) = labels(s.language);
        let _ = self.open.set_text(open);
        let _ = self.streamer.set_text(streamer);
        let _ = self.streamer.set_checked(s.streamer_mode);
        let _ = self.quit.set_text(quit);
    }
}

// Tray labels live in Rust (the tray works with no webview); keep wording in sync with src/lib/i18n/{vi,en}.json.
fn labels(lang: Language) -> (&'static str, &'static str, &'static str) {
    match lang {
        Language::Vi => ("Mở RAM Next", "Chế độ Streamer", "Thoát"),
        Language::En => ("Open RAM Next", "Streamer mode", "Quit"),
    }
}

pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let state = app.state::<AppState>();
    let s = state.settings().clone();
    let (open_l, streamer_l, quit_l) = labels(s.language);
    let open = MenuItem::with_id(app, "open", open_l, true, None::<&str>)?;
    let streamer = CheckMenuItem::with_id(app, "streamer", streamer_l, true, s.streamer_mode, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", quit_l, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &streamer, &PredefinedMenuItem::separator(app)?, &quit])?;

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("RAM Next")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "streamer" => {
                if let Err(e) = app
                    .state::<AppState>()
                    .update(app, |s| s.streamer_mode = !s.streamer_mode)
                {
                    eprintln!("streamer toggle: {e}");
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    let _ = state.tray.set(TrayItems { open, streamer, quit });
    Ok(())
}
