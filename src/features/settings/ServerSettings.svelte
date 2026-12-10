<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import { settings, saveSettings, type ServerSettings } from "../../lib/settings.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import SettingRow from "../../lib/ui/SettingRow.svelte";

  const set = (patch: Partial<ServerSettings>) => saveSettings({ servers: { ...settings.servers, ...patch } });

  function setNum(key: "finder_pages" | "small_server_max", raw: string, min: number, max: number) {
    const n = Math.round(Number(raw));
    set({ [key]: Number.isFinite(n) ? Math.min(Math.max(n, min), max) : settings.servers[key] });
  }

  // Only an http(s) URL with <ip> works; anything else would make every lookup fail.
  function setUrl(raw: string) {
    const v = raw.trim();
    set({ ip_api_url: /^https?:\/\/\S*<ip>/.test(v) ? v : settings.servers.ip_api_url });
  }
</script>

<h2>{t("settings.servers")}</h2>
<SettingRow label={t("settings.regionFormat")} hint={t("settings.regionFormatHint")} for="set-region-format">
  <div class="txt">
    <Input id="set-region-format" value={settings.servers.region_format} onchange={(e) => set({ region_format: e.currentTarget.value.trim() || "<city>, <countryCode>" })} />
  </div>
</SettingRow>
<SettingRow label={t("settings.ipApi")} hint={t("settings.ipApiHint")} for="set-ip-api">
  <div class="txt">
    <Input id="set-ip-api" value={settings.servers.ip_api_url} onchange={(e) => setUrl(e.currentTarget.value)} />
  </div>
</SettingRow>
<SettingRow label={t("settings.finderPages")} hint={t("settings.finderPagesHint")} for="set-finder-pages">
  <div class="num">
    <Input id="set-finder-pages" type="number" inputmode="numeric" min="1" max="50" value={String(settings.servers.finder_pages)} onchange={(e) => setNum("finder_pages", e.currentTarget.value, 1, 50)} />
  </div>
</SettingRow>
<SettingRow label={t("settings.smallMax")} hint={t("settings.smallMaxHint")} for="set-small-max">
  <div class="num">
    <Input id="set-small-max" type="number" inputmode="numeric" min="1" max="100" value={String(settings.servers.small_server_max)} onchange={(e) => setNum("small_server_max", e.currentTarget.value, 1, 100)} />
  </div>
</SettingRow>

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
