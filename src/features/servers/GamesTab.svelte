<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import Icon from "../../lib/ui/Icon.svelte";
  import { launch, toggleFavorite } from "../accounts/launch.svelte";
  import { ui, call, serverError, openServers, type GameCard, type Page } from "./servers.svelte";

  let query = $state("");
  let results: GameCard[] = $state.raw([]);
  let next = $state("");
  let status: "idle" | "loading" | "more" | "error" | "done" = $state("idle");
  let error = $state("");
  let input: HTMLInputElement | null = $state(null);
  const fmt = new Intl.NumberFormat();

  $effect(() => {
    void ui.focus;
    queueMicrotask(() => input?.focus());
  });

  async function search(more = false) {
    const q = query.trim();
    if (!q) return input?.focus();
    status = more ? "more" : "loading";
    try {
      const p = await call<Page<GameCard>>("games_search", { query: q, cursor: more ? next : "" });
      // Pages can repeat a game; keep the first.
      const seen = new Set(more ? results.map((g) => g.universeId) : []);
      results = [...(more ? results : []), ...p.data.filter((g) => !seen.has(g.universeId) && seen.add(g.universeId))];
      next = p.nextCursor;
      status = "done";
    } catch (e) {
      status = "error";
      error = serverError(e);
    }
  }

  const isFav = (g: GameCard) => launch.favorites.some((f) => f.placeId === g.placeId);
</script>

<div class="sv-bar">
  <div class="sv-field wide">
    <Input bind:value={query} bind:ref={input} icon="search" aria-label={t("servers.searchLabel")} placeholder={t("servers.searchPlaceholder")} onkeydown={(e) => e.key === "Enter" && search()} />
  </div>
  <Button variant="raised" icon="search" disabled={!query.trim() || status === "loading"} onclick={() => search()}>{t("servers.search")}</Button>
</div>

{#if status === "idle"}
  <p class="sv-msg">{t("servers.searchStart")}</p>
{:else if status === "loading"}
  <p class="sv-msg" aria-live="polite">{t("servers.loading")}</p>
{:else if status === "error"}
  <p class="sv-msg err" role="alert">{error}</p>
{:else if !results.length}
  <p class="sv-msg">{t("servers.searchNone", { q: query.trim() })}</p>
{:else}
  <ul class="games" aria-label={t("servers.searchResults")}>
    {#each results as g (g.universeId)}
      <li>
        {#if g.icon}<img src={g.icon} alt="" width="40" height="40" />{:else}<span class="ph"><Icon name="server" /></span>{/if}
        <span class="txt">
          <span class="nm" title={g.name}>{g.name}</span>
          <span class="sub">{[g.creator, t("servers.playing", { n: fmt.format(g.playing) })].filter(Boolean).join(" · ")}</span>
        </span>
        <span class="fav" class:on={isFav(g)}>
          <IconButton icon="star" label={t(isFav(g) ? "join.fav.remove" : "join.fav.add")} aria-pressed={isFav(g)} onclick={() => toggleFavorite({ placeId: g.placeId, name: g.name })} />
        </span>
        <Button size="sm" variant="raised" icon="server" onclick={() => openServers("servers", g.placeId)}>{t("servers.openServers")}</Button>
      </li>
    {/each}
  </ul>
  {#if next}
    <div class="more"><Button icon="down" disabled={status !== "done"} onclick={() => search(true)}>{status === "more" ? t("servers.loading") : t("servers.more")}</Button></div>
  {/if}
{/if}

<style>
  .wide {
    flex-basis: 420px;
  }
  .games {
    list-style: none;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(320px, 1fr));
    gap: 2px 16px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    height: 56px;
    padding: 0 8px;
    border-bottom: 1px solid var(--line-row);
    transition: background-color var(--t-out) var(--eoq);
  }
  li:hover {
    background: var(--hover);
    transition-duration: 0s;
  }
  img,
  .ph {
    flex: none;
    width: 40px;
    height: 40px;
    border-radius: var(--r-item);
  }
  .ph {
    display: grid;
    place-items: center;
    background: var(--o-5);
    color: var(--t4);
  }
  .txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .nm,
  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .nm {
    color: var(--t1);
  }
  .sub {
    color: var(--t3);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .fav.on :global(.i) {
    fill: currentColor;
    color: var(--clay);
  }
  .more {
    display: flex;
    justify-content: center;
    padding-top: 12px;
  }
</style>
