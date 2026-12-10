<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import Tabs from "../../lib/ui/Tabs.svelte";
  import { ui, call, serverError, selectedIds, joinServer, openServers, type Universe } from "./servers.svelte";

  let kind: "place" | "universe" = $state("place");
  let id = $state(ui.place);
  let status: "idle" | "loading" | "error" | "done" = $state("idle");
  let error = $state("");
  let data: Universe | null = $state(null);
  let input: HTMLInputElement | null = $state(null);
  const fmt = new Intl.NumberFormat();

  const num = $derived(/^\d+$/.test(id.trim()) ? Number(id.trim()) : null);
  const nSel = $derived(selectedIds().length);

  $effect(() => {
    void ui.focus;
    queueMicrotask(() => input?.focus());
  });

  async function show() {
    if (num == null) return input?.focus();
    status = "loading";
    try {
      data = await call<Universe>("games_universe", { id: num, isPlace: kind === "place" });
      status = "done";
    } catch (e) {
      status = "error";
      error = serverError(e);
    }
  }
</script>

<div class="sv-bar">
  <Tabs
    bind:value={kind}
    label={t("servers.universe.kind")}
    items={[
      { value: "place", label: t("join.placeId") },
      { value: "universe", label: t("servers.universe.id") },
    ]}
  />
  <div class="sv-field">
    <Input bind:value={id} bind:ref={input} inputmode="numeric" aria-label={kind === "place" ? t("join.placeId") : t("servers.universe.id")} placeholder="1818" onkeydown={(e) => e.key === "Enter" && show()} />
  </div>
  <Button variant="raised" icon="search" disabled={num == null || status === "loading"} onclick={show}>{t("servers.universe.show")}</Button>
</div>

{#if status === "idle"}
  <p class="sv-msg">{t("servers.universe.start")}</p>
{:else if status === "loading"}
  <p class="sv-msg" aria-live="polite">{t("servers.loading")}</p>
{:else if status === "error"}
  <p class="sv-msg err" role="alert">{error}</p>
{:else if data}
  <div class="head">
    {#if data.icon}<img src={data.icon} alt="" width="48" height="48" />{/if}
    <span class="txt">
      <span class="nm">{data.details?.name ?? t("servers.universe.title", { id: data.universeId })}</span>
      <span class="sub">
        {#if data.details}
          {data.details.creator} · {t("servers.playing", { n: fmt.format(data.details.playing) })} · {t("servers.universe.visits", { n: fmt.format(data.details.visits) })} ·
        {/if}
        {data.places.length === 1 ? t("servers.universe.place1") : t("servers.universe.places", { n: data.places.length })}
      </span>
    </span>
  </div>
  <ul class="places" aria-label={t("servers.universe.placesLabel")}>
    {#each data.places as p (p.id)}
      <li>
        <span class="pn" title={p.name}>{p.name || t("join.placeFallback", { id: p.id })}</span>
        <span class="pid">{p.id}</span>
        <IconButton icon="play" label={nSel ? t("servers.joinWith", { n: nSel }) : t("servers.selectToJoin")} disabled={!nSel} onclick={() => joinServer(p.id, "")} />
        <Button size="sm" icon="server" onclick={() => openServers("servers", p.id)}>{t("servers.openServers")}</Button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 4px 0 12px;
  }
  img {
    border-radius: var(--r-item);
    flex: none;
  }
  .txt {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .nm {
    font: 590 14px/20px var(--disp);
    color: var(--t1);
  }
  .sub {
    color: var(--t3);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .places {
    list-style: none;
    padding: 0;
    max-width: 920px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--h-row);
    padding: 0 8px;
    border-bottom: 1px solid var(--line-row);
    transition: background-color var(--t-out) var(--eoq);
  }
  li:hover {
    background: var(--hover);
    transition-duration: 0s;
  }
  .pn {
    flex: 1;
    min-width: 0;
    color: var(--t1);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pid {
    color: var(--t3);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
</style>
