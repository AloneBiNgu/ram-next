import type { Key } from "./i18n/index.svelte";

export type ToastMessage = { key: Key; vars?: Record<string, string | number> };

/** One error toast at a time; the newest replaces the previous one. Rendered by `ui/Toast.svelte`. */
export const toast: { message: ToastMessage | null } = $state({ message: null });

export function showError(key: Key, error: unknown) {
  const msg = (error as { message?: string } | null)?.message ?? String(error);
  toast.message = { key, vars: { msg } };
}
