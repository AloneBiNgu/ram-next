import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { SvelteSet } from "svelte/reactivity";
import { showError, showUndo } from "../../lib/toast.svelte";
import { fixtureAccounts, groupInfo } from "./fixture";

/** Mirrors `cmd::accounts::AccountRow`: never the cookie or password. */
export type Account = {
  userId: number;
  username: string;
  displayName: string | null;
  alias: string;
  description: string;
  group: string;
  groupTitle: string;
  groupRank: number;
  fields: Record<string, string>;
  /** ISO time, null = never used. */
  lastUse: string | null;
  valid: boolean;
  /** Last Robux balance read by a refresh; null until then. */
  robux: number | null;
  order: number;
  hasPassword: boolean;
};

export type AppError = { code: string; message: string };
export type Mode = "dpapi" | "password";
/** Mirrors `cmd::accounts::StoreStatus`; `passwordMin` is `ram_core::store::MASTER_PASSWORD_MIN`. */
export type StoreStatus = {
  state: "loading" | "open" | "locked" | "failed";
  mode: Mode | null;
  error: AppError | null;
  path: string;
  passwordMin: number;
};
export type ImportReport = { added: number; updated: number; skipped: number };
/** Mirrors `cmd::roblox::Report`: `invalid`/`failed` are `#n` (n-th pasted cookie) or usernames, never cookies. */
export type AddReport = { added: number; updated: number; duplicates: number; invalid: string[]; failed: string[] };
/** Mirrors `cmd::roblox::RefreshReport`: usernames. */
export type RefreshReport = { updated: number; invalid: string[]; failed: string[] };
export type QuickLoginInfo = { deviceInfo: string | null; location: string | null };
export type Patch = Partial<Pick<Account, "alias" | "description" | "group" | "fields">>;

export const ALIAS_MAX = 50;
export const DESCRIPTION_MAX = 5000;

class Accounts {
  list: Account[] = $state.raw([]);
  /** Headshot data URLs by user id; missing = initials. */
  headshots: Record<number, string> = $state({});
  status: StoreStatus = $state.raw({ state: "loading", mode: null, error: null, path: "", passwordMin: 8 });
}
export const accounts = new Accounts();

/** Selection is shared so the sidebar and palette can act on it. */
export const selected = new SvelteSet<number>();
/** Ids being dragged (HTML drag data is unreadable until drop). */
export const drag: { ids: number[] } = { ids: [] };
/** Sidebar group filter. */
export const view: { group: string | null } = $state({ group: null });

// Plain `vite` (no Tauri): fixture rows edited in memory so the UI can be developed in a browser.
const local = !isTauri();
let removedLocal: Account[] = [];

function setLocal(list: Account[]) {
  accounts.list = list.map((a, i) => ({ ...a, order: i, ...groupInfo(a.group) }));
}

/** Loads status and rows and follows `accounts://changed`. */
export async function loadAccounts() {
  if (local) {
    setLocal(fixtureAccounts);
    accounts.status = { state: "open", mode: "dpapi", error: null, path: "data/accounts.dat", passwordMin: 8 };
    return;
  }
  await listen<Account[]>("accounts://changed", (e) => (accounts.list = e.payload));
  await listen<AppError>("accounts://save-failed", (e) => showError("accounts.saveFailed", e.payload));
  accounts.status = await invoke<StoreStatus>("store_status");
  if (accounts.status.state === "open") accounts.list = await invoke<Account[]>("accounts_list");
}

/** Loads headshots for accounts that have none yet (cached on disk by the backend for 24 h). */
export async function loadHeadshots(ids: number[]) {
  const missing = ids.filter((id) => !(id in accounts.headshots));
  if (local || !missing.length) return;
  for (const id of missing) accounts.headshots[id] = ""; // in flight: ask once
  try {
    Object.assign(accounts.headshots, await invoke<Record<number, string>>("accounts_headshots", { ids: missing }));
  } catch (e) {
    for (const id of missing) delete accounts.headshots[id];
    showError("accounts.actionFailed", e);
  }
}

/** Runs a store command; failures show a toast and resolve to `undefined`. */
async function run<T>(cmd: string, args: Record<string, unknown>, offline: () => T): Promise<T | undefined> {
  try {
    return local ? offline() : await invoke<T>(cmd, args);
  } catch (e) {
    showError("accounts.actionFailed", e);
  }
}

export const update = (id: number, patch: Patch) =>
  run("accounts_update", { id, patch }, () => setLocal(accounts.list.map((a) => (a.userId === id ? { ...a, ...patch } : a))));

export const setGroup = (ids: number[], group: string) =>
  run("accounts_set_group", { ids, group }, () =>
    setLocal(accounts.list.map((a) => (ids.includes(a.userId) ? { ...a, group: group.trim() || "Default" } : a))),
  );

/** `ids` first in that order, the rest after in their current order. */
export const reorder = (ids: number[]) =>
  run("accounts_reorder", { ids }, () => {
    const rank = (a: Account) => (ids.includes(a.userId) ? ids.indexOf(a.userId) : ids.length);
    setLocal([...accounts.list].sort((a, b) => rank(a) - rank(b)));
  });

export async function remove(ids: number[]) {
  const n = await run("accounts_remove", { ids }, () => {
    removedLocal = accounts.list.filter((a) => ids.includes(a.userId));
    setLocal(accounts.list.filter((a) => !ids.includes(a.userId)));
    return removedLocal.length;
  });
  if (!n) return;
  for (const id of ids) selected.delete(id);
  showUndo("accounts.removed", { n }, () =>
    run("accounts_restore_removed", {}, () => {
      const list = [...accounts.list];
      for (const a of removedLocal) list.splice(Math.min(a.order, list.length), 0, a);
      setLocal(list);
    }),
  );
}

export const copyCookie = (id: number) => run("accounts_copy_cookie", { id }, () => undefined);

export async function copyText(text: string) {
  try {
    await navigator.clipboard.writeText(text);
  } catch (e) {
    showError("accounts.actionFailed", e);
  }
}

export const pickUpstreamFile = () => (local ? Promise.resolve(null) : invoke<string | null>("accounts_pick_upstream_file"));

/** Validates every cookie in `text` with Roblox and adds/updates those accounts. Throws so the dialog can show it. */
export async function addCookies(text: string): Promise<AddReport> {
  if (local) return { added: 0, updated: 0, duplicates: 0, invalid: [], failed: [] };
  return invoke<AddReport>("accounts_add_cookies", { text });
}

export const refresh = (ids: number[]) => run<RefreshReport>("accounts_refresh", { ids }, () => ({ updated: 0, invalid: [], failed: [] }));

/** Opens the Roblox login window; `id` = log in again as that account (prefilled). Resolves to the window label. */
export const loginOpen = (id: number | null, prefill: { username: string; password: string } | null = null) =>
  run<string>("login_open", { id, prefill }, () => "");

export const browserOpen = (id: number) => run("browser_open", { id }, () => undefined);

/** Step 1 (`confirm` false) returns the device asking; step 2 approves. Throws so the dialog can show it inline. */
export async function quickLogin(id: number, code: string, confirm: boolean) {
  return invoke<QuickLoginInfo | null>("accounts_quick_login", { id, code, confirm });
}

/** Throws the backend error (e.g. `import_needs_password`) so the dialog can react to it. */
export async function importUpstream(path: string, password: string | null): Promise<ImportReport> {
  return invoke<ImportReport>("accounts_import_upstream", { path, password });
}

/** Throws `store_wrong_password` so the unlock screen can show it inline. */
export async function unlock(password: string) {
  accounts.status = await invoke<StoreStatus>("store_unlock", { password });
}

/** Set, change or remove the master password; throws so the form can show the error inline. */
export async function setMode(mode: Mode, password: string | null, current: string | null) {
  if (local) {
    accounts.status = { ...accounts.status, mode };
    return;
  }
  accounts.status = await invoke<StoreStatus>("store_set_mode", { mode, password, current });
}
