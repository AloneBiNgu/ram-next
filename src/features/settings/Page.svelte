<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import { settings, saveSettings } from "../../lib/settings.svelte";
  import Page from "../../lib/ui/Page.svelte";
  import Tabs from "../../lib/ui/Tabs.svelte";
  import Switch from "../../lib/ui/Switch.svelte";
  import SettingRow from "../../lib/ui/SettingRow.svelte";
  import SecuritySettings from "../accounts/SecuritySettings.svelte";
  import LaunchSettings from "./LaunchSettings.svelte";
  import ServerSettings from "./ServerSettings.svelte";
  import AccountSettings from "./AccountSettings.svelte";
  import WatcherSettings from "./WatcherSettings.svelte";
  import WebApiSettings from "./WebApiSettings.svelte";
</script>

<Page title={t("nav.settings")}>
  <div class="rows">
    <SettingRow label={t("settings.language")} hint={t("settings.languageHint")}>
      <Tabs
        bind:value={() => settings.language, (v) => saveSettings({ language: v })}
        label={t("settings.language")}
        items={[
          { value: "vi", label: t("lang.vi") },
          { value: "en", label: t("lang.en") },
        ]}
      />
    </SettingRow>
    <SettingRow label={t("settings.theme")} hint={t("settings.themeHint")}>
      <Tabs
        bind:value={() => settings.theme, (v) => saveSettings({ theme: v })}
        label={t("settings.theme")}
        items={[
          { value: "dark", label: t("settings.theme.dark") },
          { value: "light", label: t("settings.theme.light") },
          { value: "system", label: t("settings.theme.system") },
        ]}
      />
    </SettingRow>
    <SettingRow label={t("settings.closeToTray")} hint={t("settings.closeToTrayHint")}>
      <Switch checked={settings.close_to_tray} onCheckedChange={(v) => saveSettings({ close_to_tray: v })} label={t("settings.closeToTray")} />
    </SettingRow>
    <SettingRow label={t("settings.streamer")} hint={t("settings.streamerHint")}>
      <Switch checked={settings.streamer_mode} onCheckedChange={(v) => saveSettings({ streamer_mode: v })} label={t("settings.streamer")} />
    </SettingRow>
    <SettingRow label={t("settings.savePasswords")} hint={t("settings.savePasswordsHint")}>
      <Switch
        checked={settings.general.save_passwords}
        onCheckedChange={(v) => saveSettings({ general: { ...settings.general, save_passwords: v } })}
        label={t("settings.savePasswords")}
      />
    </SettingRow>
    <SecuritySettings />
    <AccountSettings />
    <LaunchSettings />
    <ServerSettings />
    <WatcherSettings />
    <WebApiSettings />
  </div>
</Page>

<style>
  .rows {
    max-width: 640px;
  }
</style>
