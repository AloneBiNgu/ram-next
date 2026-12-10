<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import { gameInfo, type GameInfo } from "../accounts/launch.svelte";
  import { ui, call, serverError, lookupAccount, selectedIds, joinServer, copyJob, cancelScan, openServers, type Found } from "./servers.svelte";

  let user = $state("");
  let status: "idle" | "loading" | "error" | "done" = $state("idle");
  let error = $state("");
  let found: Found | null = $state(null);
  let game: GameInfo | null = $state(null);
  let input: HTMLInputElement | null = $state(null);

  const acct = $derived(lookupAccount());
  const nSel = $derived(selectedIds().length);

  $effect(() => {
    void ui.focus;
    queueMicrotask(() => input?.focus());
  });

  async function find() {
    if (!user.trim()) return input?.focus();
    if (!acct) return;
    status = "loading";
    ui.scan = null;
    found = null;
    game = null;
    try {
      found = await call<Found>("servers_find", { accountId: acct.userId, user: user.trim() });
      status = "done";
      if (found.status === "inGame") game = await gameInfo(found.placeId);
    } catch (e) {
      status = "error";
      error = serverError(e);
    } finally {
      ui.scan = null;
    }
  }
</script>

<div class="sv-bar">
  <div class="sv-field">
    <Input bind:value={user} bind:ref={input} icon="users" aria-label={t("join.follow")} placeholder={t("join.followPlaceholder")} onkeydown={(e) => e.key === "Enter" && find()} />
  </div>
  {#if status === "loading"}
    <span class="scan" aria-live="polite">{ui.scan ? t("servers.scanPage", ui.scan) : t("servers.finder.asking")}</span>
    <Button icon="stop" onclick={cancelScan}>{t("join.cancel")}</Button>
  {:else}
    <Button variant="raised" icon="search" disabled={!user.trim() || !acct} onclick={find}>{t("servers.finder.find")}</Button>
  {/if}
</div>
<p class="sv-note">
  {#if acct}{t("servers.finder.as", { name: acct.username })}{:else}{t("servers.noAccount")}{/if}
  {t("servers.finder.limit")}
</p>

{#if status === "error"}
  <p class="sv-msg err" role="alert">{error}</p>
{:else if found?.status === "hidden"}
  <p class="sv-msg">{t("servers.finder.hidden")}</p>
{:else if found?.status === "notInGame"}
  <p class="sv-msg">{t("servers.finder.notInGame")}</p>
{:else if found?.status === "inGame"}
  {@const f = found}
  <div class="hit" aria-live="polite">
    {#if game?.icon}<img src={game.icon} alt="" width="40" height="40" />{/if}
    <span class="txt">
      <span class="nm">{game?.name || t("join.placeFallback", { id: f.placeId })}</span>
      <span class="sub">
        {f.jobId}
        {#if f.server}· {f.server.playing} / {f.server.maxPlayers} · {f.server.ping != null ? `${Math.round(f.server.ping)} ms` : ""}{:else}· {t("servers.finder.notListed")}{/if}
      </span>
    </span>
    <Button size="sm" icon="copy" onclick={() => copyJob(f.jobId)}>{t("servers.copyJob")}</Button>
    <Button size="sm" icon="server" onclick={() => openServers("servers", f.placeId)}>{t("servers.openServers")}</Button>
    <Button size="sm" variant="primary" icon="play" disabled={!nSel} title={nSel ? undefined : t("servers.selectToJoin")} onclick={() => joinServer(f.placeId, f.jobId)}>
      {t("servers.joinWith", { n: nSel })}
    </Button>
  </div>
{/if}

<style>
  .scan {
    font-size: 12px;
    color: var(--t3);
    font-variant-numeric: tabular-nums;
  }
  .hit {
    display: flex;
    align-items: center;
    gap: 12px;
    max-width: 920px;
    padding: 10px 12px;
    border-radius: var(--r-item);
    background: var(--band);
    box-shadow: var(--ring);
  }
  img {
    border-radius: var(--r-item);
    flex: none;
  }
  .txt {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .nm {
    color: var(--t1);
  }
  .sub {
    color: var(--t3);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
</style>
