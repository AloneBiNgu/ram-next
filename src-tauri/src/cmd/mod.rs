//! Tauri commands, one module per feature (`cmd/<feature>.rs` holds its `pub` commands).

pub mod accounts;
pub mod launch;
pub mod login;
pub mod roblox;
pub mod servers;
mod settings;
mod shell;

/// The one command list. Each slice adds its `mod <feature>;` above and appends its own commands here.
pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        settings::get_settings,
        settings::set_settings,
        shell::to_tray,
        accounts::store_status,
        accounts::store_unlock,
        accounts::store_set_mode,
        accounts::accounts_list,
        accounts::accounts_update,
        accounts::accounts_set_group,
        accounts::accounts_reorder,
        accounts::accounts_remove,
        accounts::accounts_restore_removed,
        accounts::accounts_pick_upstream_file,
        accounts::accounts_import_upstream,
        accounts::accounts_copy_cookie,
        roblox::accounts_add_cookies,
        roblox::accounts_refresh,
        roblox::accounts_headshots,
        roblox::accounts_quick_login,
        login::login_open,
        login::browser_open,
        launch::launch_join,
        launch::launch_cancel,
        launch::launch_save_target,
        launch::launch_copy_link,
        launch::games_info,
        launch::games_recent,
        launch::games_favorites,
        launch::games_favorite_add,
        launch::games_favorite_remove,
        servers::servers_list,
        servers::servers_small,
        servers::servers_find,
        servers::servers_cancel,
        servers::servers_region,
        servers::games_search,
        servers::games_universe,
        servers::outfits_list,
        servers::outfits_wear,
    ]
}
