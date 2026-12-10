/** Bytes as whole MB, digit-grouped. */
export const mb = (bytes: number) => Math.round(bytes / 1048576).toLocaleString();

/** Bytes as GB with `digits` decimals. */
export const gb = (bytes: number, digits: number) => (bytes / 1073741824).toFixed(digits);

/** Seconds as `h:mm:ss` (or `m:ss` under an hour). */
export function fmtUptime(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const [h, m, r] = [Math.floor(s / 3600), Math.floor((s % 3600) / 60), s % 60];
  const two = (n: number) => String(n).padStart(2, "0");
  return h ? `${h}:${two(m)}:${two(r)}` : `${m}:${two(r)}`;
}
