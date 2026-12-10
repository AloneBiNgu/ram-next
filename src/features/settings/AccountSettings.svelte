<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import { settings, saveSettings, clampInt, type AccountSettings } from "../../lib/settings.svelte";
  import Switch from "../../lib/ui/Switch.svelte";
  import SettingRow from "../../lib/ui/SettingRow.svelte";
  import SettingInput from "../../lib/ui/SettingInput.svelte";
  import SettingsHeading from "../../lib/ui/SettingsHeading.svelte";

  const set = (patch: Partial<AccountSettings>) => saveSettings({ accounts: { ...settings.accounts, ...patch } });
</script>

<SettingsHeading>{t("settings.accounts")}</SettingsHeading>
<SettingRow label={t("settings.autoRefresh")} hint={t("settings.autoRefreshHint")}>
  <Switch checked={settings.accounts.auto_cookie_refresh} onCheckedChange={(v) => set({ auto_cookie_refresh: v })} label={t("settings.autoRefresh")} />
</SettingRow>
<SettingInput
  id="set-bulk-spacing"
  size="num"
  type="number"
  inputmode="numeric"
  min="0"
  max="60000"
  label={t("settings.bulkSpacing")}
  hint={t("settings.bulkSpacingHint")}
  value={settings.accounts.bulk_spacing_ms}
  onchange={(v) => set({ bulk_spacing_ms: clampInt(v, 0, 60000, settings.accounts.bulk_spacing_ms) })}
/>
