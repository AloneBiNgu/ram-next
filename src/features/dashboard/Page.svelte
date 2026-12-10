<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Page from "../../lib/ui/Page.svelte";
</script>

<Page title={t("nav.dashboard")} icon="gauge" empty={t("dashboard.empty")} />
