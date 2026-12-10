import type { Key } from "./i18n/index.svelte";

export type ToastMessage = { key: Key; vars?: Record<string, string | number>; undo?: () => void; info?: boolean };

const UNDO_MS = 5000;

/** One toast at a time; the newest replaces the previous one. Rendered by `ui/Toast.svelte`. */
export const toast: { message: ToastMessage | null } = $state({ message: null });
let shown = 0; // bumps per toast so an old timer never closes a newer one

export function showError(key: Key, error: unknown) {
  const msg = (error as { message?: string } | null)?.message ?? String(error);
  shown++;
  toast.message = { key, vars: { msg } };
}

function timed(message: ToastMessage) {
  const mine = ++shown;
  toast.message = message;
  setTimeout(() => {
    if (shown === mine) toast.message = null;
  }, UNDO_MS);
}

/** Info toast with an Undo button that disappears after 5 s. */
export function showUndo(key: Key, vars: Record<string, string | number>, undo: () => void) {
  timed({ key, vars, undo });
}

/** Plain info toast (an action finished) that disappears after 5 s. */
export function showInfo(key: Key, vars?: Record<string, string | number>) {
  timed({ key, vars, info: true });
}
