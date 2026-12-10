<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import { errorText } from "../../lib/errors";
  import { nav } from "../../lib/nav.svelte";
  import { settings } from "../../lib/settings.svelte";
  import { showError } from "../../lib/toast.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Switch from "../../lib/ui/Switch.svelte";
  import StateGlyph from "../../lib/ui/StateGlyph.svelte";
  import { accounts } from "../accounts/store.svelte";
  import { procs, setWatcher, type Reason } from "./procs.svelte";

  /** Upstream's watcher: on/off, which rules are on (edited in Settings), and what it did lately. */
  const w = $derived(settings.watcher);
  const rules = $derived([
    { on: w.exit_on_beta, text: t("watcher.rule.beta") },
    { on: w.exit_if_no_connection, text: t("watcher.rule.connection", { s: w.no_connection_timeout }) },
    { on: w.close_rbx_memory, text: t("watcher.rule.memory", { mb: w.memory_low_value }) },
    { on: w.close_rbx_window_title, text: t("watcher.rule.title", { title: w.expected_window_title }) },
    { on: w.save_window_positions, text: t("watcher.rule.positions") },
    { on: w.ignore_existing_processes, text: t("watcher.rule.existing") },
  ]);

  async function toggle(on: boolean) {
    try {
      await setWatcher(on);
    } catch (e) {
      showError("procs.failed", { message: errorText(e, "procs") });
    }
  }

  function reason(r: Reason): string {
    switch (r.rule) {
      case "homeMenu":
        return t("watcher.reason.homeMenu");
      case "noConnection":
        return t("watcher.reason.noConnection", { s: r.secs });
      case "lowMemory":
        return t("watcher.reason.lowMemory", { mb: r.mb });
      case "windowTitle":
        return t("watcher.reason.windowTitle", { title: r.title });
    }
  }

  const who = (id: number | null) => accounts.list.find((a) => a.userId === id)?.username ?? t("procs.unknown");
  const time = (at: number) => new Date(at * 1000).toLocaleTimeString();
</script>

<section class="sec">
  <h2>
    {t("watcher.title")}
    <span class="sw"><Switch checked={settings.watcher.enabled} onCheckedChange={toggle} label={t("watcher.title")} /></span>
  </h2>
  <p class="t3 hint">{t(settings.watcher.enabled ? "watcher.onHint" : "watcher.offHint")}</p>
  <ul class="rules" aria-label={t("watcher.rules")}>
    {#each rules as r (r.text)}
      <li class:off={!r.on}><StateGlyph state={r.on ? "playing" : "idle"} size={12} />{r.text}<span class="vis">{r.on ? t("watcher.on") : t("watcher.off")}</span></li>
    {/each}
  </ul>
  <Button size="sm" icon="gear" onclick={() => (nav.route = "settings")}>{t("watcher.edit")}</Button>
</section>
<section class="sec log">
  <h2>{t("watcher.recent")}</h2>
  {#if procs.status.recent.length}
    <ul class="recent" aria-label={t("watcher.recent")}>
      {#each procs.status.recent as e (e.at + ":" + e.pid)}
        <li>
          <span class="when">{time(e.at)}</span>
          <span class="what"><span class="priv">{who(e.accountId)}</span> · {e.pid}</span>
          <span class="why">{reason(e.reason)}</span>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="t3">{t("watcher.none")}</p>
  {/if}
</section>

<style>
  .sec {
    padding: 16px;
  }
  .log {
    border-top: 1px solid var(--line);
    flex: 1;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 8px;
    font: 590 13px/20px var(--disp);
    color: var(--t1);
    margin-bottom: 8px;
  }
  .sw {
    margin-left: auto;
  }
  .hint {
    font-size: 12px;
    margin-bottom: 10px;
  }
  .rules,
  .recent {
    list-style: none;
    padding: 0;
    margin: 0 0 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 12.5px;
  }
  .rules li {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--t2);
  }
  .rules li.off {
    color: var(--t3);
  }
  .vis {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .recent li {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 2px 8px;
  }
  .when {
    color: var(--t3);
    font-variant-numeric: tabular-nums;
  }
  .what {
    color: var(--t1);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .why {
    grid-column: 2;
    color: var(--t2);
  }
</style>
