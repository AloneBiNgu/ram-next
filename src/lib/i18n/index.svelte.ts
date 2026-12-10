import vi from "./vi.json";
import en from "./en.json";
import { settings } from "../settings.svelte";

export type Key = keyof typeof vi;

const dicts: Record<"vi" | "en", Record<string, string>> = { vi, en };

/** `t("feature.key", { n: 3 })`; reactive on the language setting. Missing EN keys fall back to VI. */
export function t(key: Key, vars?: Record<string, string | number>): string {
  const s = dicts[settings.language][key] ?? vi[key];
  return vars ? s.replace(/\{(\w+)\}/g, (_, k: string) => String(vars[k] ?? `{${k}}`)) : s;
}
