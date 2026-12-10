import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AppError } from "../accounts/store.svelte";

/** Mirrors `ram_core::procs::scan::ClientInfo`. */
export type ClientState = "starting" | "running" | "minimized" | "hidden" | "notResponding";
export type Client = {
  pid: number;
  accountId: number | null;
  btid: string | null;
  /** Share of the whole machine, 0–100. */
  cpuPct: number;
  ramBytes: number;
  title: string;
  /** Unix seconds. */
  startedAt: number;
  state: ClientState;
};
/** Mirrors `ram_core::procs::control`. */
export type Priority = "idle" | "belowNormal" | "normal" | "aboveNormal" | "high";
export const PRIORITIES: Priority[] = ["idle", "belowNormal", "normal", "aboveNormal", "high"];
export type WindowCmd = "minimize" | "hide" | "show";
export type Control = { kind: "priority"; priority: Priority } | { kind: "affinity"; mask: number } | { kind: "window"; cmd: WindowCmd } | { kind: "trim" } | { kind: "close" };
/** Mirrors `ram_core::procs::rules::Rules`. */
export type Rules = { priority: Priority | null; affinity: number | null; autoMinimize: boolean; autoTrim: boolean; maxFps: number | null };
/** Mirrors `ram_core::procs::watcher::Reason`. */
export type Reason = { rule: "homeMenu" } | { rule: "noConnection"; secs: number } | { rule: "lowMemory"; mb: number } | { rule: "windowTitle"; title: string };
export type WatcherEntry = { at: number; pid: number; accountId: number | null; reason: Reason };
/** Mirrors `cmd::procs::WatcherStatus`. */
export type WatcherStatus = { enabled: boolean; since: number | null; recent: WatcherEntry[]; cpus: number };
export type Failure = { pid: number; error: AppError };

const local = !isTauri();
/** Watcher actions kept in the panel (the backend keeps as many). */
const RECENT_MAX = 50;

class Procs {
  list: Client[] = $state.raw([]);
  status: WatcherStatus = $state.raw({ enabled: false, since: null, recent: [], cpus: navigator.hardwareConcurrency || 1 });
  /** Mirrors `cmd::procs::Summary`: every scan while the window is open (status bar). */
  summary = $state.raw({ clients: 0, ramBytes: 0 });
}
export const procs = new Procs();

/** Follows `procs://summary` for the status bar. */
export async function loadSummary() {
  if (!local) await listen<Procs["summary"]>("procs://summary", (e) => (procs.summary = e.payload));
}

/**
 * The Processes page is on screen: the backend sends `procs://tick` while it is. Resolves to the function that
 * stops the ticks (call it when the page goes away).
 */
export async function watchList(): Promise<() => void> {
  if (local) return () => {};
  const stops = await Promise.all([
    listen<Client[]>("procs://tick", (e) => (procs.list = e.payload)),
    listen<WatcherEntry>("watcher://action", (e) => (procs.status = { ...procs.status, recent: [e.payload, ...procs.status.recent].slice(0, RECENT_MAX) })),
  ]);
  await invoke("procs_visible", { visible: true });
  [procs.list, procs.status] = await Promise.all([invoke<Client[]>("procs_list"), invoke<WatcherStatus>("watcher_status")]);
  return () => {
    for (const s of stops) s();
    invoke("procs_visible", { visible: false }).catch(() => {});
  };
}

/** Throws the backend error; resolves to the pids that failed (each with its error). */
export const control = (pids: number[], c: Control) => invoke<Failure[]>("procs_control", { pids, control: c });
export const rulesGet = (accountId: number) => invoke<Rules>("procs_rules_get", { accountId });
export const rulesSet = (ids: number[], rules: Rules) => invoke<void>("procs_rules_set", { ids, rules });

export async function setWatcher(on: boolean) {
  if (!local) procs.status = await invoke<WatcherStatus>(on ? "watcher_start" : "watcher_stop");
}

/** Status (and CPU count) for the rules dialog when the Processes page was never opened. */
export async function loadStatus() {
  if (!local) procs.status = await invoke<WatcherStatus>("watcher_status");
}

/** Affinity mask with every CPU of the machine. */
export const allCpus = (n: number) => (n >= 53 ? Number.MAX_SAFE_INTEGER : 2 ** n - 1);
