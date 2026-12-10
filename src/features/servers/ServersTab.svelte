<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import Switch from "../../lib/ui/Switch.svelte";
  import Grid from "../../lib/ui/table/Grid.svelte";
  import HeadCell from "../../lib/ui/table/HeadCell.svelte";
  import Row from "../../lib/ui/table/Row.svelte";
  import { settings } from "../../lib/settings.svelte";
  import { launch, gameInfo, gameName, type GameInfo } from "../accounts/launch.svelte";
  import { ui, call, serverError, lookupAccount, selectedIds, joinServer, copyJob, cancelScan, type Server, type Page } from "./servers.svelte";

  type Col = "playing" | "ping" | "fps" | "region";
  type Region = { text?: string; error?: string; busy?: boolean };
  /** ip-api's free tier allows 45 lookups a minute. */
  const REGION_GAP_MS = 1400;
  const COLS = "minmax(180px, 1.4fr) 96px 80px 64px minmax(160px, 1.4fr) 72px";

  let rows: Server[] = $state.raw([]);
  let status: "idle" | "loading" | "error" | "stopped" | "done" = $state("idle");
  let error = $state("");
  let mode: "page" | "small" = $state("page");
  let excludeFull = $state(true);
  let cursors: string[] = [""];
  let pageIx = $state(0);
  /** The query the cursors belong to; paging keeps it even when a column sort or the switch changes. */
  let query = { sort: "Asc", excludeFull: true };
  let hasNext = $state(false);
  let sort: { col: Col; dir: 1 | -1 } = $state({ col: "playing", dir: 1 });
  let regions: Record<string, Region> = $state({});
  let regionRun = 0;
  let regionsBusy = $state(false);
  let info: GameInfo | null = $state(null);
  let input: HTMLInputElement | null = $state(null);

  const placeId = $derived(/^\d+$/.test(ui.place.trim()) ? Number(ui.place.trim()) : null);
  const acct = $derived(lookupAccount());
  const nSel = $derived(selectedIds().length);
  const games = $derived([...launch.favorites, ...launch.recent.filter((r) => !launch.favorites.some((f) => f.placeId === r.placeId))]);

  // Start from the last game played, like the Join panel.
  if (!ui.place && launch.recent.length) ui.place = String(launch.recent[0].placeId);

  // Opening the tab (or Ctrl+K / "Open in Servers") focuses the field and loads the place, if any.
  $effect(() => {
    void ui.focus;
    queueMicrotask(() => {
      input?.focus();
      if (placeId != null) load(0);
    });
  });
  $effect(() => stopRegions);

  // Game name for the typed PlaceId, after a pause in typing.
  $effect(() => {
    const id = placeId;
    info = null;
    if (id == null) return;
    const timer = setTimeout(async () => {
      const got = await gameInfo(id);
      if (placeId === id) info = got;
    }, 400);
    return () => clearTimeout(timer);
  });

  const num = (v: number | null) => v ?? Number.POSITIVE_INFINITY;
  const view = $derived.by(() => {
    const { col, dir } = sort;
    const key = (s: Server) => (col === "playing" ? s.playing : col === "ping" ? num(s.ping) : col === "fps" ? -num(s.fps) : 0);
    if (col === "region") return [...rows].sort((a, b) => dir * (regions[a.id]?.text ?? "\uffff").localeCompare(regions[b.id]?.text ?? "\uffff"));
    return [...rows].sort((a, b) => dir * (key(a) - key(b) || 0));
  });

  function setSort(col: Col) {
    sort = sort.col === col ? { col, dir: sort.dir === 1 ? -1 : 1 } : { col, dir: 1 };
    // Player count is Roblox's own order: reload so "most players" means across every server, not this page.
    if (col === "playing" && mode === "page" && rows.length) load(0);
  }

  function setFull(on: boolean) {
    excludeFull = on;
    if (mode === "page" && rows.length) load(0);
  }

  /** Bumped per request: only the latest list or scan may fill the table. */
  let seq = 0;

  async function load(ix: number) {
    if (placeId == null) return input?.focus();
    const mine = ++seq;
    stopRegions();
    mode = "page";
    status = "loading";
    if (ix === 0) {
      cursors = [""];
      query = { sort: sort.col === "playing" && sort.dir === -1 ? "Desc" : "Asc", excludeFull };
    }
    try {
      const p = await call<Page<Server>>("servers_list", { placeId, ...query, cursor: cursors[ix] });
      if (mine !== seq) return;
      rows = p.data;
      pageIx = ix;
      hasNext = !!p.nextCursor;
      if (p.nextCursor) cursors[ix + 1] = p.nextCursor;
      status = "done";
    } catch (e) {
      if (mine !== seq) return;
      status = "error";
      error = serverError(e);
    }
  }

  async function small() {
    if (placeId == null) return input?.focus();
    const mine = ++seq;
    stopRegions();
    mode = "small";
    status = "loading";
    ui.scan = null;
    rows = [];
    try {
      const found = await call<Server[]>("servers_small", { placeId });
      if (mine !== seq) return;
      rows = found;
      hasNext = false;
      status = "done";
    } catch (e) {
      if (mine !== seq) return;
      // Stopping is the user's choice, not a failure.
      status = (e as { code?: string }).code === "cancelled" ? "stopped" : "error";
      error = serverError(e);
    } finally {
      ui.scan = null;
    }
  }

  /** Looks up one region; returns the error code, if any. */
  async function region(s: Server): Promise<string | null> {
    if (!acct || placeId == null) return "no_account";
    regions[s.id] = { busy: true };
    try {
      regions[s.id] = { text: await call<string>("servers_region", { accountId: acct.userId, placeId, jobId: s.id }) };
      return null;
    } catch (e) {
      regions[s.id] = { error: serverError(e) };
      return (e as { code?: string }).code ?? "error";
    }
  }

  // Regions are never loaded automatically: each costs an account request and an IP lookup.
  async function loadRegions() {
    const run = ++regionRun;
    regionsBusy = true;
    for (const s of view) {
      if (run !== regionRun) return;
      if (regions[s.id]?.text) continue;
      const code = await region(s);
      // The same failure would repeat for every row.
      if (code === "cookie_invalid" || code === "rate_limited" || code === "ip_api_url_invalid" || code === "no_account") break;
      await new Promise((r) => setTimeout(r, REGION_GAP_MS));
    }
    if (run === regionRun) regionsBusy = false;
  }

  function stopRegions() {
    regionRun++;
    regionsBusy = false;
  }

  const HEADS: [Col, "servers.col.players" | "servers.col.ping" | "servers.col.fps" | "servers.col.region"][] = [
    ["playing", "servers.col.players"],
    ["ping", "servers.col.ping"],
    ["fps", "servers.col.fps"],
    ["region", "servers.col.region"],
  ];
  const dirName = (c: Col) => (sort.col === c ? (sort.dir === 1 ? "ascending" : "descending") : null);
</script>

<div class="tab">
  <div class="sv-bar">
    <div class="sv-field">
      <Input
        bind:value={ui.place}
        bind:ref={input}
        list="sv-games"
        icon="server"
        aria-label={t("join.placeId")}
        placeholder={t("servers.placePlaceholder")}
        onkeydown={(e) => e.key === "Enter" && load(0)}
      />
      <datalist id="sv-games">
        {#each games as g (g.placeId)}<option value={g.placeId}>{gameName(g)}</option>{/each}
      </datalist>
    </div>
    <Button variant="raised" icon="refresh" disabled={placeId == null || status === "loading"} onclick={() => load(0)}>{t("servers.load")}</Button>
    <label class="opt"><Switch bind:checked={() => excludeFull, setFull} label={t("servers.excludeFull")} />{t("servers.excludeFull")}</label>
    <span class="sv-spacer"></span>
    {#if mode === "small" && status === "loading"}
      <span class="scan" aria-live="polite">{ui.scan ? t("servers.scanPage", ui.scan) : t("servers.scanning")}</span>
      <Button icon="stop" onclick={cancelScan}>{t("join.cancel")}</Button>
    {:else}
      <Button icon="users" disabled={placeId == null || status === "loading"} onclick={small} title={t("servers.smallHint", { n: settings.servers.small_server_max })}>
        {t("servers.small", { n: settings.servers.small_server_max })}
      </Button>
    {/if}
    {#if regionsBusy}
      <Button icon="stop" onclick={stopRegions}>{t("servers.regionsStop")}</Button>
    {:else}
      <Button icon="globe" disabled={!rows.length || !acct} onclick={loadRegions}>{t("servers.regionsLoad")}</Button>
    {/if}
  </div>
  <p class="sv-note">
    {#if info}<span class="game">{#if info.icon}<img src={info.icon} alt="" width="16" height="16" />{/if}{info.name}</span> ·{/if}
    {#if acct}{t("servers.lookupAs", { name: acct.username })}{:else}{t("servers.noAccount")}{/if} ·
    {nSel ? t("servers.joinWith", { n: nSel }) : t("servers.selectToJoin")}
  </p>

  {#if status === "idle"}
    <p class="sv-msg">{t("servers.start")}</p>
  {:else if status === "error"}
    <p class="sv-msg err" role="alert">{error}</p>
  {:else if status === "stopped"}
    <p class="sv-msg">{error}</p>
  {:else if status === "loading" && !rows.length}
    <p class="sv-msg" aria-live="polite">{mode === "small" && ui.scan ? t("servers.scanPage", ui.scan) : t("servers.loading")}</p>
  {:else if !rows.length}
    <p class="sv-msg">{mode === "small" ? t("servers.noSmall", { n: settings.servers.small_server_max }) : t("servers.none")}</p>
  {:else}
    <Grid cols={COLS} label={t("servers.listLabel")} aria-busy={status === "loading"}>
      {#snippet head()}
        <span role="columnheader">{t("servers.col.job")}</span>
        {#each HEADS as [col, key] (col)}
          <HeadCell num={col !== "region"} sort={dirName(col)} onsort={() => setSort(col)}>{t(key)}</HeadCell>
        {/each}
        <span role="columnheader"><span class="vh">{t("servers.col.actions")}</span></span>
      {/snippet}
      {#each view as s (s.id)}
        {@const r = regions[s.id]}
        <Row>
          <span role="gridcell" class="job" title={s.id}>{s.id}</span>
          <span role="gridcell" class="num">{s.playing} / {s.maxPlayers}</span>
          <span role="gridcell" class="num t3">{s.ping != null ? `${Math.round(s.ping)} ms` : "—"}</span>
          <span role="gridcell" class="num t3">{s.fps != null ? Math.round(s.fps) : "—"}</span>
          <span role="gridcell" class="rg">
            {#if r?.text}<span title={r.text}>{r.text}</span>
            {:else if r?.busy}<span class="t3">{t("servers.regionBusy")}</span>
            {:else if r?.error}<button class="err" title={r.error} onclick={() => region(s)}>{r.error}</button>
            {:else}<Button size="sm" disabled={!acct} onclick={() => region(s)}>{t("servers.regionShow")}</Button>{/if}
          </span>
          <span role="gridcell" class="acts">
            <IconButton icon="play" label={nSel ? t("servers.joinWith", { n: nSel }) : t("servers.selectToJoin")} disabled={!nSel} onclick={() => placeId != null && joinServer(placeId, s.id)} />
            <IconButton icon="copy" label={t("servers.copyJob")} onclick={() => copyJob(s.id)} />
          </span>
        </Row>
      {/each}
    </Grid>
    {#if mode === "page"}
      <div class="pager">
        <IconButton icon="up" class="prev" label={t("servers.prev")} disabled={pageIx === 0 || status === "loading"} onclick={() => load(pageIx - 1)} />
        <span>{t("servers.page", { n: pageIx + 1 })}</span>
        <IconButton icon="downArrow" class="next" label={t("servers.next")} disabled={!hasNext || status === "loading"} onclick={() => load(pageIx + 1)} />
      </div>
    {:else}
      <p class="sv-note foot">{t("servers.smallFound", { n: rows.length })}</p>
    {/if}
  {/if}
</div>

<style>
  .tab {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
  .opt {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--t2);
  }
  .opt :global(button) {
    flex: none;
  }
  .scan {
    font-size: 12px;
    color: var(--t3);
    font-variant-numeric: tabular-nums;
  }
  .game {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--t2);
  }
  .game img {
    border-radius: 4px;
  }
  .job {
    color: var(--t1);
  }
  .t3 {
    color: var(--t3);
  }
  .rg .err {
    color: var(--crit);
    font-size: 12px;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rg .err:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .acts {
    display: flex;
    justify-content: flex-end;
    gap: 2px;
  }
  .acts :global(.ib:disabled) {
    color: var(--t4);
  }
  .vh {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .pager {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding-top: 8px;
    font-size: 12px;
    color: var(--t3);
    font-variant-numeric: tabular-nums;
  }
  .pager :global(.prev) {
    transform: rotate(-90deg);
  }
  .pager :global(.next) {
    transform: rotate(-90deg);
  }
  .foot {
    margin: 8px 0 0;
  }
</style>
