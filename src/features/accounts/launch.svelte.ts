import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { showError, showInfo } from "../../lib/toast.svelte";
import { t, isKey, type Key } from "../../lib/i18n/index.svelte";
import type { AppError } from "./store.svelte";

/** Mirrors `ram_core::launch::games::Game`; `name` is empty when Roblox did not tell. */
export type Game = { placeId: number; name: string };
export type GameInfo = Game & { icon: string | null };
/** Mirrors `ram_core::launch::vip::JoinInput`: the Join panel fields as typed. */
export type JoinInput = { place: string; job: string; vip: string; follow: string };
export type Step = "queued" | "ticket" | "launching" | "done" | "error" | "cancelled";
type Progress = { id: number; step: Step; error: AppError | null };

/** Backend events (`cmd::launch` PROGRESS / RECENT / WARNING). */
const PROGRESS = "launch://progress";
const RECENT = "games://recent";
const WARNING = "launch://warning";

const local = !isTauri();
const ACTIVE: Record<Step, boolean> = { queued: true, ticket: true, launching: true, done: false, error: false, cancelled: false };

class Launch {
  /** Last batch, by account id, in queue order. */
  progress: Record<number, { step: Step; error: AppError | null }> = $state({});
  recent: Game[] = $state.raw([]);
  favorites: Game[] = $state.raw([]);
  get running() {
    return Object.values(this.progress).some((p) => ACTIVE[p.step]);
  }
}
export const launch = new Launch();

/** Error text for a backend error code, in the UI language; unknown codes show the backend's message. */
export function errorText(e: AppError): string {
  const key = `launch.err.${e.code}`;
  return isKey(key) ? t(key) : e.message;
}

/** Display name of a game; Roblox did not always tell. */
export const gameName = (g: Game) => g.name || t("join.placeFallback", { id: g.placeId });

/** Loads the game lists and follows launch progress. */
export async function loadLaunch() {
  if (local) return;
  await listen<Progress>(PROGRESS, ({ payload: p }) => {
    if (p.step === "queued" && !launch.running) launch.progress = {};
    launch.progress[p.id] = { step: p.step, error: p.error };
  });
  await listen(RECENT, async () => (launch.recent = await invoke<Game[]>("games_recent")));
  await listen<AppError>(WARNING, ({ payload }) => showError("launch.warning", { message: errorText(payload) }));
  [launch.recent, launch.favorites] = await Promise.all([invoke<Game[]>("games_recent"), invoke<Game[]>("games_favorites")]);
}

/** Runs a command; failures show a toast. Resolves `ok: false` on failure (and in a plain browser). */
async function run<T>(cmd: string, args: Record<string, unknown>, errKey: Key = "join.failed"): Promise<{ ok: boolean; value?: T }> {
  if (local) return { ok: false };
  try {
    return { ok: true, value: await invoke<T>(cmd, args) };
  } catch (e) {
    showError(errKey, { message: errorText(e as AppError) });
    return { ok: false };
  }
}

export const join = (ids: number[], target: JoinInput) => run("launch_join", { ids, target });
export const cancelJoin = () => run("launch_cancel", {});

export async function saveTarget(ids: number[], place: string, job: string) {
  if ((await run("launch_save_target", { ids, place, job }, "accounts.actionFailed")).ok) showInfo("join.saved", { n: ids.length });
}

export async function copyLink(id: number, target: JoinInput) {
  if ((await run("launch_copy_link", { id, target })).ok) showInfo("join.copied");
}

/** Name and icon of a place; `null` when Roblox does not know it. */
export async function gameInfo(placeId: number): Promise<GameInfo | null> {
  if (local) return null;
  return invoke<GameInfo>("games_info", { placeId }).catch(() => null);
}

export async function toggleFavorite(game: Game) {
  const on = launch.favorites.some((g) => g.placeId === game.placeId);
  const r = await run<Game[]>(on ? "games_favorite_remove" : "games_favorite_add", on ? { placeId: game.placeId } : { game }, "accounts.actionFailed");
  if (r.value) launch.favorites = r.value;
}
