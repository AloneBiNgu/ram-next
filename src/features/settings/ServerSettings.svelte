<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import { settings, saveSettings, clampInt, type ServerSettings } from "../../lib/settings.svelte";
  import SettingInput from "../../lib/ui/SettingInput.svelte";
  import SettingsHeading from "../../lib/ui/SettingsHeading.svelte";

  const set = (patch: Partial<ServerSettings>) => saveSettings({ servers: { ...settings.servers, ...patch } });

  function setNum(key: "finder_pages" | "small_server_max", raw: string, min: number, max: number) {
    set({ [key]: clampInt(raw, min, max, settings.servers[key]) });
  }

  // Only an http(s) URL with <ip> works; anything else would make every lookup fail.
  function setUrl(raw: string) {
    const v = raw.trim();
    set({ ip_api_url: /^https?:\/\/\S*<ip>/.test(v) ? v : settings.servers.ip_api_url });
  }
</script>

<SettingsHeading>{t("settings.servers")}</SettingsHeading>
<SettingInput
  id="set-region-format"
  label={t("settings.regionFormat")}
  hint={t("settings.regionFormatHint")}
  value={settings.servers.region_format}
  onchange={(v) => set({ region_format: v.trim() || "<city>, <countryCode>" })}
/>
<SettingInput id="set-ip-api" label={t("settings.ipApi")} hint={t("settings.ipApiHint")} value={settings.servers.ip_api_url} onchange={setUrl} />
<SettingInput
  id="set-finder-pages"
  size="num"
  type="number"
  inputmode="numeric"
  min="1"
  max="50"
  label={t("settings.finderPages")}
  hint={t("settings.finderPagesHint")}
  value={settings.servers.finder_pages}
  onchange={(v) => setNum("finder_pages", v, 1, 50)}
/>
<SettingInput
  id="set-small-max"
  size="num"
  type="number"
  inputmode="numeric"
  min="1"
  max="100"
  label={t("settings.smallMax")}
  hint={t("settings.smallMaxHint")}
  value={settings.servers.small_server_max}
  onchange={(v) => setNum("small_server_max", v, 1, 100)}
/>
