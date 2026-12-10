import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, isKey } from "../../lib/i18n/index.svelte";
import { nav } from "../../lib/nav.svelte";
import { registerCommands } from "../../lib/commands.svelte";
import { showError, showInfo } from "../../lib/toast.svelte";
import { accounts, selected, type Account, type AppError } from "../accounts/store.svelte";
import { join } from "../accounts/launch.svelte";

/** Mirrors `ram_core::servers::Server`. */
export type Server = { id: string; playing: number; maxPlayers: number; fps: number | null; ping: number | null };
/** Mirrors `ram_core::servers::Page`; `nextCursor` empty on the last page. */
export type Page<T> = { data: T[]; nextCursor: string };
export type GameCard = { universeId: number; placeId: number; name: string; creator: string; playing: number; icon: string | null };
export type Place = { id: number; name: string };
export type GameDetails = { universeId: number; rootPlaceId: number; name: string; creator: string; playing: number; visits: number };
/** Mirrors `cmd::servers::Universe`. */
export type Universe = { universeId: number; details: GameDetails | null; icon: string | null; places: Place[] };
/** Mirrors `ram_core::finder::Found`. */
export type Found = { status: "inGame"; placeId: number; jobId: string; server: Server | null } | { status: "hidden" } | { status: "notInGame" };
export type OutfitCard = { id: number; name: string; thumb: string | null };
export type Tab = "servers" | "games" | "finder" | "universe" | "outfits";

/** Backend event (`cmd::servers` PROGRESS). */
const PROGRESS = "servers://progress";
const local = !isTauri();

class ServersUi {
  tab: Tab = $state("servers");
  /** PlaceId of the Servers tab, set from Games/Universe "Open in Servers". */
  place = $state("");
  /** Bumped to move focus to the open tab's main field (Ctrl+K commands). */
  focus = $state(0);
  scan: { page: number; pages: number } | null = $state(null);
}
export const ui = new ServersUi();

/** Error text in the UI language: `servers.err.*`, then the launch codes shared with joining, then Roblox's message. */
export function serverError(e: unknown): string {
  const err = e as AppError;
  for (const key of [`servers.err.${err?.code}`, `launch.err.${err?.code}`]) if (isKey(key)) return t(key);
  return err?.message ?? String(e);
}

/** Calls a backend command; throws the backend error. In a plain browser it throws `offline`. */
export function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (local) return Promise.reject({ code: "offline", message: "offline" } satisfies AppError);
  return invoke<T>(cmd, args);
}

/** The account that region lookups and the player finder ask as: the first selected valid account, else the first valid one. */
export function lookupAccount(): Account | undefined {
  const valid = accounts.list.filter((a) => a.valid);
  return valid.find((a) => selected.has(a.userId)) ?? valid[0];
}

/** Ids of the selected accounts, in table order. */
export const selectedIds = () => accounts.list.filter((a) => selected.has(a.userId)).map((a) => a.userId);

/** Joins JobId `job` of `place` with the selected accounts (the normal launch queue). */
export async function joinServer(place: number, job: string) {
  const ids = selectedIds();
  if (!ids.length) return;
  if ((await join(ids, { place: String(place), job, vip: "", follow: "" })).ok) showInfo("servers.joining", { n: ids.length });
}

export async function copyJob(job: string) {
  try {
    await navigator.clipboard.writeText(job);
    showInfo("servers.copied");
  } catch (e) {
    showError("accounts.actionFailed", e);
  }
}

/** Opens a tab of the Servers page, optionally on a place. */
export function openServers(tab: Tab, place?: number) {
  if (place != null) ui.place = String(place);
  ui.tab = tab;
  nav.route = "servers";
  ui.focus++;
}

export async function cancelScan() {
  await call("servers_cancel").catch(() => {});
}

/** Follows scan progress and registers the Servers commands (they work from any page). */
export async function loadServers() {
  registerCommands([
    { id: "servers.list", group: "goto", icon: "server", label: () => t("cmd.serversOf"), run: () => openServers("servers") },
    { id: "servers.finder", group: "goto", icon: "search", label: () => t("cmd.findPlayer"), run: () => openServers("finder") },
    { id: "servers.games", group: "goto", icon: "globe", label: () => t("cmd.findGame"), run: () => openServers("games") },
  ]);
  if (local) return;
  await listen<{ page: number; pages: number }>(PROGRESS, ({ payload }) => {
    ui.scan = payload;
  });
}
