<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Page from "../../lib/ui/Page.svelte";
  import Tabs from "../../lib/ui/Tabs.svelte";
  import { ui } from "./servers.svelte";
  import ServersTab from "./ServersTab.svelte";
  import GamesTab from "./GamesTab.svelte";
  import FinderTab from "./FinderTab.svelte";
  import UniverseTab from "./UniverseTab.svelte";
  import OutfitsTab from "./OutfitsTab.svelte";
</script>

<Page title={t("nav.servers")}>
  <div class="tabs">
    <Tabs
      bind:value={ui.tab}
      label={t("nav.servers")}
      items={[
        { value: "servers", label: t("servers.tab.servers") },
        { value: "games", label: t("servers.tab.games") },
        { value: "finder", label: t("servers.tab.finder") },
        { value: "universe", label: t("servers.tab.universe") },
        { value: "outfits", label: t("servers.tab.outfits") },
      ]}
    />
  </div>
  {#if ui.tab === "servers"}<ServersTab />
  {:else if ui.tab === "games"}<GamesTab />
  {:else if ui.tab === "finder"}<FinderTab />
  {:else if ui.tab === "universe"}<UniverseTab />
  {:else}<OutfitsTab />{/if}
</Page>

<style>
  .tabs {
    margin-bottom: 16px;
  }
  /* Shared by the tabs: a tool row, a muted line, an inline state message. */
  :global(.sv-bar) {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 10px;
  }
  :global(.sv-field) {
    flex: 0 1 280px;
    min-width: 180px;
  }
  :global(.sv-note) {
    color: var(--t3);
    font-size: 12px;
    margin-bottom: 12px;
  }
  :global(.sv-msg) {
    padding: 28px 0;
    color: var(--t2);
    text-align: center;
  }
  :global(.sv-msg.err) {
    color: var(--crit);
  }
  :global(.sv-spacer) {
    flex: 1;
  }
</style>
