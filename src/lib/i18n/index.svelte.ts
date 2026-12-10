import vi from "./vi.json";
import en from "./en.json";
import { settings } from "../settings.svelte";

export type Key = keyof typeof vi;

const dicts: Record<"vi" | "en", Record<string, string>> = { vi, en };

/** True when `key` names a string (for keys built at runtime, like error codes). */
export const isKey = (key: string): key is Key => key in vi;

/**
 * `t("feature.key", { n: 3 })`; reactive on the language setting. Missing EN keys fall back to VI.
 * `{n|client|clients}` in a string picks the first word when `n` is 1, else the second (English plurals).
 */
export function t(key: Key, vars?: Record<string, string | number>): string {
  const s = dicts[settings.language][key] ?? vi[key];
  if (!vars) return s;
  return s.replace(/\{(\w+)(?:\|([^|}]*)\|([^}]*))?\}/g, (whole, k: string, one?: string, many?: string) => {
    if (!(k in vars)) return whole;
    return one === undefined ? String(vars[k]) : Number(vars[k]) === 1 ? one : (many ?? "");
  });
}
