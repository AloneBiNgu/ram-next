import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { showError } from "./toast.svelte";
import type { Key } from "./i18n/index.svelte";

/** Mirrors `ram_core::settings::Launch` (upstream [General] launch keys). */
export type LaunchSettings = {
  join_delay_s: number;
  async_join: boolean;
  multi_instance: boolean;
  auto_close_last: boolean;
  unlock_fps: boolean;
  max_fps: number;
  custom_client_settings: string;
  shuffle_job: boolean;
  shuffle_lowest: boolean;
  shuffle_pages: number;
  max_recent: number;
  locale: string;
};

/** Mirrors `ram_core::settings::Servers`. */
export type ServerSettings = {
  region_format: string;
  ip_api_url: string;
  finder_pages: number;
  small_server_max: number;
};

/** Mirrors `ram_core::settings::Accounts`. */
export type AccountSettings = {
  auto_cookie_refresh: boolean;
  bulk_spacing_ms: number;
  show_presence: boolean;
  presence_update_rate: number;
};

/** Mirrors `ram_core::settings::Watcher` (upstream `[Watcher]` keys). */
export type WatcherSettings = {
  enabled: boolean;
  exit_on_beta: boolean;
  exit_if_no_connection: boolean;
  no_connection_timeout: number;
  save_window_positions: boolean;
  verify_data_model: boolean;
  ignore_existing_processes: boolean;
  close_rbx_window_title: boolean;
  expected_window_title: string;
  close_rbx_memory: boolean;
  memory_low_value: number;
  scan_interval: number;
  read_interval: number;
};

/** Mirrors `ram_core::settings::WebServer` (upstream `[WebServer]` keys; `enabled` = `[Developer] EnableWebServer`). */
export type WebServerSettings = {
  enabled: boolean;
  port: number;
  allow_get_cookie: boolean;
  allow_get_accounts: boolean;
  allow_launch_account: boolean;
  allow_account_editing: boolean;
  every_request_requires_password: boolean;
  allow_external_connections: boolean;
};

/** Mirrors `ram_core::settings::AccountControl` (upstream `[AccountControl]` keys). */
export type AccountControlSettings = {
  allow_external_connections: boolean;
  relaunch_delay: number;
  launcher_delay: number;
  nexus_port: number;
  start_on_launch: boolean;
  save_output: boolean;
  auto_minimize: boolean;
  auto_minimize_interval: number;
  auto_close: boolean;
  auto_close_interval: number;
  auto_close_type: "perInstance" | "global";
  max_instances: number;
  internet_check: boolean;
  use_presence: boolean;
};

/** Mirrors `ram_core::settings::GroupSchedule`. */
export type GroupSchedule = { group: string; target: number; session_min: number; place_id: number; job_id: string };
/** Mirrors `ram_core::settings::Scheduler`. */
export type SchedulerSettings = { spacing_s: number; per_minute: number; groups: GroupSchedule[] };

/** Mirrors `ram_core::settings::Settings`. */
export type Settings = {
  language: "vi" | "en";
  theme: "dark" | "light" | "system";
  close_to_tray: boolean;
  streamer_mode: boolean;
  general: { save_passwords: boolean; dev_mode: boolean };
  launch: LaunchSettings;
  servers: ServerSettings;
  accounts: AccountSettings;
  watcher: WatcherSettings;
  processes: { tick_ms: number };
  webserver: WebServerSettings;
  account_control: AccountControlSettings;
  scheduler: SchedulerSettings;
};

const DEFAULTS: Settings = {
  language: "vi",
  theme: "dark",
  close_to_tray: true,
  streamer_mode: false,
  general: { save_passwords: true, dev_mode: false },
  launch: {
    join_delay_s: 8,
    async_join: false,
    multi_instance: false,
    auto_close_last: true,
    unlock_fps: false,
    max_fps: 120,
    custom_client_settings: "",
    shuffle_job: false,
    shuffle_lowest: false,
    shuffle_pages: 5,
    max_recent: 8,
    locale: "en_us",
  },
  servers: { region_format: "<city>, <countryCode>", ip_api_url: "http://ip-api.com/json/<ip>", finder_pages: 5, small_server_max: 5 },
  accounts: { auto_cookie_refresh: true, bulk_spacing_ms: 1000, show_presence: true, presence_update_rate: 120 },
  watcher: {
    enabled: false,
    exit_on_beta: false,
    exit_if_no_connection: false,
    no_connection_timeout: 60,
    save_window_positions: false,
    verify_data_model: true,
    ignore_existing_processes: true,
    close_rbx_window_title: false,
    expected_window_title: "Roblox",
    close_rbx_memory: false,
    memory_low_value: 200,
    scan_interval: 6,
    read_interval: 250,
  },
  processes: { tick_ms: 1000 },
  webserver: {
    enabled: false,
    port: 7963,
    allow_get_cookie: false,
    allow_get_accounts: false,
    allow_launch_account: false,
    allow_account_editing: false,
    every_request_requires_password: false,
    allow_external_connections: false,
  },
  account_control: {
    allow_external_connections: false,
    relaunch_delay: 60,
    launcher_delay: 9,
    nexus_port: 5242,
    start_on_launch: false,
    save_output: false,
    auto_minimize: false,
    auto_minimize_interval: 15,
    auto_close: false,
    auto_close_interval: 30,
    auto_close_type: "perInstance",
    max_instances: 10,
    internet_check: false,
    use_presence: false,
  },
  scheduler: { spacing_s: 15, per_minute: 3, groups: [] },
};

// Plain `vite` (no Tauri) keeps settings in localStorage so the UI can be developed in a browser.
const BROWSER_KEY = "ram-next.settings";

export const settings: Settings = $state({ ...DEFAULTS });

/** Throws when the backend cannot be reached; `settings` then keeps the defaults. */
export async function loadSettings() {
  if (!isTauri()) {
    try {
      const stored: unknown = JSON.parse(localStorage.getItem(BROWSER_KEY) ?? "{}");
      if (stored && typeof stored === "object") Object.assign(settings, stored);
    } catch {
      localStorage.removeItem(BROWSER_KEY); // corrupt dev-only copy: start again from defaults
    }
    return;
  }
  Object.assign(settings, await invoke<Settings>("get_settings"));
  await listen<Settings>("settings://changed", (e) => Object.assign(settings, e.payload));
}

/** Applies `patch` and persists it; a failure is shown as a toast (`errorKey`) and the on-disk values come back. */
export async function saveSettings(patch: Partial<Settings>, errorKey: Key = "settings.saveFailed") {
  Object.assign(settings, patch);
  const snapshot = $state.snapshot(settings);
  if (!isTauri()) {
    localStorage.setItem(BROWSER_KEY, JSON.stringify(snapshot));
    return;
  }
  try {
    Object.assign(settings, await invoke<Settings>("set_settings", { settings: snapshot }));
  } catch (e) {
    showError(errorKey, e);
    Object.assign(settings, await invoke<Settings>("get_settings").catch(() => snapshot));
  }
}

export async function toTray() {
  if (isTauri()) await invoke("to_tray");
}

/** A typed number rounded and clamped to `min..max`; anything unreadable keeps `fallback`. */
export function clampInt(raw: string, min: number, max: number, fallback: number): number {
  const n = Math.round(Number(raw));
  return raw.trim() !== "" && Number.isFinite(n) ? Math.min(Math.max(n, min), max) : fallback;
}
