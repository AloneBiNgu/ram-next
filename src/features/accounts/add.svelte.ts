import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { showError, showInfo } from "../../lib/toast.svelte";
import { loginOpen } from "./store.svelte";

// Mirrors `ram_core::roblox::cookie` (upstream regex) for the live count; the backend does the real extraction.
const COOKIE_RE = /_\|WARNING:-DO-NOT-SHARE-THIS\.--Sharing-this-will-allow-someone-to-log-in-as-you-and-to-steal-your-ROBUX-and-items\.\|\w+/g;

/** Distinct cookies in `text`. */
export const cookieCount = (text: string) => new Set(text.match(COOKIE_RE)).size;

export type Credential = { username: string; password: string };

/** `user:pass` per line (password may contain `:`); lines without both parts are skipped. */
export function parseUserPass(text: string): Credential[] {
  return text
    .split(/\r?\n/)
    .map((line) => {
      const i = line.indexOf(":");
      return i > 0 ? { username: line.slice(0, i).trim(), password: line.slice(i + 1) } : null;
    })
    .filter((c): c is Credential => !!c && !!c.username && !!c.password);
}

/** Bulk user:pass login: one prefilled login window at a time, the next opens when the previous closes. */
class Bulk {
  queue: Credential[] = $state.raw([]);
  index = $state(0);
  added = $state(0);
  label = "";
}
export const bulk = new Bulk();

async function openNext() {
  if (bulk.index >= bulk.queue.length) {
    if (bulk.queue.length) showInfo("add.bulkDone", { added: bulk.added, n: bulk.queue.length });
    stopBulk();
    return;
  }
  bulk.label = (await loginOpen(null, bulk.queue[bulk.index])) ?? "";
  if (!bulk.label) stopBulk(); // window could not open; the error toast is already up
}

export function startBulk(list: Credential[]) {
  bulk.queue = list;
  bulk.index = 0;
  bulk.added = 0;
  openNext();
}

/** Stops after the open window; that window stays for the user to finish or close. */
export function stopBulk() {
  bulk.queue = [];
  bulk.index = 0;
  bulk.label = "";
}

if (isTauri()) {
  listen<{ label: string; username: string; added: boolean }>("login://added", (e) => {
    if (e.payload.label === bulk.label) bulk.added++;
    showInfo(e.payload.added ? "add.loginAdded" : "add.loginUpdated", { name: e.payload.username });
  });
  listen("login://failed", (e) => showError("add.loginFailed", e.payload));
  listen<{ label: string }>("login://closed", (e) => {
    if (bulk.label && e.payload.label === bulk.label) {
      bulk.index++;
      openNext();
    }
  });
}
