import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AppError } from "../accounts/store.svelte";

/** Mirrors `cmd::webapi::Status`. The password itself never comes back. */
export type WebApiStatus = { listening: string | null; error: AppError | null; hasPassword: boolean; passwordMin: number };
/** Mirrors `cmd::webapi::LogEntry`: method, account id and status only. */
export type WebApiRequest = { id: number; at: number; method: string | null; accountId: number | null; status: number };

const local = !isTauri();
/** Requests the page keeps (the backend keeps as many). */
const LOG_MAX = 200;

class WebApi {
  status: WebApiStatus = $state.raw({ listening: null, error: null, hasPassword: false, passwordMin: 6 });
  log: WebApiRequest[] = $state.raw([]);
}
export const webapi = new WebApi();

/** Status for the status bar and the Settings page, kept live by `webapi://status` and `webapi://request`. */
export async function loadWebApi() {
  if (local) return;
  await Promise.all([
    listen<WebApiStatus>("webapi://status", (e) => (webapi.status = e.payload)),
    listen<WebApiRequest>("webapi://request", (e) => (webapi.log = [e.payload, ...webapi.log].slice(0, LOG_MAX))),
  ]);
  [webapi.status, webapi.log] = await Promise.all([invoke<WebApiStatus>("webapi_status"), invoke<WebApiRequest[]>("webapi_log")]);
}

/** Sets the password (`null` removes it); throws the backend error (`password_too_short`). */
export async function setPassword(password: string | null) {
  if (!local) webapi.status = await invoke<WebApiStatus>("webapi_set_password", { password });
}
