import { isKey, t } from "./i18n/index.svelte";

/**
 * Text for a backend error (`{code, message}`) in the UI language: the first `<prefix>.err.<code>` string, else the
 * first `<prefix>.err.other`, else the backend's message. Roblox's own message fills `{msg}`. Never holds a cookie.
 */
export function errorText(e: unknown, ...prefixes: string[]): string {
  const { code, message } = (e ?? {}) as { code?: string; message?: string };
  const msg = message ?? String(e);
  const key = prefixes.map((p) => `${p}.err.${code}`).find(isKey) ?? prefixes.map((p) => `${p}.err.other`).find(isKey);
  return key ? t(key, { msg }) : msg;
}
