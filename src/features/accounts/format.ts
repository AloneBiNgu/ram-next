import { t } from "../../lib/i18n/index.svelte";

/** Upstream aging alert: an account unused for more than 20 days gets a dot. */
export const AGING_DAYS = 20;

export function minutesAgo(m: number): string {
  if (m < 1) return t("time.now");
  if (m < 60) return t("time.minutes", { n: m });
  if (m < 1440) return t("time.hours", { n: Math.floor(m / 60) });
  return t("time.days", { n: Math.floor(m / 1440) });
}

/** Whole minutes since an ISO time; null when never. */
export const minutesSince = (iso: string | null) => (iso ? Math.max(0, Math.floor((Date.now() - Date.parse(iso)) / 60_000)) : null);

/** Identity swatch token (`--swatch-0..9` in tokens.css); a name or id always maps to the same one. */
const SWATCH_COUNT = 10;
export function swatch(key: string | number): string {
  let h = 0;
  for (const c of String(key)) h = (h * 31 + c.charCodeAt(0)) | 0;
  return `var(--swatch-${Math.abs(h) % SWATCH_COUNT})`;
}
