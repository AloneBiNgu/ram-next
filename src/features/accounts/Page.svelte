<script lang="ts">
  import { tick } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { t } from "../../lib/i18n/index.svelte";
  import { registerCommands, palette } from "../../lib/commands.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Icon from "../../lib/ui/Icon.svelte";
  import Tabs from "../../lib/ui/Tabs.svelte";
  import StateGlyph from "../../lib/ui/StateGlyph.svelte";
  import Avatar from "../../lib/ui/Avatar.svelte";
  import Grid from "../../lib/ui/table/Grid.svelte";
  import HeadCell from "../../lib/ui/table/HeadCell.svelte";
  import GroupBand from "../../lib/ui/table/GroupBand.svelte";
  import Row from "../../lib/ui/table/Row.svelte";
  import Checkbox from "../../lib/ui/table/Checkbox.svelte";
  import JoinPanel from "./JoinPanel.svelte";
  import DetailPanel from "./DetailPanel.svelte";
  import { accounts, groups, type Account } from "./fixture";
  import { ago } from "./format";

  type Filter = "all" | "playing" | "idle" | "attention";
  type Col = "name" | "group" | "state" | "game" | "cpu" | "ram" | "last";

  const COLS = "40px minmax(0,1fr) 120px 128px 124px 52px 78px 104px";
  const HEADS = [
    ["name", "accounts.col.account"],
    ["group", "accounts.col.group"],
    ["state", "accounts.col.state"],
    ["game", "accounts.col.game"],
    ["cpu", "accounts.col.cpu"],
    ["ram", "accounts.col.ram"],
    ["last", "accounts.col.lastUsed"],
  ] as const;
  const needsAttention = (a: Account) => a.state === "expired" || (a.ramMb ?? 0) > a.ramLimitMb;
  const FILTERS: Record<Filter, (a: Account) => boolean> = {
    all: () => true,
    playing: (a) => a.state === "playing",
    idle: (a) => a.state === "idle",
    attention: needsAttention,
  };
  const SORT_KEY: Record<Col, (a: Account) => string | number | null> = {
    name: (a) => a.name,
    group: (a) => a.group,
    state: (a) => a.state,
    game: (a) => a.game,
    cpu: (a) => a.cpu,
    ram: (a) => a.ramMb,
    last: (a) => (a.state === "launching" ? -1 : a.lastUsedMin),
  };

  let filter: Filter = $state("all");
  let sort: { col: Col; dir: "ascending" | "descending" } = $state({ col: "name", dir: "ascending" });
  const byName = (n: string) => accounts.find((a) => a.name === n)!.userId;
  const selected = new SvelteSet<number>([byName("FarmBF_01"), byName("FarmBF_02"), byName("FarmBF_04")]);
  let focusedId = $state(byName("FarmBF_01"));
  let anchorId = byName("FarmBF_01");
  const collapsed = new SvelteSet<string>();
  let placeInput: HTMLInputElement | null = $state(null);

  function compare(a: Account, b: Account) {
    const x = SORT_KEY[sort.col](a);
    const y = SORT_KEY[sort.col](b);
    if (x === y) return 0;
    if (x == null) return 1;
    if (y == null) return -1;
    const r = typeof x === "string" ? x.localeCompare(String(y), undefined, { sensitivity: "base" }) : x - Number(y);
    return sort.dir === "ascending" ? r : -r;
  }

  const sections = $derived(
    groups
      .map((g) => ({ ...g, rows: accounts.filter((a) => a.group === g.name && FILTERS[filter](a)).sort(compare) }))
      .filter((s) => s.rows.length),
  );
  const visible = $derived(sections.flatMap((s) => (collapsed.has(s.name) ? [] : s.rows)));
  const counts = $derived({
    all: accounts.length,
    playing: accounts.filter(FILTERS.playing).length,
    idle: accounts.filter(FILTERS.idle).length,
    attention: accounts.filter(needsAttention).length,
  });
  const running = accounts.filter((a) => a.state === "playing" || a.state === "launching").length;
  const expired = accounts.filter((a) => a.state === "expired").length;
  const selectedAccounts = $derived(accounts.filter((a) => selected.has(a.userId)));
  const allChecked = $derived(visible.length > 0 && visible.every((a) => selected.has(a.userId)));
  const someChecked = $derived(!allChecked && visible.some((a) => selected.has(a.userId)));
  const focused = $derived(accounts.find((a) => a.userId === focusedId) ?? null);

  function setSort(col: Col) {
    sort = sort.col === col && sort.dir === "ascending" ? { col, dir: "descending" } : { col, dir: "ascending" };
  }

  function toggle(id: number, on = !selected.has(id)) {
    if (on) selected.add(id);
    else selected.delete(id);
  }

  function selectAll(on: boolean) {
    for (const a of visible) toggle(a.userId, on);
  }

  // Upstream list behaviour: click selects one, Ctrl toggles, Shift extends from the anchor.
  function clickRow(e: MouseEvent, id: number) {
    if ((e.target as HTMLElement).closest("button")) return;
    if (e.shiftKey) {
      const ids = visible.map((a) => a.userId);
      const [i, j] = [ids.indexOf(anchorId), ids.indexOf(id)].sort((p, q) => p - q);
      if (!e.ctrlKey) selected.clear();
      for (const x of ids.slice(Math.max(i, 0), j + 1)) selected.add(x);
    } else if (e.ctrlKey) {
      toggle(id);
      anchorId = id;
    } else {
      selected.clear();
      selected.add(id);
      anchorId = id;
    }
    focusedId = id;
  }

  async function focusRow(id: number) {
    focusedId = id;
    await tick();
    document.querySelector<HTMLElement>(`[data-row="${id}"]`)?.focus();
  }

  function gridKey(e: KeyboardEvent) {
    if ((e.target as HTMLElement).tagName === "BUTTON" && e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const i = visible.findIndex((a) => a.userId === focusedId);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const next = visible[Math.min(Math.max(i + (e.key === "ArrowDown" ? 1 : -1), 0), visible.length - 1)];
      if (!next) return;
      if (e.shiftKey) selected.add(next.userId);
      focusRow(next.userId);
    } else if (e.key === " " && i >= 0) {
      e.preventDefault();
      toggle(focusedId);
      anchorId = focusedId;
    } else if (e.key.toLowerCase() === "a" && e.ctrlKey) {
      e.preventDefault();
      selectAll(true);
    } else if (e.key === "Escape") {
      selected.clear();
    }
  }

  $effect(() => {
    const sel = selectedAccounts;
    palette.context = sel.length
      ? { label: t("palette.selectedChip", { n: sel.length }), avatars: sel.slice(0, 3).map((a) => ({ name: a.name, color: a.color })) }
      : null;
    return () => (palette.context = null);
  });

  $effect(() =>
    registerCommands([
      {
        id: "accounts.join",
        group: "selection",
        icon: "play",
        label: () => t("cmd.join", { game: selectedAccounts[0]?.game ?? "Roblox" }),
        keys: ["Ctrl", "J"],
        disabled: () => selected.size === 0,
        run: () => placeInput?.focus(),
      },
      { id: "accounts.close", group: "selection", icon: "stop", label: () => t("cmd.closeClient"), keys: ["Ctrl", "W"] },
      { id: "accounts.move", group: "selection", icon: "move", label: () => t("cmd.moveGroup"), keys: ["M"], submenu: true },
      { id: "accounts.checkCookie", group: "selection", icon: "shield", label: () => t("cmd.checkCookie"), keys: ["Shift", "C"] },
      { id: "accounts.copyCookie", group: "selection", icon: "copy", label: () => t("cmd.copyCookie"), hint: () => t("palette.needsConfirm") },
    ]),
  );
</script>

<div class="page">
  <main class="main">
    <div class="head">
      <h1>{t("nav.accounts")}</h1>
      <span class="sub">{t("accounts.sub", { total: accounts.length, running })}</span>
      {#if expired}
        <div class="alert">
          <StateGlyph state="expired" />{t("accounts.expiredAlert", { n: expired })}
          <Button variant="raised" size="sm" icon="refresh">{t("accounts.relogin")}</Button>
        </div>
      {/if}
    </div>
    <div class="bar">
      <Tabs
        bind:value={filter}
        label={t("accounts.filterLabel")}
        items={[
          { value: "all", label: t("accounts.tab.all"), count: counts.all },
          { value: "playing", label: t("accounts.tab.playing"), count: counts.playing, glyph: "playing" },
          { value: "idle", label: t("accounts.tab.idle"), count: counts.idle, glyph: "idle" },
          { value: "attention", label: t("accounts.tab.attention"), count: counts.attention, glyph: "expired" },
        ]}
      />
      {#if selected.size}
        <div class="selbar">
          <span class="cnt"><b>{selected.size}</b> {t("accounts.selectedSuffix")}</span>
          <Button icon="stop">{t("accounts.closeClient")}</Button>
          <Button icon="move">{t("accounts.moveGroup")}</Button>
          <IconButton icon="x" label={t("accounts.clearSelection")} onclick={() => selected.clear()} />
        </div>
      {/if}
    </div>

    <Grid cols={COLS} label={t("accounts.listLabel")} onkeydown={gridKey}>
      {#snippet head()}
        <span role="columnheader">
          <Checkbox checked={allChecked} indeterminate={someChecked} label={t("accounts.selectAll")} onCheckedChange={selectAll} />
        </span>
        {#each HEADS as [col, key] (col)}
          <HeadCell num={col === "cpu" || col === "ram"} sort={sort.col === col ? sort.dir : null} onsort={() => setSort(col)}>{t(key)}</HeadCell>
        {/each}
      {/snippet}

      {#each sections as s (s.name)}
        <GroupBand
          name={s.name}
          color={s.color}
          count={s.rows.length}
          collapsed={collapsed.has(s.name)}
          toggleLabel={t("accounts.collapseGroup", { name: s.name })}
          ontoggle={() => (collapsed.has(s.name) ? collapsed.delete(s.name) : collapsed.add(s.name))}
        />
        {#if !collapsed.has(s.name)}
          {#each s.rows as a (a.userId)}
            {@const over = (a.ramMb ?? 0) > a.ramLimitMb}
            <Row selected={selected.has(a.userId)} focused={a.userId === focusedId} data-row={a.userId} onclick={(e) => clickRow(e, a.userId)}>
              <span role="gridcell"><Checkbox checked={selected.has(a.userId)} label={a.name} onCheckedChange={(v) => toggle(a.userId, v)} /></span>
              <span class="who" role="gridcell"><Avatar name={a.name} color={a.color} /><span class="nm priv">{a.name}</span><span class="al">{a.alias}</span></span>
              <span class="t3" role="gridcell">{a.group}</span>
              <span class="st" role="gridcell"><StateGlyph state={a.state} />{t(`state.${a.state}`)}</span>
              <span class:t3={!a.game} role="gridcell">{a.game ?? "—"}</span>
              <span class="num" class:t3={a.cpu == null} role="gridcell">{a.cpu?.toFixed(1) ?? "—"}</span>
              <span class="num" class:t3={a.ramMb == null} role="gridcell">
                {#if over}<span class="ram-hi" title={t("accounts.ramOver", { mb: a.ramLimitMb })}><Icon name="warn" size={12} />{a.ramMb}</span>{:else}{a.ramMb ?? "—"}{/if}
              </span>
              <span class="t3" role="gridcell">
                {#if a.state === "expired"}<Button variant="danger">{t("accounts.login")}</Button>{:else}{ago(a)}{/if}
              </span>
            </Row>
          {/each}
        {/if}
      {:else}
        <p class="empty">{t("accounts.empty")}</p>
      {/each}
    </Grid>
  </main>

  <aside class="aux">
    <JoinPanel selected={selectedAccounts} bind:placeInput />
    <DetailPanel account={focused} position={selectedAccounts.indexOf(focused!) + 1} total={selected.size} />
  </aside>
</div>

<style>
  .page {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 316px;
    min-height: 0;
  }
  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 14px 20px 0;
  }
  h1 {
    font: 590 20px/28px var(--disp);
    letter-spacing: -0.015em;
  }
  .sub {
    color: var(--t3);
    font-variant-numeric: tabular-nums;
    align-self: baseline;
    padding-top: 2px;
  }
  .alert {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--t2);
    font-size: 12.5px;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 10px 20px 10px 18px;
  }
  .selbar {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 2px;
    font-size: 12.5px;
    color: var(--t2);
  }
  .cnt {
    padding-right: 6px;
  }
  .cnt b {
    color: var(--clay-text);
    font-weight: 590;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .nm {
    font-weight: 510;
    color: var(--t1);
    flex: none;
  }
  .al {
    color: var(--t3);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .st {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--t2);
  }
  .ram-hi {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--warn);
    font-weight: 590;
  }
  .empty {
    padding: 32px 20px;
    color: var(--t2);
    text-align: center;
  }
  .aux {
    border-left: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }
</style>
