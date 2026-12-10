<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Prompt from "../../lib/ui/Prompt.svelte";
  import Icon from "../../lib/ui/Icon.svelte";
  import { showError, showInfo } from "../../lib/toast.svelte";
  import { accounts } from "../accounts/store.svelte";
  import { ui, call, serverError, selectedIds, type OutfitCard } from "./servers.svelte";

  let accountId: number | null = $state(selectedIds()[0] ?? accounts.list[0]?.userId ?? null);
  let status: "idle" | "loading" | "error" | "done" = $state("idle");
  let error = $state("");
  let outfits: OutfitCard[] = $state.raw([]);
  let wearing: OutfitCard | null = $state(null);
  let confirmOpen = $state(false);
  let busy: number | null = $state(null);
  let picker: HTMLSelectElement | null = $state(null);

  const account = $derived(accounts.list.find((a) => a.userId === accountId));

  $effect(() => {
    void ui.focus;
    queueMicrotask(() => picker?.focus());
  });

  async function load() {
    if (accountId == null) return;
    status = "loading";
    try {
      outfits = await call<OutfitCard[]>("outfits_list", { accountId });
      status = "done";
    } catch (e) {
      status = "error";
      error = serverError(e);
    }
  }

  function askWear(o: OutfitCard) {
    wearing = o;
    confirmOpen = true;
  }

  async function wear() {
    const o = wearing;
    if (!o || accountId == null) return;
    busy = o.id;
    try {
      const refused = await call<number[]>("outfits_wear", { accountId, outfitId: o.id });
      showInfo(refused.length ? "servers.outfits.woreSome" : "servers.outfits.wore", { name: o.name, n: refused.length });
    } catch (e) {
      showError("servers.outfits.failed", { message: serverError(e) });
    } finally {
      busy = null;
    }
  }
</script>

<div class="sv-bar">
  <select class="pick" bind:value={accountId} bind:this={picker} aria-label={t("servers.outfits.account")} onchange={() => (status = "idle")}>
    {#each accounts.list as a (a.userId)}<option value={a.userId}>{a.username}</option>{/each}
  </select>
  <Button variant="raised" icon="refresh" disabled={accountId == null || status === "loading"} onclick={load}>{t("servers.outfits.load")}</Button>
</div>
<p class="sv-note">{t("servers.outfits.note")}</p>

{#if !accounts.list.length}
  <p class="sv-msg">{t("servers.outfits.noAccounts")}</p>
{:else if status === "idle"}
  <p class="sv-msg">{t("servers.outfits.start")}</p>
{:else if status === "loading"}
  <p class="sv-msg" aria-live="polite">{t("servers.loading")}</p>
{:else if status === "error"}
  <p class="sv-msg err" role="alert">{error}</p>
{:else if !outfits.length}
  <p class="sv-msg">{t("servers.outfits.none")}</p>
{:else}
  <ul class="grid" aria-label={t("servers.outfits.listLabel")}>
    {#each outfits as o (o.id)}
      <li>
        {#if o.thumb}<img src={o.thumb} alt="" width="112" height="112" />{:else}<span class="ph"><Icon name="users" size={20} /></span>{/if}
        <span class="nm" title={o.name}>{o.name}</span>
        <Button size="sm" variant="raised" disabled={busy != null} onclick={() => askWear(o)}>{busy === o.id ? t("servers.outfits.wearing") : t("servers.outfits.wear")}</Button>
      </li>
    {/each}
  </ul>
{/if}

<Prompt
  bind:open={confirmOpen}
  title={t("servers.outfits.confirmTitle")}
  text={t("servers.outfits.confirmText", { name: wearing?.name ?? "", account: account?.username ?? "" })}
  confirmLabel={t("servers.outfits.wear")}
  danger
  onconfirm={wear}
/>

<style>
  .pick {
    height: 30px;
    min-width: 200px;
    padding: 0 8px;
    background: var(--field);
    color: var(--t1);
    border: 0;
    border-radius: var(--r-item);
    box-shadow: inset 0 0 0 1px var(--o-8);
    font: inherit;
    outline: 0;
  }
  .pick:hover {
    box-shadow: inset 0 0 0 1px var(--o-14);
  }
  .pick:focus-visible {
    box-shadow:
      inset 0 0 0 1px var(--clay-line),
      0 0 0 3px var(--clay-glow);
  }
  .pick option {
    background: var(--card);
    color: var(--t1);
  }
  .grid {
    list-style: none;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(136px, 1fr));
    gap: 12px;
  }
  li {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 12px 8px;
    border-radius: var(--r-item);
    transition: background-color var(--t-out) var(--eoq);
  }
  li:hover {
    background: var(--hover);
    transition-duration: 0s;
  }
  img,
  .ph {
    width: 112px;
    height: 112px;
    border-radius: var(--r-item);
    background: var(--o-4);
  }
  .ph {
    display: grid;
    place-items: center;
    color: var(--t4);
  }
  .nm {
    max-width: 100%;
    color: var(--t1);
    font-size: 12.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
