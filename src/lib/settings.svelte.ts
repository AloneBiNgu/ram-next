import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { showError } from "./toast.svelte";

/** Mirrors `ram_core::settings::Settings`. */
export type Settings = {
  language: "vi" | "en";
  theme: "dark" | "light" | "system";
  close_to_tray: boolean;
  streamer_mode: boolean;
  general: { save_passwords: boolean };
  launch: Record<string, never>;
  watcher: Record<string, never>;
  webapi: Record<string, never>;
  nexus: Record<string, never>;
};

const DEFAULTS: Settings = {
  language: "vi",
  theme: "dark",
  close_to_tray: true,
  streamer_mode: false,
  general: { save_passwords: true },
  launch: {},
  watcher: {},
  webapi: {},
  nexus: {},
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

/** Applies `patch` and persists it; a failure is shown as a toast and the on-disk values come back. */
export async function saveSettings(patch: Partial<Settings>) {
  Object.assign(settings, patch);
  const snapshot = $state.snapshot(settings);
  if (!isTauri()) {
    localStorage.setItem(BROWSER_KEY, JSON.stringify(snapshot));
    return;
  }
  try {
    Object.assign(settings, await invoke<Settings>("set_settings", { settings: snapshot }));
  } catch (e) {
    showError("settings.saveFailed", e);
    Object.assign(settings, await invoke<Settings>("get_settings").catch(() => snapshot));
  }
}

export async function toTray() {
  if (isTauri()) await invoke("to_tray");
}
