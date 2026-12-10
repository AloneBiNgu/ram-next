<script lang="ts">
  import { t, type Key } from "../../lib/i18n/index.svelte";
  import { settings, saveSettings, clampInt, type WatcherSettings } from "../../lib/settings.svelte";
  import SettingInput from "../../lib/ui/SettingInput.svelte";
  import SettingRow from "../../lib/ui/SettingRow.svelte";
  import SettingsHeading from "../../lib/ui/SettingsHeading.svelte";
  import Switch from "../../lib/ui/Switch.svelte";
  import { setWatcher } from "../dashboard/procs.svelte";
  import { showError } from "../../lib/toast.svelte";

  type Flag = "exit_on_beta" | "exit_if_no_connection" | "close_rbx_memory" | "close_rbx_window_title" | "save_window_positions" | "ignore_existing_processes" | "verify_data_model";
  type Num = "no_connection_timeout" | "memory_low_value" | "scan_interval";

  const set = (patch: Partial<WatcherSettings>) => saveSettings({ watcher: { ...settings.watcher, ...patch } });
  const setNum = (key: Num, raw: string, min: number, max: number) => set({ [key]: clampInt(raw, min, max, settings.watcher[key]) });

  // Upstream's Watcher tab order; each rule only acts while the watcher is on.
  const FLAGS: [Flag, Key, Key][] = [
    ["exit_on_beta", "settings.watcher.beta", "settings.watcher.betaHint"],
    ["exit_if_no_connection", "settings.watcher.connection", "settings.watcher.connectionHint"],
    ["close_rbx_memory", "settings.watcher.memory", "settings.watcher.memoryHint"],
    ["close_rbx_window_title", "settings.watcher.title", "settings.watcher.titleHint"],
    ["save_window_positions", "settings.watcher.positions", "settings.watcher.positionsHint"],
    ["ignore_existing_processes", "settings.watcher.existing", "settings.watcher.existingHint"],
    ["verify_data_model", "settings.watcher.dataModel", "settings.watcher.dataModelHint"],
  ];
  const NUMS: [Num, Key, Key, number, number][] = [
    ["no_connection_timeout", "settings.watcher.timeout", "settings.watcher.timeoutHint", 5, 3600],
    ["memory_low_value", "settings.watcher.memoryValue", "settings.watcher.memoryValueHint", 1, 16384],
    ["scan_interval", "settings.watcher.scan", "settings.watcher.scanHint", 1, 600],
  ];
</script>

<SettingsHeading>{t("settings.watcher")}</SettingsHeading>
<SettingRow label={t("settings.watcher.enabled")} hint={t("settings.watcher.enabledHint")}>
  <Switch
    checked={settings.watcher.enabled}
    onCheckedChange={(v) => setWatcher(v).catch((e) => showError("settings.saveFailed", e))}
    label={t("settings.watcher.enabled")}
  />
</SettingRow>
{#each FLAGS as [key, label, hint] (key)}
  <SettingRow label={t(label)} hint={t(hint)}>
    <Switch checked={settings.watcher[key]} onCheckedChange={(v) => set({ [key]: v })} label={t(label)} />
  </SettingRow>
{/each}
<SettingInput
  id="set-expected-title"
  label={t("settings.watcher.expectedTitle")}
  hint={t("settings.watcher.expectedTitleHint")}
  value={settings.watcher.expected_window_title}
  onchange={(v) => set({ expected_window_title: v.trim() || "Roblox" })}
/>
{#each NUMS as [key, label, hint, min, max] (key)}
  <SettingInput
    id="set-{key}"
    size="num"
    type="number"
    inputmode="numeric"
    {min}
    {max}
    label={t(label)}
    hint={t(hint)}
    value={settings.watcher[key]}
    onchange={(v) => setNum(key, v, min, max)}
  />
{/each}
<SettingInput
  id="set-tick"
  size="num"
  type="number"
  inputmode="numeric"
  min="250"
  max="10000"
  label={t("settings.processes.tick")}
  hint={t("settings.processes.tickHint")}
  value={settings.processes.tick_ms}
  onchange={(v) => saveSettings({ processes: { tick_ms: clampInt(v, 250, 10000, settings.processes.tick_ms) } })}
/>
