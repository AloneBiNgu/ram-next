import { untrack } from "svelte";
import type { IconName } from "./ui/Icon.svelte";

export const GROUPS = ["selection", "accounts", "goto", "app"] as const;
export type CommandGroup = (typeof GROUPS)[number];

export type Command = {
  id: string;
  group: CommandGroup;
  icon: IconName;
  /** Label is a function so it follows the current language. */
  label: () => string;
  /** Combo (`["Ctrl", "Shift", "S"]`), one key (`["M"]`) or a two-key chord without modifiers (`["G", "D"]`). */
  keys?: string[];
  /** Right-aligned text instead of key caps (e.g. "Cần xác nhận"). */
  hint?: () => string;
  /** Shows a ▸ after the keys: the command opens a submenu or picker. */
  submenu?: boolean;
  disabled?: () => boolean;
  /** Omitted until the owning slice wires it; the command then shows disabled. */
  run?: () => void;
};

/** Optional palette header chip, set by the page that owns the selection. */
export type PaletteContext = { label: string; avatars: { name: string; color: string }[] };

class Registry {
  // Raw: commands are compared by identity on unregister, so they must not be proxied.
  list: Command[] = $state.raw([]);
}
export const registry = new Registry();
export const palette: { open: boolean; context: PaletteContext | null } = $state({ open: false, context: null });

/** Features call this on mount (usually inside `$effect`) and the returned function on destroy. */
export function registerCommands(list: Command[]): () => void {
  // Untracked so a registering effect does not re-run whenever another feature registers.
  registry.list = untrack(() => [...registry.list, ...list]);
  return () => (registry.list = registry.list.filter((x) => !list.includes(x)));
}

const MODIFIERS: Record<string, true> = { Ctrl: true, Shift: true, Alt: true };
const CHORD_MS = 1000;
let pending: { key: string; at: number } | null = null;

function isTyping(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  return !!el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable);
}

const isChord = (k: string[]) => k.length === 2 && !k.some((x) => MODIFIERS[x]);

/** Finds the enabled command whose `keys` match this keydown. Bindings without Ctrl/Alt never fire while typing. */
export function matchShortcut(e: KeyboardEvent, list: Command[]): Command | undefined {
  if (e.repeat) return;
  const key = e.key.length === 1 ? e.key.toUpperCase() : e.key;
  const mods = [e.ctrlKey && "Ctrl", e.shiftKey && "Shift", e.altKey && "Alt"].filter(Boolean) as string[];
  if (isTyping(e.target) && !e.ctrlKey && !e.altKey) {
    pending = null;
    return;
  }
  const prev = pending && e.timeStamp - pending.at < CHORD_MS ? pending.key : null;
  pending = null;
  const live = list.filter((c) => c.keys && c.run && !c.disabled?.()) as (Command & { keys: string[] })[];
  if (mods.length === 0 && prev) {
    const chord = live.find((c) => isChord(c.keys) && c.keys[0] === prev && c.keys[1] === key);
    if (chord) return chord;
  }
  // A chord prefix (G of G D) only arms the chord; it never fires a one-key binding.
  if (mods.length === 0 && live.some((c) => isChord(c.keys) && c.keys[0] === key)) {
    pending = { key, at: e.timeStamp };
    return;
  }
  return live.find((c) => !isChord(c.keys) && c.keys.at(-1) === key && c.keys.slice(0, -1).join("+") === mods.join("+"));
}
