<script lang="ts">
  import { version } from "../package.json";
  import { t } from "./lib/i18n/index.svelte";
  import { settings, saveSettings, toTray } from "./lib/settings.svelte";
  import { nav, type Route } from "./lib/nav.svelte";
  import { matchShortcut, palette, registerCommands, registry } from "./lib/commands.svelte";
  import CommandPalette from "./lib/CommandPalette.svelte";
  import Toast from "./lib/ui/Toast.svelte";
  import Icon, { type IconName } from "./lib/ui/Icon.svelte";
  import Button from "./lib/ui/Button.svelte";
  import Kbd from "./lib/ui/Kbd.svelte";
  import Switch from "./lib/ui/Switch.svelte";
  import AccountsPage, { openMove } from "./features/accounts/Page.svelte";
  import DashboardPage from "./features/dashboard/Page.svelte";
  import ServersPage from "./features/servers/Page.svelte";
  import AutomationPage from "./features/automation/Page.svelte";
  import SettingsPage from "./features/settings/Page.svelte";
  import UnlockScreen from "./features/accounts/UnlockScreen.svelte";
  import AddMenu from "./features/accounts/AddMenu.svelte";
  import { accounts, drag, selected, setGroup, view } from "./features/accounts/store.svelte";
  import { swatch } from "./features/accounts/format";
  import { refreshPresence } from "./features/accounts/presence.svelte";
  import { procs, setWatcher } from "./features/dashboard/procs.svelte";
  import { webapi } from "./features/settings/webapi.svelte";
  import { automation, setNexus } from "./features/automation/automation.svelte";
  import { gb } from "./features/dashboard/format";
  import { showError } from "./lib/toast.svelte";

  const PAGES = { accounts: AccountsPage, dashboard: DashboardPage, servers: ServersPage, automation: AutomationPage, settings: SettingsPage };
  const NAV: { route: Route; icon: IconName; keys: string[]; badge?: () => number }[] = [
    { route: "accounts", icon: "users", keys: ["G", "A"], badge: () => accounts.list.length },
    { route: "dashboard", icon: "gauge", keys: ["G", "D"] },
    { route: "servers", icon: "server", keys: ["G", "S"] },
    { route: "automation", icon: "bolt", keys: ["G", "T"] },
    { route: "settings", icon: "gear", keys: ["Ctrl", ","] },
  ];
  const Current = $derived(PAGES[nav.route]);
  let groupsOpen = $state(true);
  let dropGroup: string | null = $state(null);
  const sideGroups = $derived.by(() => {
    const by = new Map<string, { name: string; title: string; rank: number; count: number }>();
    for (const a of accounts.list) {
      const g = by.get(a.group) ?? { name: a.group, title: a.groupTitle, rank: a.groupRank, count: 0 };
      g.count++;
      by.set(a.group, g);
    }
    return [...by.values()].sort((p, q) => p.rank - q.rank || p.title.localeCompare(q.title));
  });

  function showGroup(name: string) {
    view.group = view.group === name ? null : name;
    nav.route = "accounts";
  }

  function dropOnGroup(e: DragEvent, name: string) {
    e.preventDefault();
    const ids = drag.ids;
    drag.ids = [];
    dropGroup = null;
    if (ids.length) setGroup(ids, name);
  }

  // Theme: "system" follows Windows; the root attribute drives every token.
  let prefersDark = $state(matchMedia("(prefers-color-scheme: dark)").matches);
  $effect(() => {
    const mq = matchMedia("(prefers-color-scheme: dark)");
    const on = (e: MediaQueryListEvent) => (prefersDark = e.matches);
    mq.addEventListener("change", on);
    return () => mq.removeEventListener("change", on);
  });
  const theme = $derived(settings.theme === "system" ? (prefersDark ? "dark" : "light") : settings.theme);
  $effect(() => {
    const root = document.documentElement;
    root.dataset.theme = theme;
    root.lang = settings.language;
    root.classList.toggle("streamer", settings.streamer_mode);
  });

  const setStreamer = (on: boolean) => saveSettings({ streamer_mode: on });

  $effect(() =>
    registerCommands([
      ...NAV.map((n) => ({
        id: `goto.${n.route}`,
        group: "goto" as const,
        icon: n.icon,
        label: () => t(`nav.${n.route}`),
        keys: n.keys,
        run: () => (nav.route = n.route),
      })),
      {
        id: "app.streamer",
        group: "app",
        icon: "eyeoff",
        label: () => t(settings.streamer_mode ? "cmd.streamerOff" : "cmd.streamerOn"),
        keys: ["Ctrl", "Shift", "S"],
        run: () => setStreamer(!settings.streamer_mode),
      },
      { id: "app.tray", group: "app", icon: "tray", label: () => t("cmd.toTray"), run: toTray },
      { id: "app.theme", group: "app", icon: "sun", label: () => t("cmd.theme"), run: () => saveSettings({ theme: theme === "dark" ? "light" : "dark" }) },
      { id: "app.language", group: "app", icon: "languages", label: () => t("cmd.language"), run: () => saveSettings({ language: settings.language === "vi" ? "en" : "vi" }) },
      { id: "procs.watcher", group: "app", icon: "eyeoff", label: () => t("procs.cmd.watcher"), run: () => setWatcher(!settings.watcher.enabled).catch((e) => showError("settings.saveFailed", e)) },
      {
        id: "procs.presence",
        group: "app",
        icon: "refresh",
        label: () => t("procs.cmd.presence"),
        disabled: () => !settings.accounts.show_presence,
        run: () => refreshPresence().catch((e) => showError("accounts.actionFailed", e)),
      },
      {
        id: "nexus.toggle",
        group: "app",
        icon: "bolt",
        label: () => t(automation.status.listening ? "nexus.cmd.stop" : "nexus.cmd.start"),
        run: () => setNexus(!automation.status.listening).catch((e) => showError("nexus.toggleFailed", e)),
      },
    ]),
  );

  function onKey(e: KeyboardEvent) {
    if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "k") {
      e.preventDefault();
      palette.open = !palette.open;
      return;
    }
    if (palette.open) return;
    const c = matchShortcut(e, registry.list);
    if (c) {
      e.preventDefault();
      c.run?.();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="app">
  <aside class="side" aria-label={t("app.sidebar")}>
    <div class="brand"><span class="mark"><Icon name="logo" size={12} /></span>RAM Next</div>
    <nav aria-label={t("app.mainNav")}>
      {#each NAV as n (n.route)}
        <button class="item" aria-current={nav.route === n.route ? "page" : undefined} onclick={() => (nav.route = n.route)}>
          <span class="slot"><Icon name={n.icon} /></span>{t(`nav.${n.route}`)}
          {#if n.badge?.()}<span class="n">{n.badge()}</span>{/if}
        </button>
      {/each}
    </nav>
    <div class="sec-h">
      <button class="sec-toggle" aria-expanded={groupsOpen} onclick={() => (groupsOpen = !groupsOpen)}>
        {t("nav.groups")}<span class="caret" class:closed={!groupsOpen}><Icon name="down" size={10} /></span>
      </button>
      <button
        class="add"
        title={t("nav.newGroupHint")}
        aria-label={t("nav.newGroupHint")}
        disabled={!selected.size}
        onclick={() => {
          nav.route = "accounts";
          openMove();
        }}><Icon name="plus" size={12} /></button
      >
    </div>
    {#if groupsOpen}
      <div class="grp">
        {#each sideGroups as g (g.name)}
          <button
            class="item"
            class:drop={dropGroup === g.name}
            aria-pressed={view.group === g.name}
            onclick={() => showGroup(g.name)}
            ondragover={(e) => {
              if (!drag.ids.length) return;
              e.preventDefault();
              dropGroup = g.name;
            }}
            ondragleave={() => dropGroup === g.name && (dropGroup = null)}
            ondrop={(e) => dropOnGroup(e, g.name)}
          >
            <span class="slot"><i class="swatch" style:background={swatch(g.name)}></i></span>{g.title}
            <span class="n">{g.count}</span>
          </button>
        {/each}
      </div>
    {/if}
    <div class="foot"><span>v{version}</span><span>{t("app.languageName")}</span></div>
  </aside>

  <div class="card">
    <header class="top">
      <button class="cmd" aria-haspopup="dialog" aria-keyshortcuts="Control+K" onclick={() => (palette.open = true)}>
        <Icon name="search" /><span>{t("header.search")}</span><Kbd keys={["Ctrl", "K"]} />
      </button>
      <div class="spacer"></div>
      <Switch variant="pill" checked={settings.streamer_mode} onCheckedChange={setStreamer}>
        <Icon name="eyeoff" size={13} />{t("header.streamer")}
      </Switch>
      <Button icon="tray" title={t("header.trayTitle")} onclick={toTray}>{t("header.tray")}</Button>
      <span class="vr"></span>
      <AddMenu />
    </header>
    {#if accounts.status.state === "locked"}<UnlockScreen />{:else}<Current />{/if}
  </div>

  <footer class="status">
    <span>{t("status.clients", { n: procs.summary.clients })}</span><span class="sep">•</span>
    <span>{t("status.ram", { gb: gb(procs.summary.ramBytes, 1) })}</span><span class="sep">•</span>
    <span>
      {#if automation.status.listening}{t("status.nexusOn", { port: settings.account_control.nexus_port, n: automation.status.online })}{:else if automation.status.error}{t("status.nexusError")}{:else}{t("status.nexusOff")}{/if}
    </span><span class="sep">•</span>
    <span>
      {#if webapi.status.listening}{t("status.webapiOn", { port: settings.webserver.port })}{:else if settings.webserver.enabled}{t("status.webapiError")}{:else}{t("status.webapiOff")}{/if}
    </span>
    <span class="keys">
      <Kbd size="sm" keys={["Ctrl", "K"]} /> {t("status.commands")}<span class="sep">·</span>
      <Kbd size="sm" keys={["Ctrl", "J"]} /> {t("status.join")}
    </span>
  </footer>
</div>

<CommandPalette />
<Toast />

<style>
  .app {
    display: grid;
    grid-template-columns: 212px minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr) 28px;
    height: 100vh;
  }

  /* sidebar sits on the frame: no fill, no border */
  .side {
    display: flex;
    flex-direction: column;
    padding: 10px 8px 10px 10px;
    min-height: 0;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 28px;
    padding: 0 8px;
    margin: 0 0 14px;
    font: 590 13px/1 var(--disp);
    color: var(--t2);
  }
  .mark {
    width: 18px;
    height: 18px;
    border-radius: 5px;
    background: var(--clay);
    color: var(--clay-ink);
    display: grid;
    place-items: center;
  }
  .mark :global(svg) {
    stroke-width: 2.2;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 28px;
    padding: 0 8px;
    border-radius: var(--r-item);
    color: var(--t3);
    text-align: left;
    transition:
      background-color var(--t-out) var(--eoq),
      color var(--t-out) var(--eoq);
  }
  .slot {
    width: 14px;
    height: 14px;
    display: grid;
    place-items: center;
    flex: none;
  }
  .item:hover {
    background: var(--o-2);
    color: var(--t1);
    transition-duration: 0s;
  }
  .item[aria-current] {
    background: var(--o-5);
    color: var(--t1);
  }
  .item[aria-pressed="true"] {
    background: var(--o-5);
    color: var(--t1);
  }
  .item.drop {
    background: var(--clay-tint-hi);
    color: var(--t1);
  }
  .n {
    margin-left: auto;
    font-size: 12px;
    color: var(--t3);
    font-variant-numeric: tabular-nums;
  }
  .item[aria-current] .n {
    color: var(--t2);
  }
  .sec-h {
    display: flex;
    align-items: center;
    height: 28px;
    margin-top: 20px;
    padding: 0 4px 0 8px;
  }
  .sec-toggle {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--t3);
  }
  .sec-toggle:hover {
    color: var(--t1);
  }
  .caret {
    display: grid;
    transition: transform var(--t-quick) var(--eoq);
  }
  .caret :global(svg) {
    stroke-width: 2.4;
  }
  .caret.closed {
    transform: rotate(-90deg);
  }
  .add {
    margin-left: auto;
    width: 22px;
    height: 22px;
    border-radius: var(--r-item);
    display: grid;
    place-items: center;
    color: var(--t3);
    opacity: 0;
    transition: opacity var(--t-out) var(--eoq);
  }
  .sec-h:hover .add,
  .sec-h:focus-within .add {
    opacity: 1;
    transition-duration: 0s;
  }
  .add:hover {
    background: var(--o-5);
    color: var(--t1);
  }
  .swatch {
    width: 8px;
    height: 8px;
    border-radius: 2px;
    display: block;
  }
  .foot {
    margin-top: auto;
    padding: 8px 8px 0;
    color: var(--t3);
    font-size: 12px;
    display: flex;
    justify-content: space-between;
  }

  /* the inset card holds every working surface */
  .card {
    margin: 8px 8px 0 0;
    background: var(--card);
    border: 1px solid var(--card-border);
    border-radius: var(--r-card);
    display: grid;
    grid-template-rows: 48px minmax(0, 1fr);
    min-height: 0;
    overflow: hidden;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 12px 0 16px;
    border-bottom: 1px solid var(--line);
  }
  .cmd {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 320px;
    height: 28px;
    padding: 0 4px 0 10px;
    border-radius: 999px;
    color: var(--t3);
    background: var(--o-3);
    box-shadow: inset 0 0 0 1px var(--o-7);
    transition:
      background-color var(--t-out) var(--eoq),
      color var(--t-out) var(--eoq);
  }
  .cmd:hover {
    background: var(--o-6);
    color: var(--t2);
    transition-duration: 0s;
  }
  .cmd span {
    flex: 1;
    text-align: left;
  }
  .spacer {
    flex: 1;
  }
  .vr {
    width: 1px;
    height: 18px;
    background: var(--line);
    margin: 0 4px;
  }

  /* status bar on the frame */
  .status {
    grid-column: 1 / 3;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 14px 0 18px;
    color: var(--t3);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .sep {
    color: var(--t4);
  }
  .keys {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 6px;
  }
</style>
