<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Page from "../../lib/ui/Page.svelte";
</script>

<Page title={t("nav.servers")} icon="server" empty={t("servers.empty")} />
