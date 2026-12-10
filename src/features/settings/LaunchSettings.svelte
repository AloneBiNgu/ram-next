<script lang="ts">
  import { t, type Key } from "../../lib/i18n/index.svelte";
  import { settings, saveSettings, type LaunchSettings } from "../../lib/settings.svelte";
  import Switch from "../../lib/ui/Switch.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import SettingRow from "../../lib/ui/SettingRow.svelte";
  import Prompt from "../../lib/ui/Prompt.svelte";

  type Flag = "async_join" | "auto_close_last" | "unlock_fps" | "shuffle_lowest";
  type Num = "join_delay_s" | "max_fps" | "shuffle_pages" | "max_recent";

  const FLAGS: [Flag, Key, Key][] = [
    ["auto_close_last", "settings.autoClose", "settings.autoCloseHint"],
    ["async_join", "settings.asyncJoin", "settings.asyncJoinHint"],
    ["unlock_fps", "settings.unlockFps", "settings.unlockFpsHint"],
    ["shuffle_lowest", "settings.shuffleLowest", "settings.shuffleLowestHint"],
  ];
  // [key, label, hint, min, max]
  const NUMS: [Num, Key, Key, number, number][] = [
    ["join_delay_s", "settings.joinDelay", "settings.joinDelayHint", 0, 600],
    ["max_fps", "settings.maxFps", "settings.maxFpsHint", 1, 1000],
    ["shuffle_pages", "settings.shufflePages", "settings.shufflePagesHint", 1, 20],
    ["max_recent", "settings.maxRecent", "settings.maxRecentHint", 1, 50],
  ];

  let warnOpen = $state(false);

  const set = (patch: Partial<LaunchSettings>, errorKey?: Key) => saveSettings({ launch: { ...settings.launch, ...patch } }, errorKey);

  function setNum(key: Num, raw: string, min: number, max: number) {
    const n = Math.round(Number(raw));
    set({ [key]: Number.isFinite(n) ? Math.min(Math.max(n, min), max) : settings.launch[key] });
  }

  // Turning multi-instance on always goes through the risk warning first.
  function setMulti(on: boolean) {
    if (on) warnOpen = true;
    else set({ multi_instance: false });
  }
</script>

<h2>{t("settings.launch")}</h2>
<SettingRow label={t("settings.multi")} hint={t("settings.multiHint")}>
  <Switch bind:checked={() => settings.launch.multi_instance, setMulti} label={t("settings.multi")} />
</SettingRow>
{#each FLAGS as [key, label, hint] (key)}
  <SettingRow label={t(label)} hint={t(hint)}>
    <Switch checked={settings.launch[key]} onCheckedChange={(v) => set({ [key]: v })} label={t(label)} />
  </SettingRow>
{/each}
{#each NUMS as [key, label, hint, min, max] (key)}
  <SettingRow label={t(label)} hint={t(hint)} for="set-{key}">
    <div class="num">
      <Input id="set-{key}" type="number" inputmode="numeric" {min} {max} value={String(settings.launch[key])} onchange={(e) => setNum(key, e.currentTarget.value, min, max)} />
    </div>
  </SettingRow>
{/each}
<SettingRow label={t("settings.customSettings")} hint={t("settings.customSettingsHint")} for="set-custom">
  <div class="txt">
    <Input id="set-custom" value={settings.launch.custom_client_settings} placeholder="C:\…\ClientAppSettings.json" onchange={(e) => set({ custom_client_settings: e.currentTarget.value.trim() })} />
  </div>
</SettingRow>
<SettingRow label={t("settings.locale")} hint={t("settings.localeHint")} for="set-locale">
  <div class="num">
    <Input id="set-locale" value={settings.launch.locale} onchange={(e) => set({ locale: e.currentTarget.value.trim() || "en_us" })} />
  </div>
</SettingRow>
<SettingRow label={t("settings.devMode")} hint={t("settings.devModeHint")}>
  <Switch
    checked={settings.general.dev_mode}
    onCheckedChange={(v) => saveSettings({ general: { ...settings.general, dev_mode: v } })}
    label={t("settings.devMode")}
  />
</SettingRow>

<Prompt
  bind:open={warnOpen}
  title={t("settings.multiTitle")}
  text={t("settings.multiText")}
  confirmLabel={t("settings.multiConfirm")}
  danger
  onconfirm={() => set({ multi_instance: true }, "settings.multiFailed")}
/>

<style>
  h2 {
    font: 590 13px/20px var(--disp);
    color: var(--t1);
    margin: 28px 0 4px;
  }
  .num {
    flex: 0 0 96px;
  }
  .txt {
    flex: 0 1 260px;
    min-width: 160px;
  }
</style>
