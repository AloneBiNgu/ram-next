<script lang="ts">
  import { t, type Key } from "../../lib/i18n/index.svelte";
  import { settings, saveSettings, clampInt, type LaunchSettings } from "../../lib/settings.svelte";
  import Switch from "../../lib/ui/Switch.svelte";
  import SettingRow from "../../lib/ui/SettingRow.svelte";
  import SettingInput from "../../lib/ui/SettingInput.svelte";
  import SettingsHeading from "../../lib/ui/SettingsHeading.svelte";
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
    set({ [key]: clampInt(raw, min, max, settings.launch[key]) });
  }

  // Turning multi-instance on always goes through the risk warning first.
  function setMulti(on: boolean) {
    if (on) warnOpen = true;
    else set({ multi_instance: false });
  }
</script>

<SettingsHeading>{t("settings.launch")}</SettingsHeading>
<SettingRow label={t("settings.multi")} hint={t("settings.multiHint")}>
  <Switch bind:checked={() => settings.launch.multi_instance, setMulti} label={t("settings.multi")} />
</SettingRow>
{#each FLAGS as [key, label, hint] (key)}
  <SettingRow label={t(label)} hint={t(hint)}>
    <Switch checked={settings.launch[key]} onCheckedChange={(v) => set({ [key]: v })} label={t(label)} />
  </SettingRow>
{/each}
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
    value={settings.launch[key]}
    onchange={(v) => setNum(key, v, min, max)}
  />
{/each}
<SettingInput
  id="set-custom"
  label={t("settings.customSettings")}
  hint={t("settings.customSettingsHint")}
  value={settings.launch.custom_client_settings}
  placeholder="C:\…\ClientAppSettings.json"
  onchange={(v) => set({ custom_client_settings: v.trim() })}
/>
<SettingInput
  id="set-locale"
  size="num"
  label={t("settings.locale")}
  hint={t("settings.localeHint")}
  value={settings.launch.locale}
  onchange={(v) => set({ locale: v.trim() || "en_us" })}
/>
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

