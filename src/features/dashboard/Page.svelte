<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";
  import { ContextMenu, DropdownMenu } from "bits-ui";
  import { t, type Key } from "../../lib/i18n/index.svelte";
  import { errorText } from "../../lib/errors";
  import { registerCommands } from "../../lib/commands.svelte";
  import { showError, showInfo } from "../../lib/toast.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Dialog from "../../lib/ui/Dialog.svelte";
  import Icon from "../../lib/ui/Icon.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Prompt from "../../lib/ui/Prompt.svelte";
  import StateGlyph, { type AccountState } from "../../lib/ui/StateGlyph.svelte";
  import Avatar from "../../lib/ui/Avatar.svelte";
  import Grid from "../../lib/ui/table/Grid.svelte";
  import HeadCell from "../../lib/ui/table/HeadCell.svelte";
  import Row from "../../lib/ui/table/Row.svelte";
  import Checkbox from "../../lib/ui/table/Checkbox.svelte";
  import { accounts } from "../accounts/store.svelte";
  import { swatch } from "../accounts/format";
  import CpuPicker from "./CpuPicker.svelte";
  import RulesDialog from "./RulesDialog.svelte";
  import WatcherPanel from "./WatcherPanel.svelte";
  import { PRIORITIES, allCpus, control, procs, watchList, type Client, type ClientState, type Control, type Priority } from "./procs.svelte";
  import { fmtUptime, gb, mb } from "./format";

  type Col = "account" | "pid" | "cpu" | "ram" | "title" | "uptime" | "state";
  const COLS = "40px minmax(0,1.3fr) 72px 68px 84px minmax(0,1fr) 84px 128px";
  const HEADS: [Col, Key][] = [
    ["account", "procs.col.account"],
    ["pid", "procs.col.pid"],
    ["cpu", "procs.col.cpu"],
    ["ram", "procs.col.ram"],
    ["title", "procs.col.title"],
    ["uptime", "procs.col.uptime"],
    ["state", "procs.col.state"],
  ];
  const NUM: Col[] = ["pid", "cpu", "ram", "uptime"];
  const GLYPH: Record<ClientState, AccountState> = { starting: "launching", running: "playing", minimized: "idle", hidden: "idle", notResponding: "expired" };

  const nameOf = (c: Client) => accounts.list.find((a) => a.userId === c.accountId)?.username ?? null;
  const SORT: Record<Col, (c: Client) => string | number> = {
    account: (c) => nameOf(c) ?? "~",
    pid: (c) => c.pid,
    cpu: (c) => c.cpuPct,
    ram: (c) => c.ramBytes,
    title: (c) => c.title,
    uptime: (c) => -c.startedAt,
    state: (c) => c.state,
  };

  let sort: { col: Col | null; dir: "ascending" | "descending" } = $state({ col: null, dir: "descending" });
  const picked = new SvelteSet<number>();
  let menuPids: number[] = $state([]);

  function compare(a: Client, b: Client) {
    if (!sort.col) return a.startedAt - b.startedAt || a.pid - b.pid;
    const [x, y] = [SORT[sort.col](a), SORT[sort.col](b)];
    const r = typeof x === "string" ? x.localeCompare(String(y)) : x - Number(y);
    return sort.dir === "ascending" ? r : -r;
  }
  function setSort(col: Col) {
    if (sort.col !== col) sort = { col, dir: "descending" };
    else if (sort.dir === "descending") sort = { col, dir: "ascending" };
    else sort = { col: null, dir: "descending" };
  }

  const rows = $derived([...procs.list].sort(compare));
  const now = $derived.by(() => {
    void procs.list;
    return Date.now() / 1000;
  });
  const selectedPids = $derived(rows.filter((c) => picked.has(c.pid)).map((c) => c.pid));
  const allChecked = $derived(rows.length > 0 && selectedPids.length === rows.length);
  const totals = $derived({ cpu: rows.reduce((s, c) => s + c.cpuPct, 0), ram: rows.reduce((s, c) => s + c.ramBytes, 0) });

  // Ticks run only while this page is on screen.
  $effect(() => {
    let stop: (() => void) | null = null;
    let gone = false;
    watchList()
      .then((s) => (gone ? s() : (stop = s)))
      .catch((e) => showError("procs.loadFailed", { message: errorText(e, "procs") }));
    return () => {
      gone = true;
      stop?.();
    };
  });

  async function act(pids: number[], c: Control) {
    if (!pids.length) return;
    try {
      const failed = await control(pids, c);
      if (failed.length) showError("procs.failed", { message: `${failed.length}/${pids.length}: ${errorText(failed[0].error, "procs")}` });
      else showInfo("procs.done", { n: pids.length });
    } catch (e) {
      showError("procs.failed", { message: errorText(e, "procs") });
    }
  }

  let closeOpen = $state(false);
  let closePids: number[] = $state([]);
  function askClose(pids: number[]) {
    if (!pids.length) return;
    closePids = pids;
    closeOpen = true;
  }

  let affinityOpen = $state(false);
  let affinityPids: number[] = $state([]);
  let mask = $state(0);
  function askAffinity(pids: number[]) {
    if (!pids.length) return;
    affinityPids = pids;
    mask = allCpus(procs.status.cpus);
    affinityOpen = true;
  }

  let rulesOpen = $state(false);
  let rulesIds: number[] = $state([]);
  function openRules(pids: number[]) {
    const ids = [...new Set(rows.filter((c) => pids.includes(c.pid) && c.accountId != null).map((c) => c.accountId as number))];
    if (!ids.length) return showError("procs.failed", { message: t("procs.noAccount") });
    rulesIds = ids;
    rulesOpen = true;
  }

  const priority = (pids: number[], p: Priority) => act(pids, { kind: "priority", priority: p });

  function menuRow(pid: number) {
    if (!picked.has(pid)) {
      picked.clear();
      picked.add(pid);
    }
    menuPids = [...selectedPids];
  }

  $effect(() =>
    registerCommands([
      { id: "procs.minimize", group: "selection", icon: "minus", label: () => t("procs.cmd.minimize"), disabled: () => !selectedPids.length, run: () => act(selectedPids, { kind: "window", cmd: "minimize" }) },
      { id: "procs.hide", group: "selection", icon: "eyeoff", label: () => t("procs.cmd.hide"), disabled: () => !selectedPids.length, run: () => act(selectedPids, { kind: "window", cmd: "hide" }) },
      { id: "procs.show", group: "selection", icon: "play", label: () => t("procs.cmd.show"), disabled: () => !selectedPids.length, run: () => act(selectedPids, { kind: "window", cmd: "show" }) },
      { id: "procs.trim", group: "selection", icon: "refresh", label: () => t("procs.cmd.trim"), disabled: () => !selectedPids.length, run: () => act(selectedPids, { kind: "trim" }) },
      { id: "procs.affinity", group: "selection", icon: "gauge", label: () => t("procs.cmd.affinity"), submenu: true, disabled: () => !selectedPids.length, run: () => askAffinity(selectedPids) },
      { id: "procs.rules", group: "selection", icon: "shield", label: () => t("procs.cmd.rules"), submenu: true, disabled: () => !selectedPids.length, run: () => openRules(selectedPids) },
      {
        id: "procs.close",
        group: "selection",
        icon: "stop",
        label: () => t("procs.cmd.close"),
        hint: () => t("palette.needsConfirm"),
        disabled: () => !selectedPids.length,
        run: () => askClose(selectedPids),
      },
    ]),
  );
</script>

<div class="page">
  <main class="main">
    <div class="head">
      <h1>{t("nav.dashboard")}</h1>
      <span class="sub">{t("procs.sub", { n: rows.length, cpu: totals.cpu.toFixed(1), ram: gb(totals.ram, 2) })}</span>
    </div>
    <div class="bar">
      {#if selectedPids.length}
        <div class="selbar">
          <span class="cnt"><b>{selectedPids.length}</b> {t("procs.selected")}</span>
          <DropdownMenu.Root>
            <DropdownMenu.Trigger>
              {#snippet child({ props })}<Button {...props} icon="gauge">{t("procs.priority")}</Button>{/snippet}
            </DropdownMenu.Trigger>
            <DropdownMenu.Portal>
              <DropdownMenu.Content class="menu" sideOffset={4}>
                {#each PRIORITIES as p (p)}
                  <DropdownMenu.Item class="mi" onSelect={() => priority(selectedPids, p)}>{t(`procs.priority.${p}`)}</DropdownMenu.Item>
                {/each}
              </DropdownMenu.Content>
            </DropdownMenu.Portal>
          </DropdownMenu.Root>
          <Button icon="gauge" onclick={() => askAffinity(selectedPids)}>{t("procs.affinity")}</Button>
          <Button icon="minus" onclick={() => act(selectedPids, { kind: "window", cmd: "minimize" })}>{t("procs.minimize")}</Button>
          <Button icon="eyeoff" onclick={() => act(selectedPids, { kind: "window", cmd: "hide" })}>{t("procs.hide")}</Button>
          <Button icon="play" onclick={() => act(selectedPids, { kind: "window", cmd: "show" })}>{t("procs.show")}</Button>
          <Button icon="refresh" onclick={() => act(selectedPids, { kind: "trim" })}>{t("procs.trim")}</Button>
          <Button icon="shield" onclick={() => openRules(selectedPids)}>{t("procs.rules")}</Button>
          <Button icon="stop" onclick={() => askClose(selectedPids)}>{t("procs.close")}</Button>
          <IconButton icon="x" label={t("accounts.clearSelection")} onclick={() => picked.clear()} />
        </div>
      {/if}
    </div>

    {#if rows.length === 0}
      <div class="blank">
        <Icon name="gauge" size={18} />
        <h2>{t("procs.emptyTitle")}</h2>
        <p>{t("procs.emptyText")}</p>
      </div>
    {:else}
      <ContextMenu.Root>
        <ContextMenu.Trigger class="ctx-area">
          <Grid cols={COLS} label={t("procs.listLabel")}>
            {#snippet head()}
              <span role="columnheader">
                <Checkbox
                  checked={allChecked}
                  indeterminate={!allChecked && selectedPids.length > 0}
                  label={t("accounts.selectAll")}
                  onCheckedChange={(v) => (v ? rows.forEach((c) => picked.add(c.pid)) : picked.clear())}
                />
              </span>
              {#each HEADS as [col, key] (col)}
                <HeadCell num={NUM.includes(col)} sort={sort.col === col ? sort.dir : null} onsort={() => setSort(col)}>{t(key)}</HeadCell>
              {/each}
            {/snippet}
            {#each rows as c (c.pid)}
              {@const name = nameOf(c)}
              <Row
                selected={picked.has(c.pid)}
                data-pid={c.pid}
                onclick={(e) => {
                  if ((e.target as HTMLElement).closest("button")) return;
                  if (!e.ctrlKey) picked.clear();
                  picked.has(c.pid) ? picked.delete(c.pid) : picked.add(c.pid);
                }}
                oncontextmenu={() => menuRow(c.pid)}
              >
                <span role="gridcell"><Checkbox checked={picked.has(c.pid)} label={String(c.pid)} onCheckedChange={(v) => (v ? picked.add(c.pid) : picked.delete(c.pid))} /></span>
                <span class="who" role="gridcell">
                  {#if name}
                    <Avatar name={name} color={swatch(c.accountId ?? 0)} src={accounts.headshots[c.accountId ?? 0]} />
                    <span class="nm priv">{name}</span>
                  {:else}
                    <span class="t3">{t("procs.unknown")}</span>
                  {/if}
                </span>
                <span class="num t3" role="gridcell">{c.pid}</span>
                <span class="num" role="gridcell">{c.cpuPct.toFixed(1)}</span>
                <span class="num" role="gridcell">{mb(c.ramBytes)}</span>
                <span class="t3" role="gridcell" title={c.title}>{c.title || "—"}</span>
                <span class="num t3" role="gridcell">{fmtUptime(now - c.startedAt)}</span>
                <span class="st" role="gridcell"><StateGlyph state={GLYPH[c.state]} />{t(`procs.state.${c.state}`)}</span>
              </Row>
            {/each}
          </Grid>
        </ContextMenu.Trigger>
        <ContextMenu.Portal>
          <ContextMenu.Content class="menu">
            <ContextMenu.Sub>
              <ContextMenu.SubTrigger class="mi"><Icon name="gauge" />{t("procs.priority")}<span class="k"><Icon name="right" size={11} /></span></ContextMenu.SubTrigger>
              <ContextMenu.SubContent class="menu">
                {#each PRIORITIES as p (p)}
                  <ContextMenu.Item class="mi" onSelect={() => priority(menuPids, p)}>{t(`procs.priority.${p}`)}</ContextMenu.Item>
                {/each}
              </ContextMenu.SubContent>
            </ContextMenu.Sub>
            <ContextMenu.Item class="mi" onSelect={() => askAffinity(menuPids)}><Icon name="gauge" />{t("procs.affinity")}…</ContextMenu.Item>
            <ContextMenu.Separator class="sep" />
            <ContextMenu.Item class="mi" onSelect={() => act(menuPids, { kind: "window", cmd: "minimize" })}><Icon name="minus" />{t("procs.minimize")}</ContextMenu.Item>
            <ContextMenu.Item class="mi" onSelect={() => act(menuPids, { kind: "window", cmd: "hide" })}><Icon name="eyeoff" />{t("procs.hide")}</ContextMenu.Item>
            <ContextMenu.Item class="mi" onSelect={() => act(menuPids, { kind: "window", cmd: "show" })}><Icon name="play" />{t("procs.show")}</ContextMenu.Item>
            <ContextMenu.Item class="mi" onSelect={() => act(menuPids, { kind: "trim" })}><Icon name="refresh" />{t("procs.trim")}</ContextMenu.Item>
            <ContextMenu.Item class="mi" onSelect={() => openRules(menuPids)}><Icon name="shield" />{t("procs.rules")}…</ContextMenu.Item>
            <ContextMenu.Separator class="sep" />
            <ContextMenu.Item class="mi crit" onSelect={() => askClose(menuPids)}><Icon name="stop" />{t("procs.close")}<span class="k">{t("palette.needsConfirm")}</span></ContextMenu.Item>
          </ContextMenu.Content>
        </ContextMenu.Portal>
      </ContextMenu.Root>
    {/if}
  </main>
  <aside class="aux"><WatcherPanel /></aside>
</div>

<Prompt
  bind:open={closeOpen}
  title={t("procs.closeTitle", { n: closePids.length })}
  text={t("procs.closeText")}
  confirmLabel={t("procs.close")}
  danger
  onconfirm={() => act(closePids, { kind: "close" })}
/>
<Dialog bind:open={affinityOpen} title={t("procs.affinityTitle", { n: affinityPids.length })} text={t("procs.affinityText")}>
  <CpuPicker cpus={procs.status.cpus} bind:mask />
  <div class="acts">
    <Button onclick={() => (affinityOpen = false)}>{t("dialog.cancel")}</Button>
    <Button
      variant="primary"
      disabled={mask === 0}
      onclick={() => {
        affinityOpen = false;
        act(affinityPids, { kind: "affinity", mask });
      }}>{t("procs.apply")}</Button
    >
  </div>
</Dialog>
<RulesDialog bind:open={rulesOpen} ids={rulesIds} />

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
  .bar {
    display: flex;
    align-items: center;
    min-height: 48px;
    padding: 10px 20px 10px 18px;
  }
  .selbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 2px;
    font-size: 12.5px;
    color: var(--t2);
  }
  .cnt {
    padding-right: 6px;
    white-space: nowrap;
  }
  .cnt b {
    color: var(--clay-text);
    font-weight: 590;
  }
  .main :global(.ctx-area) {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .nm {
    font-weight: 510;
    color: var(--t1);
  }
  .st {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--t2);
  }
  .blank {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 0 20px 64px;
    color: var(--t3);
    text-align: center;
  }
  .blank h2 {
    font: 590 15px/22px var(--disp);
    color: var(--t1);
  }
  .blank p {
    color: var(--t2);
    max-width: 52ch;
  }
  .aux {
    border-left: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: auto;
  }
</style>
