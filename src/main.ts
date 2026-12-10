import "./lib/ui/tokens.css";
import "./app.css";
import { mount } from "svelte";
import App from "./App.svelte";
import { loadSettings } from "./lib/settings.svelte";
import { showError } from "./lib/toast.svelte";

try {
  await loadSettings();
} catch (e) {
  showError("settings.loadFailed", e);
}

export default mount(App, { target: document.getElementById("app")! });
