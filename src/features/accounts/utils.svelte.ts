import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { SvelteMap } from "svelte/reactivity";
import { isKey, t } from "../../lib/i18n/index.svelte";
import type { AppError } from "./store.svelte";

/** Mirrors `ram_core::utils::JoinPrivacy` (who may join the account in experiences). */
export type JoinPrivacy = "AllUsers" | "Followers" | "Following" | "Friends" | "NoOne";
export const PRIVACY: JoinPrivacy[] = ["AllUsers", "Followers", "Following", "Friends", "NoOne"];
/** `unlockedUntil` = seconds the PIN stays unlocked. */
export type PinStatus = { isEnabled: boolean; unlockedUntil: number | null };
/** Mirrors `cmd::utils::Overview`: each part is null when its call failed; `error` is the first failure. */
export type Overview = {
  email: { emailAddress: string | null; verified: boolean } | null;
  pin: PinStatus | null;
  privacy: JoinPrivacy | null;
  error: AppError | null;
};
export type NamedUser = { id: number; name: string };
export type PinAction = "unlock" | "lock" | "set" | "remove";

export type Check = "cookie" | "robux" | "limiteds";
type CheckValue = { kind: "cookie"; valid: boolean } | { kind: "robux"; robux: number } | { kind: "limiteds"; count: number; rap: number };
/** Mirrors `ram_core::bulk::CheckResult`. */
type CheckResult = { accountId: number; check: Check; value: CheckValue | null; error: AppError | null };

/** Error text for a utility or bulk failure; Roblox's own message fills `{msg}`. Never holds a cookie. */
export function errorText(e: unknown): string {
  const { code, message } = (e ?? {}) as Partial<AppError>;
  const key = `utils.err.${code}`;
  const msg = message ?? String(e);
  return isKey(key) ? t(key, { msg }) : t("utils.err.other", { msg });
}

// Every command throws its AppError so the dialog can show it next to the action.
export const overview = (accountId: number) => invoke<Overview>("utils_overview", { accountId });
export const changePassword = (accountId: number, current: string, next: string) =>
  invoke<boolean>("utils_change_password", { accountId, current, new: next });
export const changeEmail = (accountId: number, passwordTyped: string, email: string) =>
  invoke<void>("utils_change_email", { accountId, passwordTyped, email });
export const setPrivacy = (accountId: number, value: JoinPrivacy) => invoke<void>("utils_set_privacy", { accountId, value });
export const pin = (accountId: number, action: PinAction, value: string) => invoke<PinStatus>("utils_pin", { accountId, action, pin: value });
export const setDisplayName = (accountId: number, name: string) => invoke<void>("utils_set_display_name", { accountId, name });
export const blocked = (accountId: number) => invoke<NamedUser[]>("utils_blocked", { accountId });
export const block = (accountId: number, user: string, on: boolean) => invoke<void>("utils_block", { accountId, user, block: on });
export const unblockAll = (accountId: number) => invoke<{ unblocked: number; failed: number[] }>("utils_unblock_all", { accountId });
export const signOut = (accountId: number) => invoke<boolean>("utils_sign_out", { accountId });
export const joinGroup = (accountId: number, groupId: number) => invoke<"joined" | "browser">("utils_join_group", { accountId, groupId });
/** Stops a running bulk check or unblock-everyone. */
export const cancelRun = () => invoke<void>("utils_cancel");

/** Latest bulk check outcome per account (memory only; cookie state and Robux also land on the account). */
export type BulkRow = { cookie?: boolean; robux?: number; limiteds?: number; rap?: number; error?: string };

class Bulk {
  running = $state(false);
  done = $state(0);
  total = $state(0);
  rows = new SvelteMap<number, BulkRow>();
}
export const bulk = new Bulk();

function apply(results: CheckResult[]) {
  for (const r of results) {
    const row: BulkRow = { ...bulk.rows.get(r.accountId) };
    const v = r.value;
    if (v?.kind === "cookie") row.cookie = v.valid;
    else if (v?.kind === "robux") row.robux = v.robux;
    else if (v?.kind === "limiteds") [row.limiteds, row.rap] = [v.count, v.rap];
    if (r.error) row.error = errorText(r.error);
    bulk.rows.set(r.accountId, row);
  }
}

let listening = false;

/** Runs the checks over `ids` with live progress; resolves to whether it was cancelled. Throws on failure. */
export async function runBulk(ids: number[], checks: Check[]): Promise<boolean> {
  if (!listening) {
    await listen<{ done: number; total: number; results: CheckResult[] }>("utils://progress", (e) => {
      bulk.done = e.payload.done;
      bulk.total = e.payload.total;
      apply(e.payload.results);
    });
    listening = true;
  }
  for (const id of ids) bulk.rows.delete(id);
  bulk.running = true;
  bulk.done = 0;
  bulk.total = ids.length;
  try {
    const r = await invoke<{ results: CheckResult[]; cancelled: boolean }>("bulk_check", { ids, checks });
    apply(r.results);
    return r.cancelled;
  } finally {
    bulk.running = false;
  }
}

/** Group id from a number or a roblox.com/groups|communities/<id> link. */
export function groupId(raw: string): number | null {
  const m = raw.trim().match(/^(\d+)$|(?:groups|communities)\/(\d+)/);
  const n = Number(m?.[1] ?? m?.[2]);
  return Number.isSafeInteger(n) && n > 0 ? n : null;
}
