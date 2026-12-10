// shortcut: canon-v2 mock data so the shell can be compared to the mock; S1 replaces it with the store.
import type { AccountState } from "../../lib/ui/StateGlyph.svelte";

export type Group = { name: string; color: string };

export type Account = {
  userId: number;
  name: string;
  alias: string;
  group: string;
  state: AccountState;
  game: string | null;
  placeId: number | null;
  jobId: string | null;
  cpu: number | null;
  ramMb: number | null;
  ramLimitMb: number;
  fpsCap: number;
  /** Minutes since last use; 0 = in game now. */
  lastUsedMin: number;
  sessionMin: number | null;
  cookieCheckedMin: number;
  color: string;
};

export const groups: Group[] = [
  { name: "Main", color: "#c9a27e" },
  { name: "Farm Blox Fruits", color: "#8fb39a" },
  { name: "Bank", color: "#9fa6c9" },
];

const BF = { game: "Blox Fruits", placeId: 2753915549 };
const base = { ramLimitMb: 2048, fpsCap: 30, lastUsedMin: 0, cookieCheckedMin: 4 };
const job = (n: number) => `9f3c1a7e-52b0-4d6a-8c1e-7b2d40f1${String(n).padStart(4, "0")}`;

export const accounts: Account[] = [
  { ...base, userId: 1290384712, name: "kemsuadau", alias: "Alt cũ", group: "Main", state: "expired", game: null, placeId: null, jobId: null, cpu: null, ramMb: null, lastUsedMin: 12 * 1440, sessionMin: null, cookieCheckedMin: 9, color: "#bfa596" },
  { ...base, userId: 2213450981, name: "MinhTrader", alias: "Trade", group: "Main", state: "idle", game: null, placeId: null, jobId: null, cpu: null, ramMb: null, lastUsedMin: 180, sessionMin: null, color: "#d4b48c" },
  { ...base, ...BF, userId: 873120455, name: "ShadowKoi_VN", alias: "Main chính", group: "Main", state: "playing", jobId: job(1), cpu: 6.1, ramMb: 1462, sessionMin: 312, color: "#c9a27e" },
  { ...base, ...BF, userId: 4182930551, name: "FarmBF_01", alias: "Sea 3 · Leopard", group: "Farm Blox Fruits", state: "playing", jobId: "9f3c1a7e-52b0-4d6a-8c1e-7b2d40f19e81", cpu: 7.4, ramMb: 1534, sessionMin: 134, color: "#8fb39a" },
  { ...base, ...BF, userId: 4182930552, name: "FarmBF_02", alias: "Sea 2", group: "Farm Blox Fruits", state: "playing", jobId: job(2), cpu: 6.8, ramMb: 1498, sessionMin: 134, color: "#b7c48f" },
  { ...base, ...BF, userId: 4182930553, name: "FarmBF_03", alias: "Raid", group: "Farm Blox Fruits", state: "playing", jobId: job(3), cpu: 18.2, ramMb: 3240, sessionMin: 98, color: "#a3bf9b" },
  { ...base, ...BF, userId: 4182930554, name: "FarmBF_04", alias: "Sea 2", group: "Farm Blox Fruits", state: "playing", jobId: job(4), cpu: 7.1, ramMb: 1571, sessionMin: 134, color: "#8fc0b8" },
  { ...base, ...BF, userId: 4182930555, name: "FarmBF_05", alias: "Mastery", group: "Farm Blox Fruits", state: "playing", jobId: job(5), cpu: 5.9, ramMb: 1420, sessionMin: 61, color: "#9db58a" },
  { ...base, ...BF, userId: 4182930556, name: "FarmBF_06", alias: "Mastery", group: "Farm Blox Fruits", state: "playing", jobId: job(6), cpu: 8.3, ramMb: 1603, sessionMin: 61, color: "#86b0a3" },
  { ...base, ...BF, userId: 4182930557, name: "FarmBF_07", alias: "Sea 1", group: "Farm Blox Fruits", state: "launching", jobId: null, cpu: 22.5, ramMb: 420, sessionMin: null, color: "#a9c2a0" },
  { ...base, ...BF, userId: 4182930558, name: "FarmBF_08", alias: "Fruit sniper", group: "Farm Blox Fruits", state: "playing", jobId: job(8), cpu: 6.4, ramMb: 1489, sessionMin: 45, color: "#9cbf8c" },
  { ...base, ...BF, userId: 5520113001, name: "Bank_Gems", alias: "Kho phụ", group: "Bank", state: "playing", jobId: job(9), cpu: 5.0, ramMb: 1545, sessionMin: 400, color: "#93a9c4" },
  { ...base, userId: 5520113002, name: "BankVault_A", alias: "Gems", group: "Bank", state: "playing", game: "Pet Simulator 99", placeId: 8737899170, jobId: job(10), cpu: 4.2, ramMb: 1547, sessionMin: 400, color: "#9fa6c9" },
  { ...base, ...BF, userId: 5520113003, name: "BankVault_B", alias: "Fruits", group: "Bank", state: "playing", jobId: job(11), cpu: 4.8, ramMb: 1512, sessionMin: 400, color: "#b0a9cf" },
];

/** Shell-wide figures the status bar and nav show until S6/S7 provide live ones. */
export const fixtureStats = {
  clients: accounts.filter((a) => a.ramMb != null).length,
  ramGb: accounts.reduce((s, a) => s + (a.ramMb ?? 0), 0) / 1024,
  automations: 2,
};
