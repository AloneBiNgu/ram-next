// shortcut: canon-v2 mock rows for plain `npm run dev` (no Tauri backend); the app itself reads the store.
import type { Account } from "./store.svelte";

/** Mirrors `ram_core::account::group_rank` for the offline fixture: "1 Main" ranks 1, shows "Main". */
export function groupInfo(group: string) {
  const m = /^(\d{1,3})\s?/.exec(group);
  return m ? { groupRank: Number(m[1]), groupTitle: group.slice(m[0].length) } : { groupRank: 4294967295, groupTitle: group };
}

const minutesAgo = (m: number) => new Date(Date.now() - m * 60_000).toISOString();

const rows: [number, string, string, string, number | null][] = [
  [1290384712, "kemsuadau", "Alt cũ", "1 Main", 31 * 1440],
  [2213450981, "MinhTrader", "Trade", "1 Main", 180],
  [873120455, "ShadowKoi_VN", "Main chính", "1 Main", 0],
  [4182930551, "FarmBF_01", "Sea 3 · Leopard", "2 Farm Blox Fruits", 3],
  [4182930552, "FarmBF_02", "Sea 2", "2 Farm Blox Fruits", 3],
  [4182930553, "FarmBF_03", "Raid", "2 Farm Blox Fruits", 25],
  [4182930554, "FarmBF_04", "Sea 2", "2 Farm Blox Fruits", 3],
  [4182930555, "FarmBF_05", "Mastery", "2 Farm Blox Fruits", 60],
  [4182930556, "FarmBF_06", "Mastery", "2 Farm Blox Fruits", 60],
  [4182930557, "FarmBF_07", "Sea 1", "2 Farm Blox Fruits", null],
  [4182930558, "FarmBF_08", "Fruit sniper", "2 Farm Blox Fruits", 45],
  [5520113001, "Bank_Gems", "Kho phụ", "3 Bank", 400],
  [5520113002, "BankVault_A", "Gems", "3 Bank", 400],
  [5520113003, "BankVault_B", "Fruits", "3 Bank", 22 * 1440],
];

export const fixtureAccounts: Account[] = rows.map(([userId, username, alias, group, last], order) => ({
  userId,
  username,
  displayName: null,
  alias,
  description: "",
  group,
  ...groupInfo(group),
  fields: {},
  lastUse: last == null ? null : minutesAgo(last),
  valid: userId !== 1290384712,
  robux: null,
  order,
  hasPassword: false,
}));

/** Shell-wide figures the status bar and nav show until S6/S7 provide live ones. */
export const fixtureStats = { clients: 13, ramGb: 18.9, automations: 2 };
