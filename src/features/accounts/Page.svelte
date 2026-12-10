<script lang="ts" module>
  import { accounts, selected, type Account } from "./store.svelte";

  type Dialog = { kind: "description" | "move" | "copyCookie" | "delete"; ids: number[] };
  // Module state so the sidebar can open this page's dialogs through `openMove`.
  let dialog: Dialog | null = $state(null);
  let dialogOpen = $state(false);
  let dialogValue = $state("");

  const byId = (id: number | null): Account | null => accounts.list.find((a) => a.userId === id) ?? null;

  function openDialog(kind: Dialog["kind"], ids: number[]) {
    if (!ids.length) return;
    dialog = { kind, ids };
    dialogValue = kind === "description" ? (byId(ids[0])?.description ?? "") : kind === "move" ? (byId(ids[0])?.group ?? "") : "";
    dialogOpen = true;
  }

  /** Opens "move to group" for the current selection (sidebar "+"). */
  export function openMove() {
    openDialog("move", [...selected]);
  }
</script>

<script lang="ts">
  import { tick, untrack } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { ContextMenu } from "bits-ui";
  import { t } from "../../lib/i18n/index.svelte";
  import { registerCommands, palette } from "../../lib/commands.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Icon, { type IconName } from "../../lib/ui/Icon.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import Kbd from "../../lib/ui/Kbd.svelte";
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
  import Prompt from "../../lib/ui/Prompt.svelte";
  import QuickLoginDialog from "./QuickLoginDialog.svelte";
  import UtilsDialog from "./UtilsDialog.svelte";
  import BulkDialog from "./BulkDialog.svelte";
  import { bulk } from "./utils.svelte";
  import { login, openAdd } from "./AddMenu.svelte";
  import { ALIAS_MAX, DESCRIPTION_MAX, browserOpen, copyCookie, copyText, drag, loadHeadshots, loginOpen, refresh, remove, reorder, setGroup, update, view } from "./store.svelte";
  import { AGING_DAYS, minutesAgo, minutesSince, swatch } from "./format";
  import { showInfo } from "../../lib/toast.svelte";
  import { settings } from "../../lib/settings.svelte";
  import { IN_GAME, PRESENCE, presence } from "./presence.svelte";

  type Filter = "all" | "playing" | "idle" | "attention";
  type Col = "name" | "group" | "state" | "game" | "cpu" | "ram" | "robux" | "rap" | "last";

  const COLS = "40px minmax(0,1fr) 96px 128px 96px 52px 78px 64px 84px 112px";
  const HEADS = [
    ["name", "accounts.col.account"],
    ["group", "accounts.col.group"],
    ["state", "accounts.col.state"],
    ["game", "accounts.col.game"],
    ["cpu", "accounts.col.cpu"],
    ["ram", "accounts.col.ram"],
    ["robux", "accounts.col.robux"],
    ["rap", "accounts.col.rap"],
    ["last", "accounts.col.lastUsed"],
  ] as const;
  const NUM_COLS: Col[] = ["cpu", "ram", "robux", "rap"];
  /** Roblox presence of `a` while presence is on (upstream `ShowPresence`); `undefined` = not read. */
  const presenceOf = (a: Account) => (settings.accounts.show_presence ? presence.byId.get(a.userId) : undefined);
  // "playing" = in game per Roblox presence; "attention" = cookie marked invalid.
  const FILTERS: Record<Filter, (a: Account) => boolean> = {
    all: () => true,
    playing: (a) => presenceOf(a)?.userPresenceType === IN_GAME,
    idle: (a) => a.valid && presenceOf(a)?.userPresenceType !== IN_GAME,
    attention: (a) => !a.valid,
  };
  const SORT_KEY: Partial<Record<Col, (a: Account) => string | number | null>> = {
    name: (a) => a.username,
    group: (a) => a.groupTitle,
    // Expired first, then offline < online < in game < Studio.
    state: (a) => (a.valid ? 1 + (presenceOf(a)?.userPresenceType ?? 0) : 0),
    game: (a) => presenceOf(a)?.lastLocation || null,
    robux: (a) => a.robux,
    rap: (a) => bulk.rows.get(a.userId)?.rap ?? null,
    last: (a) => minutesSince(a.lastUse),
  };

  let filter: Filter = $state("all");
  let query = $state("");
  /** `null` = manual order (drag to reorder). */
  let sort: { col: Col | null; dir: "ascending" | "descending" } = $state({ col: null, dir: "ascending" });
  let focusedId: number | null = $state(null);
  let anchorId: number | null = null;
  const collapsed = new SvelteSet<string>();
  let searchInput: HTMLInputElement | null = $state(null);

  let editing: number | null = $state(null);
  let editValue = $state("");
  let menuIds: number[] = $state([]);
  let dropRow: number | null = $state(null);
  let dropBand: string | null = $state(null);

  function compare(a: Account, b: Account) {
    const key = sort.col && SORT_KEY[sort.col];
    if (!key) return a.order - b.order;
    const x = key(a);
    const y = key(b);
    if (x === y) return a.order - b.order;
    if (x == null) return 1;
    if (y == null) return -1;
    const r = typeof x === "string" ? x.localeCompare(String(y), undefined, { sensitivity: "base" }) : x - Number(y);
    return sort.dir === "ascending" ? r : -r;
  }

  function matches(a: Account) {
    const q = query.trim().toLowerCase();
    if (!q) return true;
    return [a.username, a.alias, a.displayName ?? "", a.groupTitle, a.description, String(a.userId)].some((s) => s.toLowerCase().includes(q));
  }

  const shown = $derived(accounts.list.filter((a) => FILTERS[filter](a) && matches(a) && (view.group == null || a.group === view.group)));
  const sections = $derived.by(() => {
    const by = new Map<string, Account[]>();
    for (const a of shown) {
      const rows = by.get(a.group);
      if (rows) rows.push(a);
      else by.set(a.group, [a]);
    }
    return [...by.values()]
      .map((rows) => ({ name: rows[0].group, title: rows[0].groupTitle, rank: rows[0].groupRank, color: swatch(rows[0].group), rows: rows.sort(compare) }))
      .sort((p, q) => p.rank - q.rank || p.title.localeCompare(q.title) || p.name.localeCompare(q.name));
  });
  const allGroups = $derived([...new Set(accounts.list.map((a) => a.group))]);
  const visible = $derived(sections.flatMap((s) => (collapsed.has(s.name) ? [] : s.rows)));
  const counts = $derived({
    all: accounts.list.length,
    playing: accounts.list.filter(FILTERS.playing).length,
    idle: accounts.list.filter(FILTERS.idle).length,
    attention: accounts.list.filter(FILTERS.attention).length,
  });
  const selectedAccounts = $derived(accounts.list.filter((a) => selected.has(a.userId)));
  const selectedIds = $derived(selectedAccounts.map((a) => a.userId));
  const allChecked = $derived(visible.length > 0 && visible.every((a) => selected.has(a.userId)));
  const someChecked = $derived(!allChecked && visible.some((a) => selected.has(a.userId)));
  const focused = $derived(byId(focusedId));

  function setSort(col: Col) {
    if (sort.col !== col) sort = { col, dir: "ascending" };
    else if (sort.dir === "ascending") sort = { col, dir: "descending" };
    else sort = { col: null, dir: "ascending" };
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
    if ((e.target as HTMLElement).closest("button, input")) return;
    if (e.shiftKey && anchorId != null) {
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

  /** Right click keeps a multi-selection that holds the row, otherwise selects just that row. */
  function menuRow(id: number) {
    if (!selected.has(id)) {
      selected.clear();
      selected.add(id);
      anchorId = id;
    }
    focusedId = id;
    menuIds = [...selectedIds];
  }

  async function focusRow(id: number) {
    focusedId = id;
    await tick();
    document.querySelector<HTMLElement>(`[data-row="${id}"]`)?.focus();
  }

  /** Palette search result: clears filters so the row is on screen, then selects it. */
  function reveal(a: Account) {
    query = "";
    filter = "all";
    view.group = null;
    collapsed.delete(a.group);
    selected.clear();
    selected.add(a.userId);
    anchorId = a.userId;
    focusRow(a.userId);
  }

  function gridKey(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    if (el.tagName === "INPUT") return;
    if (el.tagName === "BUTTON" && e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const i = visible.findIndex((a) => a.userId === focusedId);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const next = visible[Math.min(Math.max(i + (e.key === "ArrowDown" ? 1 : -1), 0), visible.length - 1)];
      if (!next) return;
      if (e.shiftKey) selected.add(next.userId);
      focusRow(next.userId);
    } else if (e.key === " " && focusedId != null) {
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

  function startEdit(id: number | null) {
    const a = byId(id);
    if (!a) return;
    collapsed.delete(a.group);
    editing = a.userId;
    editValue = a.alias;
  }

  function endEdit(save: boolean) {
    const id = editing;
    editing = null;
    if (save && id != null && editValue !== byId(id)?.alias) update(id, { alias: editValue.trim() });
    if (id != null) focusRow(id);
  }

  const focusSelect = (el: HTMLInputElement) => {
    el.focus();
    el.select();
  };

  function confirmDialog(value: string) {
    if (!dialog) return;
    const { kind, ids } = dialog;
    if (kind === "description") update(ids[0], { description: value });
    else if (kind === "move") setGroup(ids, value);
    else if (kind === "copyCookie") copyCookie(ids[0]);
    else remove(ids);
  }

  const dialogProps = $derived.by(() => {
    if (!dialog) return null;
    const n = dialog.ids.length;
    const name = byId(dialog.ids[0])?.username ?? "";
    switch (dialog.kind) {
      case "description":
        return { title: t("accounts.dlg.description", { name }), field: "textarea" as const, max: DESCRIPTION_MAX, confirmLabel: t("dialog.save") };
      case "move":
        return { title: t("accounts.dlg.move", { n }), text: t("accounts.dlg.moveText"), field: "input" as const, suggestions: allGroups, confirmLabel: t("accounts.dlg.moveConfirm") };
      case "copyCookie":
        return { title: t("accounts.dlg.copyCookie", { name }), text: t("accounts.dlg.copyCookieText"), confirmLabel: t("accounts.dlg.copyCookieConfirm"), danger: true };
      case "delete":
        return { title: t("accounts.dlg.delete", { n }), text: t("accounts.dlg.deleteText"), confirmLabel: t("accounts.dlg.deleteConfirm"), danger: true };
    }
  });

  // Drag rows: onto a row = reorder (and adopt its group), onto a group band or sidebar group = move.
  function dragStart(e: DragEvent, id: number) {
    if (!selected.has(id)) {
      selected.clear();
      selected.add(id);
      anchorId = id;
    }
    focusedId = id;
    drag.ids = visible.filter((a) => selected.has(a.userId)).map((a) => a.userId);
    e.dataTransfer?.setData("text/plain", drag.ids.join(","));
    if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
  }

  function dragEnd() {
    drag.ids = [];
    dropRow = null;
    dropBand = null;
  }

  async function dropOnRow(target: Account) {
    const ids = drag.ids.filter((id) => id !== target.userId);
    dragEnd();
    if (!ids.length) return;
    const moving = ids.filter((id) => byId(id)?.group !== target.group);
    if (moving.length) await setGroup(moving, target.group);
    const rest = accounts.list.map((a) => a.userId).filter((id) => !ids.includes(id));
    rest.splice(rest.indexOf(target.userId), 0, ...ids);
    await reorder(rest);
    sort = { col: null, dir: "ascending" };
  }

  function dropOnBand(group: string) {
    const ids = drag.ids;
    dragEnd();
    if (ids.length) setGroup(ids, group);
  }

  const over = (e: DragEvent) => {
    if (!drag.ids.length) return false;
    e.preventDefault();
    return true;
  };

  let quickOpen = $state(false);
  let quickId: number | null = $state(null);
  let refreshing = $state(false);
  let utilsOpen = $state(false);
  let utilsId: number | null = $state(null);
  let bulkOpen = $state(false);
  let bulkIds: number[] = $state([]);

  function openUtils(id: number | null) {
    if (id == null) return;
    utilsId = id;
    utilsOpen = true;
  }

  function openBulk(ids: number[]) {
    if (!ids.length) return;
    bulkIds = ids;
    bulkOpen = true;
  }

  function openQuick(id: number | null) {
    if (id == null) return;
    quickId = id;
    quickOpen = true;
  }

  async function doRefresh(ids: number[]) {
    if (!ids.length || refreshing) return;
    refreshing = true;
    const r = await refresh(ids);
    refreshing = false;
    if (r) showInfo("accounts.refreshed", { n: r.updated, invalid: r.invalid.length, failed: r.failed.length });
  }

  /** Triage key 2: focus the next account that needs attention (wraps). */
  function skipAttention() {
    const queue = visible.filter(FILTERS.attention);
    const next = queue[queue.findIndex((a) => a.userId === focusedId) + 1] ?? queue[0];
    if (!next || next.userId === focusedId) return;
    selected.clear();
    selected.add(next.userId);
    anchorId = next.userId;
    focusRow(next.userId);
  }

  const needsLogin = () => focused == null || focused.valid;

  // Headshots for every listed account; the backend caches them for 24 h, so this is cheap after the first run.
  $effect(() => {
    const ids = accounts.list.map((a) => a.userId);
    untrack(() => loadHeadshots(ids)); // reads/writes accounts.headshots: must not re-run this effect
  });

  $effect(() => {
    const sel = selectedAccounts;
    palette.context = sel.length
      ? { label: t("palette.selectedChip", { n: sel.length }), avatars: sel.slice(0, 3).map((a) => ({ name: a.username, color: swatch(a.userId) })) }
      : null;
    return () => (palette.context = null);
  });

  $effect(() =>
    registerCommands([
      { id: "accounts.close", group: "selection", icon: "stop", label: () => t("cmd.closeClient"), keys: ["Ctrl", "W"] },
      {
        id: "accounts.move",
        group: "selection",
        icon: "move",
        label: () => t("cmd.moveGroup"),
        keys: ["M"],
        submenu: true,
        disabled: () => selected.size === 0,
        run: () => openDialog("move", selectedIds),
      },
      {
        id: "accounts.rename",
        group: "selection",
        icon: "note",
        label: () => t("cmd.rename"),
        keys: ["F2"],
        disabled: () => focusedId == null,
        run: () => startEdit(focusedId),
      },
      {
        id: "accounts.refresh",
        group: "selection",
        icon: "refresh",
        label: () => t("cmd.refresh"),
        keys: ["Shift", "C"],
        disabled: () => selected.size === 0 || refreshing,
        run: () => doRefresh(selectedIds),
      },
      { id: "accounts.browser", group: "selection", icon: "globe", label: () => t("cmd.openBrowser"), disabled: () => focusedId == null, run: () => focusedId != null && browserOpen(focusedId) },
      { id: "accounts.quickLogin", group: "selection", icon: "shield", label: () => t("cmd.quickLogin"), disabled: () => focusedId == null, run: () => openQuick(focusedId) },
      { id: "accounts.utils", group: "selection", icon: "gear", label: () => t("cmd.utils"), disabled: () => focusedId == null, run: () => openUtils(focusedId) },
      { id: "accounts.bulk", group: "selection", icon: "gauge", label: () => t("cmd.bulk"), disabled: () => selected.size === 0 || bulk.running, run: () => openBulk(selectedIds) },
      { id: "accounts.relogin", group: "selection", icon: "globe", label: () => t("cmd.relogin"), keys: ["1"], disabled: needsLogin, run: () => focusedId != null && loginOpen(focusedId) },
      { id: "accounts.skip", group: "selection", icon: "right", label: () => t("cmd.skipAttention"), keys: ["2"], disabled: needsLogin, run: skipAttention },
      {
        id: "accounts.copyCookie",
        group: "selection",
        icon: "copy",
        label: () => t("cmd.copyCookie"),
        hint: () => t("palette.needsConfirm"),
        disabled: () => focusedId == null,
        run: () => focusedId != null && openDialog("copyCookie", [focusedId]),
      },
      {
        id: "accounts.delete",
        group: "selection",
        icon: "x",
        label: () => t("cmd.delete"),
        keys: ["Delete"],
        disabled: () => selected.size === 0,
        run: () => openDialog("delete", selectedIds),
      },
      { id: "accounts.search", group: "app", icon: "search", label: () => t("cmd.filter"), keys: ["Ctrl", "F"], run: () => searchInput?.focus() },
    ]),
  );

  // Ctrl+K finds accounts too: each one is a palette entry that reveals its row.
  $effect(() =>
    registerCommands(
      accounts.list.map((a) => ({
        id: `account.${a.userId}`,
        group: "accounts" as const,
        icon: "users" as IconName,
        label: () => (a.alias ? `${a.username} · ${a.alias}` : a.username),
        run: () => reveal(a),
      })),
    ),
  );
</script>

<div class="page">
  <main class="main">
    <div class="head">
      <h1>{t("nav.accounts")}</h1>
      <span class="sub">{t("accounts.sub", { total: accounts.list.length, running: 0 })}</span>
    </div>

    {#if accounts.status.state === "failed"}
      <div class="blank" role="alert">
        <Icon name="warn" size={18} />
        <h2>{t("accounts.failedTitle")}</h2>
        <p>{t("accounts.failedText", { msg: accounts.status.error?.message ?? "", path: accounts.status.path })}</p>
      </div>
    {:else if accounts.status.state === "open" && accounts.list.length === 0}
      <div class="blank">
        <Icon name="users" size={18} />
        <h2>{t("accounts.emptyTitle")}</h2>
        <p>{t("accounts.emptyText")}</p>
        <div class="blank-acts">
          <Button variant="primary" icon="globe" onclick={login}>{t("add.login")}</Button>
          <Button variant="raised" icon="copy" onclick={() => openAdd("cookies")}>{t("add.paste")}</Button>
          <Button variant="raised" icon="note" onclick={() => openAdd("import")}>{t("accounts.importOld")}</Button>
        </div>
      </div>
    {:else}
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
        {#if view.group != null}
          <Button size="sm" variant="raised" icon="x" onclick={() => (view.group = null)}>{accounts.list.find((a) => a.group === view.group)?.groupTitle ?? view.group}</Button>
        {/if}
        <div class="find">
          <Input icon="search" bind:value={query} bind:ref={searchInput} placeholder={t("accounts.search")} aria-label={t("accounts.search")} />
        </div>
        {#if selected.size}
          <div class="selbar">
            <span class="cnt"><b>{selected.size}</b> {t("accounts.selectedSuffix")}</span>
            <Button icon="refresh" disabled={refreshing} onclick={() => doRefresh(selectedIds)}>{t("accounts.refresh")}</Button>
            <Button icon="gauge" onclick={() => openBulk(selectedIds)}>{t("accounts.bulk")}</Button>
            <Button icon="move" onclick={() => openDialog("move", selectedIds)}>{t("accounts.moveGroup")}</Button>
            <Button icon="x" onclick={() => openDialog("delete", selectedIds)}>{t("accounts.delete")}</Button>
            <IconButton icon="x" label={t("accounts.clearSelection")} onclick={() => selected.clear()} />
          </div>
        {/if}
      </div>

      <ContextMenu.Root>
        <ContextMenu.Trigger class="ctx-area">
          <Grid cols={COLS} label={t("accounts.listLabel")} onkeydown={gridKey}>
            {#snippet head()}
              <span role="columnheader">
                <Checkbox checked={allChecked} indeterminate={someChecked} label={t("accounts.selectAll")} onCheckedChange={selectAll} />
              </span>
              {#each HEADS as [col, key] (col)}
                <HeadCell num={NUM_COLS.includes(col)} sort={sort.col === col ? sort.dir : null} onsort={SORT_KEY[col] ? () => setSort(col) : undefined}>{t(key)}</HeadCell>
              {/each}
            {/snippet}

            {#each sections as s (s.name)}
              <GroupBand
                name={s.title}
                color={s.color}
                count={s.rows.length}
                collapsed={collapsed.has(s.name)}
                toggleLabel={t("accounts.collapseGroup", { name: s.title })}
                ontoggle={() => (collapsed.has(s.name) ? collapsed.delete(s.name) : collapsed.add(s.name))}
                data-drop={dropBand === s.name ? "into" : undefined}
                ondragover={(e) => over(e) && (dropBand = s.name)}
                ondragleave={() => dropBand === s.name && (dropBand = null)}
                ondrop={(e) => {
                  e.preventDefault();
                  dropOnBand(s.name);
                }}
              />
              {#if !collapsed.has(s.name)}
                {#each s.rows as a (a.userId)}
                  {@const last = minutesSince(a.lastUse)}
                  {@const b = bulk.rows.get(a.userId)}
                  {@const p = presenceOf(a)}
                  <Row
                    selected={selected.has(a.userId)}
                    focused={a.userId === focusedId}
                    data-row={a.userId}
                    data-drop={dropRow === a.userId ? "before" : undefined}
                    draggable={editing !== a.userId}
                    onclick={(e) => clickRow(e, a.userId)}
                    oncontextmenu={() => menuRow(a.userId)}
                    ondragstart={(e) => dragStart(e, a.userId)}
                    ondragend={dragEnd}
                    ondragover={(e) => over(e) && (dropRow = drag.ids.includes(a.userId) ? null : a.userId)}
                    ondrop={(e) => {
                      e.preventDefault();
                      dropOnRow(a);
                    }}
                  >
                    <span role="gridcell"><Checkbox checked={selected.has(a.userId)} label={a.username} onCheckedChange={(v) => toggle(a.userId, v)} /></span>
                    <span class="who" role="gridcell">
                      <Avatar name={a.username} color={swatch(a.userId)} src={accounts.headshots[a.userId]} />
                      <span class="names">
                        <span class="nm priv">{a.username}</span>
                        {#if a.displayName && a.displayName !== a.username}<span class="dn priv">{a.displayName}</span>{/if}
                      </span>
                      {#if editing === a.userId}
                        <input
                          class="inline"
                          bind:value={editValue}
                          maxlength={ALIAS_MAX}
                          aria-label={t("accounts.aliasLabel", { name: a.username })}
                          spellcheck="false"
                          {@attach focusSelect}
                          onkeydown={(e) => {
                            if (e.key === "Enter") endEdit(true);
                            else if (e.key === "Escape") endEdit(false);
                            e.stopPropagation();
                          }}
                          onblur={() => editing === a.userId && endEdit(true)}
                        />
                      {:else}
                        <span class="al" role="presentation" ondblclick={() => startEdit(a.userId)}>{a.alias}</span>
                      {/if}
                    </span>
                    <span class="t3" role="gridcell">{a.groupTitle}</span>
                    <span class="st" role="gridcell" title={p?.lastLocation ?? undefined}>
                      {#if !a.valid}<StateGlyph state="expired" />{t("state.expired")}
                      {:else if p}<StateGlyph state={PRESENCE[p.userPresenceType].glyph} />{t(PRESENCE[p.userPresenceType].key)}
                      {:else}<StateGlyph state="idle" />{t("state.idle")}{/if}
                    </span>
                    <span class="t3" role="gridcell" title={p?.userPresenceType === IN_GAME ? (p.lastLocation ?? undefined) : undefined}>{p?.userPresenceType === IN_GAME && p.lastLocation ? p.lastLocation : "—"}</span>
                    <span class="num t3" role="gridcell">—</span>
                    <span class="num t3" role="gridcell">—</span>
                    <span class="num" class:t3={a.robux == null} role="gridcell">{a.robux == null ? "—" : a.robux.toLocaleString()}</span>
                    <span class="num" class:t3={b?.rap == null} role="gridcell" title={b?.error ?? (b?.rap != null ? t("accounts.rapTitle", { n: b.limiteds ?? 0 }) : undefined)}>
                      {#if b?.rap != null}{b.rap.toLocaleString()} <span class="t3">· {b.limiteds}</span>{:else}—{/if}
                    </span>
                    <span class="t3 last" role="gridcell">
                      {last == null ? t("time.never") : minutesAgo(last)}
                      {#if last != null && last > AGING_DAYS * 1440}
                        <span class="aging" title={t("accounts.aging", { n: AGING_DAYS })} aria-label={t("accounts.aging", { n: AGING_DAYS })} role="img"></span>
                      {/if}
                    </span>
                  </Row>
                {/each}
              {/if}
            {:else}
              <p class="empty">{t("accounts.empty")}</p>
            {/each}
          </Grid>
        </ContextMenu.Trigger>
        <ContextMenu.Portal>
          <ContextMenu.Content class="menu">
            {@const one = menuIds.length === 1}
            <ContextMenu.Item class="mi" disabled={!one} onSelect={() => startEdit(menuIds[0])}>
              <Icon name="note" />{t("accounts.menu.alias")}<span class="k"><Kbd size="sm" keys={["F2"]} /></span>
            </ContextMenu.Item>
            <ContextMenu.Item class="mi" disabled={!one} onSelect={() => openDialog("description", menuIds)}>
              <Icon name="note" />{t("accounts.menu.description")}
            </ContextMenu.Item>
            <ContextMenu.Item class="mi" disabled={!menuIds.length} onSelect={() => openDialog("move", menuIds)}>
              <Icon name="move" />{t("accounts.menu.move")}<span class="k"><Kbd size="sm" keys={["M"]} /></span>
            </ContextMenu.Item>
            <ContextMenu.Separator class="sep" />
            <ContextMenu.Item class="mi" disabled={!menuIds.length || refreshing} onSelect={() => doRefresh(menuIds)}>
              <Icon name="refresh" />{t("accounts.menu.refresh")}<span class="k"><Kbd size="sm" keys={["Shift", "C"]} /></span>
            </ContextMenu.Item>
            <ContextMenu.Item class="mi" disabled={!one} onSelect={() => browserOpen(menuIds[0])}>
              <Icon name="globe" />{t("accounts.menu.openBrowser")}
            </ContextMenu.Item>
            <ContextMenu.Item class="mi" disabled={!one} onSelect={() => openQuick(menuIds[0])}>
              <Icon name="shield" />{t("accounts.menu.quickLogin")}
            </ContextMenu.Item>
            <ContextMenu.Item class="mi" disabled={!one} onSelect={() => openUtils(menuIds[0])}>
              <Icon name="gear" />{t("accounts.menu.utils")}
            </ContextMenu.Item>
            <ContextMenu.Item class="mi" disabled={!menuIds.length || bulk.running} onSelect={() => openBulk(menuIds)}>
              <Icon name="gauge" />{t("accounts.menu.bulk")}
            </ContextMenu.Item>
            <ContextMenu.Item class="mi" disabled={!one} onSelect={() => loginOpen(menuIds[0])}>
              <Icon name="globe" />{t("accounts.menu.relogin")}
            </ContextMenu.Item>
            <ContextMenu.Separator class="sep" />
            <ContextMenu.Item class="mi" disabled={!one} onSelect={() => openDialog("copyCookie", menuIds)}>
              <Icon name="copy" />{t("accounts.menu.copyCookie")}<span class="k">{t("palette.needsConfirm")}</span>
            </ContextMenu.Item>
            <ContextMenu.Item class="mi" disabled={!menuIds.length} onSelect={() => copyText(menuIds.map((id) => byId(id)?.username).join("\n"))}>
              <Icon name="copy" />{t("accounts.menu.copyUsername")}
            </ContextMenu.Item>
            <ContextMenu.Item class="mi" disabled={!menuIds.length} onSelect={() => copyText(menuIds.join("\n"))}>
              <Icon name="copy" />{t("accounts.menu.copyUserId")}
            </ContextMenu.Item>
            <ContextMenu.Separator class="sep" />
            <ContextMenu.Item class="mi crit" disabled={!menuIds.length} onSelect={() => openDialog("delete", menuIds)}>
              <Icon name="x" />{t("accounts.menu.delete")}<span class="k"><Kbd size="sm" keys={["Del"]} /></span>
            </ContextMenu.Item>
          </ContextMenu.Content>
        </ContextMenu.Portal>
      </ContextMenu.Root>
    {/if}
  </main>

  <aside class="aux">
    <JoinPanel selected={selectedAccounts} />
    <DetailPanel
      account={focused}
      position={focused ? selectedIds.indexOf(focused.userId) + 1 : 0}
      total={selected.size}
      oncopycookie={() => focusedId != null && openDialog("copyCookie", [focusedId])}
      onnote={() => focusedId != null && openDialog("description", [focusedId])}
      onbrowser={() => focusedId != null && browserOpen(focusedId)}
      onquick={() => openQuick(focusedId)}
      onrefresh={() => focusedId != null && doRefresh([focusedId])}
      onrelogin={() => focusedId != null && loginOpen(focusedId)}
      onskip={skipAttention}
      avatar={focused ? accounts.headshots[focused.userId] : ""}
      {refreshing}
    />
  </aside>
</div>

{#if dialogProps}
  <Prompt bind:open={dialogOpen} bind:value={dialogValue} {...dialogProps} onconfirm={confirmDialog} />
{/if}
<QuickLoginDialog bind:open={quickOpen} account={byId(quickId)} />
<UtilsDialog bind:open={utilsOpen} account={byId(utilsId)} />
<BulkDialog bind:open={bulkOpen} ids={bulkIds} />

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
    gap: 6px;
    padding: 10px 20px 10px 18px;
  }
  .find {
    flex: 0 1 220px;
    min-width: 120px;
    margin-left: 6px;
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
  .main :global(.row[data-drop="before"]) {
    box-shadow: inset 0 2px 0 var(--clay);
  }
  .main :global(.band[data-drop="into"]) {
    background: var(--clay-tint-hi);
  }
  .who {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .names {
    display: flex;
    flex-direction: column;
    flex: none;
    max-width: 220px;
    min-width: 0;
  }
  .nm {
    font-weight: 510;
    color: var(--t1);
    line-height: 16px;
  }
  .dn {
    font-size: 11.5px;
    line-height: 14px;
    color: var(--t3);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .al {
    flex: 1;
    min-width: 0;
    color: var(--t3);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .inline {
    flex: 1;
    min-width: 0;
    height: 24px;
    padding: 0 6px;
    background: var(--field);
    border: 0;
    border-radius: var(--r-item);
    box-shadow:
      inset 0 0 0 1px var(--clay-line),
      0 0 0 3px var(--clay-glow);
    color: var(--t1);
    font: inherit;
    font-size: 12px;
    outline: 0;
  }
  .st {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--t2);
  }
  .last {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .aging {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--warn);
    flex: none;
  }
  .empty {
    padding: 32px 20px;
    color: var(--t2);
    text-align: center;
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
    margin-bottom: 6px;
  }
  .blank-acts {
    display: flex;
    gap: 6px;
  }
  .aux {
    border-left: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
  }
  :global(.menu) {
    min-width: 240px;
    padding: 6px;
    background: var(--pop);
    backdrop-filter: blur(20px);
    border-radius: var(--r-card);
    box-shadow: var(--pop-shadow);
    z-index: 12;
    animation: menu-in var(--t-menu-in) var(--eoq);
  }
  @keyframes menu-in {
    from {
      opacity: 0;
      transform: translateY(-2px);
    }
  }
  :global(.menu .mi) {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 30px;
    padding: 0 8px 0 10px;
    border-radius: var(--r-item);
    color: var(--t2);
    cursor: default;
    outline: none;
  }
  :global(.menu .mi > svg) {
    color: var(--t3);
  }
  :global(.menu .mi[data-highlighted]) {
    background: var(--o-6);
    color: var(--t1);
  }
  :global(.menu .mi[data-disabled]) {
    color: var(--t4);
  }
  :global(.menu .mi.crit[data-highlighted]) {
    background: var(--crit-tint);
  }
  :global(.menu .k) {
    margin-left: auto;
    display: flex;
    font-size: 12px;
    color: var(--t3);
  }
  :global(.menu .sep) {
    height: 1px;
    margin: 4px 6px;
    background: var(--line);
  }
</style>
