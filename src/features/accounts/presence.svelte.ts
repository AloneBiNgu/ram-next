import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { SvelteMap } from "svelte/reactivity";
import type { AppError } from "./store.svelte";
import type { AccountState } from "../../lib/ui/StateGlyph.svelte";

/** Mirrors `ram_core::presence::Presence`: 0 offline, 1 online, 2 in game, 3 in Studio. */
export type Presence = { userId: number; userPresenceType: 0 | 1 | 2 | 3; lastLocation: string | null; placeId: number | null; gameId: string | null };
/** Mirrors `cmd::procs::PresenceTick`. */
type Tick = { at: number; presences: Presence[]; error: AppError | null };

class PresenceState {
  byId = new SvelteMap<number, Presence>();
  /** Last read (unix s); 0 = none yet. */
  at = $state(0);
  error: AppError | null = $state.raw(null);
}
export const presence = new PresenceState();

/** `userPresenceType` of a player in a game. */
export const IN_GAME = 2;

/** Glyph and i18n key per presence type. */
export const PRESENCE: Record<Presence["userPresenceType"], { glyph: AccountState; key: "presence.offline" | "presence.online" | "presence.inGame" | "presence.studio" }> = {
  0: { glyph: "idle", key: "presence.offline" },
  1: { glyph: "online", key: "presence.online" },
  2: { glyph: "playing", key: "presence.inGame" },
  3: { glyph: "studio", key: "presence.studio" },
};

function apply(t: Tick) {
  presence.error = t.error;
  if (t.error) return; // keep the last good read on screen; the error is shown next to it
  presence.byId.clear();
  for (const p of t.presences) presence.byId.set(p.userId, p);
  presence.at = t.at;
}

/** Follows `presence://tick` and shows the last read. */
export async function loadPresence() {
  if (!isTauri()) return;
  await listen<Tick>("presence://tick", (e) => apply(e.payload));
  const last = await invoke<Tick | null>("presence_last");
  if (last) apply(last);
}

/** Reads presence now (turned on, or asked from Ctrl+K). */
export async function refreshPresence() {
  if (isTauri()) apply(await invoke<Tick>("presence_refresh"));
}
