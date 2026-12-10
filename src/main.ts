import "./lib/ui/tokens.css";
import "./app.css";
import { mount } from "svelte";
import App from "./App.svelte";
import { loadSettings } from "./lib/settings.svelte";
import { showError } from "./lib/toast.svelte";
import { loadAccounts } from "./features/accounts/store.svelte";
import { loadLaunch } from "./features/accounts/launch.svelte";
import { loadServers } from "./features/servers/servers.svelte";
import { loadPresence } from "./features/accounts/presence.svelte";
import { loadSummary } from "./features/dashboard/procs.svelte";
import { loadWebApi } from "./features/settings/webapi.svelte";
import { loadAutomation } from "./features/automation/automation.svelte";

try {
  await loadSettings();
} catch (e) {
  showError("settings.loadFailed", e);
}
try {
  await loadAccounts();
} catch (e) {
  showError("accounts.loadFailed", e);
}
// Recent/favourite games are a convenience: the app works without them.
loadLaunch().catch((e) => console.error("launch state", e));
loadServers().catch((e) => console.error("servers state", e));
loadPresence().catch((e) => console.error("presence", e));
loadSummary().catch((e) => console.error("procs summary", e));
loadWebApi().catch((e) => console.error("web api", e));
loadAutomation().catch((e) => console.error("automation", e));

export default mount(App, { target: document.getElementById("app")! });
