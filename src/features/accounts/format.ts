import { t } from "../../lib/i18n/index.svelte";
import type { Account } from "./fixture";

export function minutesAgo(m: number): string {
  if (m < 1) return t("time.now");
  if (m < 60) return t("time.minutes", { n: m });
  if (m < 1440) return t("time.hours", { n: Math.floor(m / 60) });
  return t("time.days", { n: Math.floor(m / 1440) });
}

export const ago = (a: Account) => (a.state === "launching" ? t("time.launching") : minutesAgo(a.lastUsedMin));

export const duration = (m: number) => t("time.duration", { h: Math.floor(m / 60), m: m % 60 });

/** "9f3c1a7e-52b0-4d…e81": long ids keep their recognisable ends. */
export const midTrim = (s: string, head = 16, tail = 3) => (s.length > head + tail + 1 ? `${s.slice(0, head)}…${s.slice(-tail)}` : s);
