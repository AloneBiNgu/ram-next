import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AppError } from "../accounts/store.svelte";
import type { GroupSchedule } from "../../lib/settings.svelte";

/** Mirrors `ram_core::nexus::server::ClientRow`. */
export type ClientRow = {
  userId: number;
  username: string;
  autoExecute: string;
  placeId: number;
  jobId: string;
  relaunchDelay: number;
  autoRelaunch: boolean;
  isChecked: boolean;
  online: boolean;
  canReceive: boolean;
  /** Unix ms of the last ping (or relaunch). */
  lastPing: number;
  inGameJobId: string;
};
/** Mirrors `ram_core::nexus::server::LogLine`. */
export type LogLine = { at: number; userId: number; text: string };
/** Mirrors `ram_core::nexus::Element`: upstream sizes in px, margin = left, top, right, bottom. */
export type Element = {
  kind: "button" | "textBox" | "label" | "numeric" | "newLine";
  name: string;
  content: string;
  size: [number, number];
  margin: [number, number, number, number];
  decimals: number;
  increment: number;
};
/** Mirrors `cmd::automation::NexusStatus`. */
export type NexusStatus = { listening: string | null; error: AppError | null; online: number };
/** Mirrors `cmd::automation::Command`. */
export type Command =
  | { kind: "execute"; lua: string }
  | { kind: "teleport"; place: number; job: string | null }
  | { kind: "rejoin" }
  | { kind: "mute" }
  | { kind: "unmute" }
  | { kind: "performance"; fps: number | null }
  | { kind: "raw"; text: string };
export type NexusPatch = Partial<Pick<ClientRow, "autoExecute" | "placeId" | "jobId" | "relaunchDelay" | "autoRelaunch" | "isChecked">>;

export type Reason = "stopped" | "full" | "noCandidate" | "spacing" | "cap" | "rateLimited";
/** Mirrors `ram_core::nexus::scheduler::Action`. */
export type Action =
  | { kind: "launch"; group: string; id: number }
  | { kind: "close"; group: string; id: number }
  | { kind: "wait"; group: string; reason: Reason; next: number | null; until: number | null };
/** Mirrors `cmd::automation::GroupStatus` / `SchedulerStatus`. */
export type GroupStatus = { group: string; on: boolean; active: number; size: number; actions: Action[]; error: AppError | null };
export type SchedulerStatus = { at: number; pausedUntil: number; groups: GroupStatus[]; fakeLaunch: boolean };

const local = !isTauri();
/** Lines the page keeps per account (the backend keeps as many). */
const LOG_KEEP = 500;

class Automation {
  status: NexusStatus = $state.raw({ listening: null, error: null, online: 0 });
  rows: ClientRow[] = $state.raw([]);
  elements: Element[] = $state.raw([]);
  /** Script output by account id, oldest first. */
  logs: Record<number, LogLine[]> = $state({});
  scheduler: SchedulerStatus = $state.raw({ at: 0, pausedUntil: 0, groups: [], fakeLaunch: false });
}
export const automation = new Automation();

const call = <T>(cmd: string, args: Record<string, unknown> = {}) => invoke<T>(cmd, args);

/** Status (status bar), rows and elements, kept live by the `nexus://` and `scheduler://` events. */
export async function loadAutomation() {
  if (local) return;
  await Promise.all([
    listen<NexusStatus>("nexus://status", (e) => (automation.status = e.payload)),
    listen<ClientRow[]>("nexus://clients", (e) => {
      automation.rows = e.payload;
      automation.status = { ...automation.status, online: e.payload.filter((r) => r.online).length };
    }),
    listen<Element[]>("nexus://elements", (e) => (automation.elements = e.payload)),
    listen<LogLine>("nexus://log", (e) => {
      const l = e.payload;
      automation.logs[l.userId] = [...(automation.logs[l.userId] ?? []), l].slice(-LOG_KEEP);
    }),
    listen<SchedulerStatus>("scheduler://status", (e) => (automation.scheduler = e.payload)),
  ]);
  [automation.status, automation.rows, automation.elements] = await Promise.all([
    call<NexusStatus>("nexus_status"),
    call<ClientRow[]>("nexus_accounts"),
    call<Element[]>("nexus_elements"),
  ]);
}

export async function setNexus(on: boolean) {
  if (!local) automation.status = await call<NexusStatus>(on ? "nexus_start" : "nexus_stop");
}

/** Re-reads the rows: pings are not pushed (one a second per client), so the list polls for fresh ping times. */
export async function refreshRows() {
  if (!local) automation.rows = await call<ClientRow[]>("nexus_accounts");
}

export async function loadLogs(id: number) {
  if (!local) automation.logs[id] = await call<LogLine[]>("nexus_logs", { id });
}

export async function clearLogs(id: number) {
  if (!local) await call("nexus_clear_logs", { id });
  automation.logs[id] = [];
}

export const addAccounts = (ids: number[]) => (local ? Promise.resolve(0) : call<number>("nexus_add", { ids }));
export const removeAccounts = (ids: number[]) => (local ? Promise.resolve() : call<void>("nexus_remove", { ids }));
export const editAccounts = (ids: number[], patch: NexusPatch) => (local ? Promise.resolve() : call<void>("nexus_edit", { ids, patch }));
/** `ids` null = the ticked accounts. Returns how many connected clients got it. */
export const send = (ids: number[] | null, command: Command) => (local ? Promise.resolve(0) : call<number>("nexus_send", { ids, command }));
export const click = (name: string) => (local ? Promise.resolve(0) : call<number>("nexus_click", { name }));
export const setText = (name: string, text: string) => (local ? Promise.resolve() : call<void>("nexus_set_text", { name, text }));
export const clearElements = () => (local ? Promise.resolve() : call<void>("nexus_clear_elements"));
export const importUpstream = () => (local ? Promise.resolve(null) : call<number | null>("nexus_import"));

async function sched(cmd: string, args: Record<string, unknown> = {}) {
  if (!local) automation.scheduler = await call<SchedulerStatus>(cmd, args);
}
export const loadScheduler = () => sched("scheduler_status");
export const saveSchedule = (schedule: GroupSchedule) => sched("scheduler_save", { schedule });
export const removeSchedule = (group: string) => sched("scheduler_remove", { group });
export const startSchedule = (group: string) => sched("scheduler_start", { group });
export const stopSchedule = (group: string, close: boolean) => sched("scheduler_stop", { group, close });
