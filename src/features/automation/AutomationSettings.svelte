<script lang="ts">
  import { t, type Key } from "../../lib/i18n/index.svelte";
  import { settings, saveSettings, clampInt, type AccountControlSettings } from "../../lib/settings.svelte";
  import SettingInput from "../../lib/ui/SettingInput.svelte";
  import SettingRow from "../../lib/ui/SettingRow.svelte";
  import SettingsHeading from "../../lib/ui/SettingsHeading.svelte";
  import Switch from "../../lib/ui/Switch.svelte";
  import Tabs from "../../lib/ui/Tabs.svelte";

  type Flag = "start_on_launch" | "internet_check" | "use_presence" | "save_output" | "auto_minimize" | "auto_close" | "allow_external_connections";

  const ac = $derived(settings.account_control);
  const set = (patch: Partial<AccountControlSettings>) => saveSettings({ account_control: { ...settings.account_control, ...patch } });

  const SERVER: [Flag, Key, Key][] = [
    ["start_on_launch", "nexus.set.startOnLaunch", "nexus.set.startOnLaunchHint"],
    ["allow_external_connections", "nexus.set.external", "nexus.set.externalHint"],
  ];
  const RELAUNCH: [Flag, Key, Key][] = [
    ["internet_check", "nexus.set.internetCheck", "nexus.set.internetCheckHint"],
    ["use_presence", "nexus.set.usePresence", "nexus.set.usePresenceHint"],
  ];
</script>

<SettingsHeading>{t("nexus.set.server")}</SettingsHeading>
<SettingInput
  id="nexus-port"
  size="num"
  type="number"
  inputmode="numeric"
  min="1024"
  max="65535"
  label={t("nexus.set.port")}
  hint={t("nexus.set.portHint")}
  value={ac.nexus_port}
  onchange={(v) => set({ nexus_port: clampInt(v, 1024, 65535, ac.nexus_port) })}
/>
{#each SERVER as [key, label, hint] (key)}
  <SettingRow label={t(label)} hint={t(hint)}>
    <Switch checked={ac[key]} onCheckedChange={(v) => set({ [key]: v })} label={t(label)} />
  </SettingRow>
{/each}
{#if ac.allow_external_connections}<p class="warn" role="alert">{t("nexus.set.externalWarn")}</p>{/if}
<SettingRow label={t("nexus.set.saveOutput")} hint={t("nexus.set.saveOutputHint")}>
  <Switch checked={ac.save_output} onCheckedChange={(v) => set({ save_output: v })} label={t("nexus.set.saveOutput")} />
</SettingRow>

<SettingsHeading>{t("nexus.set.relaunch")}</SettingsHeading>
<SettingInput
  id="nexus-relaunch-delay"
  size="num"
  type="number"
  min="0"
  max="86400"
  label={t("nexus.set.relaunchDelay")}
  hint={t("nexus.set.relaunchDelayHint")}
  value={ac.relaunch_delay}
  onchange={(v) => set({ relaunch_delay: clampInt(v, 0, 86400, ac.relaunch_delay) })}
/>
<SettingInput
  id="nexus-launcher-delay"
  size="num"
  type="number"
  min="1"
  max="3600"
  label={t("nexus.set.launcherDelay")}
  hint={t("nexus.set.launcherDelayHint")}
  value={ac.launcher_delay}
  onchange={(v) => set({ launcher_delay: clampInt(v, 1, 3600, ac.launcher_delay) })}
/>
{#each RELAUNCH as [key, label, hint] (key)}
  <SettingRow label={t(label)} hint={t(hint)}>
    <Switch checked={ac[key]} onCheckedChange={(v) => set({ [key]: v })} label={t(label)} />
  </SettingRow>
{/each}

<SettingsHeading>{t("nexus.set.windows")}</SettingsHeading>
<SettingRow label={t("nexus.set.autoMinimize")} hint={t("nexus.set.autoMinimizeHint")}>
  <Switch checked={ac.auto_minimize} onCheckedChange={(v) => set({ auto_minimize: v })} label={t("nexus.set.autoMinimize")} />
</SettingRow>
<SettingInput
  id="nexus-min-interval"
  size="num"
  type="number"
  min="1"
  max="3600"
  label={t("nexus.set.autoMinimizeInterval")}
  value={ac.auto_minimize_interval}
  onchange={(v) => set({ auto_minimize_interval: clampInt(v, 1, 3600, ac.auto_minimize_interval) })}
/>
<SettingRow label={t("nexus.set.autoClose")} hint={t("nexus.set.autoCloseHint")}>
  <Switch checked={ac.auto_close} onCheckedChange={(v) => set({ auto_close: v })} label={t("nexus.set.autoClose")} />
</SettingRow>
<SettingRow label={t("nexus.set.autoCloseType")}>
  <Tabs
    bind:value={() => ac.auto_close_type, (v) => set({ auto_close_type: v })}
    label={t("nexus.set.autoCloseType")}
    items={[
      { value: "perInstance", label: t("nexus.set.perInstance") },
      { value: "global", label: t("nexus.set.global") },
    ]}
  />
</SettingRow>
<SettingInput
  id="nexus-close-interval"
  size="num"
  type="number"
  min="1"
  max="1440"
  label={t("nexus.set.autoCloseInterval")}
  value={ac.auto_close_interval}
  onchange={(v) => set({ auto_close_interval: clampInt(v, 1, 1440, ac.auto_close_interval) })}
/>
<SettingInput
  id="nexus-max-instances"
  size="num"
  type="number"
  min="1"
  max="200"
  label={t("nexus.set.maxInstances")}
  hint={t("nexus.set.maxInstancesHint")}
  value={ac.max_instances}
  onchange={(v) => set({ max_instances: clampInt(v, 1, 200, ac.max_instances) })}
/>

<style>
  .warn {
    color: var(--warn);
    font-size: 12.5px;
    padding: 8px 0;
    border-bottom: 1px solid var(--line-row);
  }
</style>
