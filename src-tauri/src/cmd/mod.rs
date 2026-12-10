//! Tauri commands, one module per feature (`cmd/<feature>.rs` holds its `pub` commands).

pub mod accounts;
pub mod automation;
pub mod launch;
pub mod login;
pub mod procs;
pub mod roblox;
pub mod servers;
mod settings;
mod shell;
pub mod utils;
pub mod webapi;

/// Locks `m`, taking the data even when another thread panicked holding it (state here stays consistent).
pub(crate) fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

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
        utils::utils_overview,
        utils::utils_change_password,
        utils::utils_change_email,
        utils::utils_set_privacy,
        utils::utils_pin,
        utils::utils_set_display_name,
        utils::utils_blocked,
        utils::utils_block,
        utils::utils_unblock_all,
        utils::utils_sign_out,
        utils::utils_join_group,
        utils::utils_cancel,
        utils::bulk_check,
        procs::procs_list,
        procs::procs_visible,
        procs::procs_control,
        procs::procs_rules_get,
        procs::procs_rules_set,
        procs::watcher_status,
        procs::watcher_start,
        procs::watcher_stop,
        procs::presence_last,
        procs::presence_refresh,
        webapi::webapi_status,
        webapi::webapi_log,
        webapi::webapi_set_password,
        automation::nexus_status,
        automation::nexus_start,
        automation::nexus_stop,
        automation::nexus_accounts,
        automation::nexus_add,
        automation::nexus_remove,
        automation::nexus_edit,
        automation::nexus_send,
        automation::nexus_logs,
        automation::nexus_clear_logs,
        automation::nexus_elements,
        automation::nexus_click,
        automation::nexus_set_text,
        automation::nexus_clear_elements,
        automation::nexus_import,
        automation::scheduler_status,
        automation::scheduler_save,
        automation::scheduler_remove,
        automation::scheduler_start,
        automation::scheduler_stop,
    ]
}
