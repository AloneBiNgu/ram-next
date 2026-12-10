<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import { settings, saveSettings } from "../../lib/settings.svelte";
  import Page from "../../lib/ui/Page.svelte";
  import Tabs from "../../lib/ui/Tabs.svelte";
  import Switch from "../../lib/ui/Switch.svelte";
  import SecuritySettings from "../accounts/SecuritySettings.svelte";
</script>

<Page title={t("nav.settings")}>
  <div class="rows">
    <div class="setrow">
      <div class="lbl"><span>{t("settings.language")}</span><small>{t("settings.languageHint")}</small></div>
      <Tabs
        bind:value={() => settings.language, (v) => saveSettings({ language: v })}
        label={t("settings.language")}
        items={[
          { value: "vi", label: t("lang.vi") },
          { value: "en", label: t("lang.en") },
        ]}
      />
    </div>
    <div class="setrow">
      <div class="lbl"><span>{t("settings.theme")}</span><small>{t("settings.themeHint")}</small></div>
      <Tabs
        bind:value={() => settings.theme, (v) => saveSettings({ theme: v })}
        label={t("settings.theme")}
        items={[
          { value: "dark", label: t("settings.theme.dark") },
          { value: "light", label: t("settings.theme.light") },
          { value: "system", label: t("settings.theme.system") },
        ]}
      />
    </div>
    <div class="setrow">
      <div class="lbl"><span>{t("settings.closeToTray")}</span><small>{t("settings.closeToTrayHint")}</small></div>
      <Switch checked={settings.close_to_tray} onCheckedChange={(v) => saveSettings({ close_to_tray: v })} label={t("settings.closeToTray")} />
    </div>
    <div class="setrow">
      <div class="lbl"><span>{t("settings.streamer")}</span><small>{t("settings.streamerHint")}</small></div>
      <Switch checked={settings.streamer_mode} onCheckedChange={(v) => saveSettings({ streamer_mode: v })} label={t("settings.streamer")} />
    </div>
    <div class="setrow">
      <div class="lbl"><span>{t("settings.savePasswords")}</span><small>{t("settings.savePasswordsHint")}</small></div>
      <Switch
        checked={settings.general.save_passwords}
        onCheckedChange={(v) => saveSettings({ general: { ...settings.general, save_passwords: v } })}
        label={t("settings.savePasswords")}
      />
    </div>
    <SecuritySettings />
  </div>
</Page>

<style>
  .rows {
    max-width: 640px;
  }
  .setrow {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    min-height: 56px;
    border-bottom: 1px solid var(--line-row);
  }
  .lbl {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  small {
    color: var(--t3);
    font-size: 12px;
  }
</style>
