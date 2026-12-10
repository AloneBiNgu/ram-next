<script lang="ts">
  import { t, type Key } from "../../lib/i18n/index.svelte";
  import { errorText } from "../../lib/errors";
  import { settings, saveSettings, clampInt, type GroupSchedule } from "../../lib/settings.svelte";
  import { showError, showInfo } from "../../lib/toast.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import SettingInput from "../../lib/ui/SettingInput.svelte";
  import StateGlyph from "../../lib/ui/StateGlyph.svelte";
  import { accounts } from "../accounts/store.svelte";
  import { automation, loadScheduler, removeSchedule, saveSchedule, startSchedule, stopSchedule, type Action, type Reason } from "./automation.svelte";

  const fail = (e: unknown) => showError("scheduler.failed", { message: errorText(e, "scheduler") });
  const REASON: Record<Reason, Key> = {
    stopped: "scheduler.reason.stopped",
    full: "scheduler.reason.full",
    noCandidate: "scheduler.reason.noCandidate",
    spacing: "scheduler.reason.spacing",
    cap: "scheduler.reason.cap",
    rateLimited: "scheduler.reason.rateLimited",
  };

  // The plan refreshes while this tab is open (the loop also sends it while a group runs).
  $effect(() => {
    loadScheduler().catch(fail);
    const id = setInterval(() => loadScheduler().catch(() => {}), 3000);
    return () => clearInterval(id);
  });

  const groups = $derived.by(() => {
    const by = new Map<string, { name: string; title: string; rank: number; size: number }>();
    for (const a of accounts.list) {
      const g = by.get(a.group) ?? { name: a.group, title: a.groupTitle, rank: a.groupRank, size: 0 };
      g.size++;
      by.set(a.group, g);
    }
    return [...by.values()].sort((p, q) => p.rank - q.rank || p.title.localeCompare(q.title));
  });

  type Form = { target: string; session: string; place: string; job: string };
  const forms: Record<string, Form> = $state({});
  const saved = (name: string) => settings.scheduler.groups.find((g) => g.group === name);
  const fresh = (name: string): Form => {
    const g = saved(name);
    return { target: String(g?.target ?? 1), session: String(g?.session_min ?? 0), place: g?.place_id ? String(g.place_id) : "", job: g?.job_id ?? "" };
  };
  // Created before the template renders: the template may not write state.
  $effect.pre(() => {
    for (const g of groups) if (!forms[g.name]) forms[g.name] = fresh(g.name);
  });
  const form = (name: string): Form => forms[name] ?? fresh(name);

  async function save(name: string, size: number) {
    const f = form(name);
    const place = f.place.trim() === "" ? 0 : Number(f.place.trim());
    if (!Number.isSafeInteger(place) || place < 0) return showError("scheduler.failed", { message: t("nexus.placeInvalid") });
    const schedule: GroupSchedule = {
      group: name,
      target: clampInt(f.target, 1, Math.max(1, size), 1),
      session_min: clampInt(f.session, 0, 24 * 60, 0),
      place_id: place,
      job_id: f.job.trim(),
    };
    try {
      await saveSchedule(schedule);
      forms[name] = { target: String(schedule.target), session: String(schedule.session_min), place: place ? String(place) : "", job: schedule.job_id };
      showInfo("scheduler.saved");
    } catch (e) {
      fail(e);
    }
  }

  const status = (name: string) => automation.scheduler.groups.find((g) => g.group === name);
  const nameOf = (id: number | null) => (id == null ? "–" : (accounts.list.find((a) => a.userId === id)?.username ?? String(id)));
  const clock = (ms: number) => new Date(ms).toLocaleTimeString();

  function describe(a: Action): string {
    if (a.kind === "launch") return t("scheduler.launching", { name: nameOf(a.id) });
    if (a.kind === "close") return t("scheduler.closing", { name: nameOf(a.id) });
    const why = t(REASON[a.reason]);
    const next = a.next != null ? t("scheduler.next", { name: nameOf(a.next) }) : "";
    const until = a.until != null ? t("scheduler.until", { time: clock(a.until) }) : "";
    return [why, next, until].filter(Boolean).join(" · ");
  }

  const spacingMin = $derived(settings.launch.join_delay_s);
  const setSched = (patch: Partial<typeof settings.scheduler>) => saveSettings({ scheduler: { ...settings.scheduler, ...patch } });
</script>

<div class="body">
  <p class="intro t2">{t("scheduler.intro")}</p>
  {#if automation.scheduler.fakeLaunch}<p class="warn" role="status">{t("scheduler.fake")}</p>{/if}
  {#if automation.scheduler.pausedUntil > automation.scheduler.at}<p class="warn" role="status">{t("scheduler.paused", { time: clock(automation.scheduler.pausedUntil) })}</p>{/if}
  <div class="global">
    <SettingInput
      id="sched-spacing"
      size="num"
      type="number"
      min={spacingMin}
      max="3600"
      label={t("scheduler.spacing")}
      hint={t("scheduler.spacingHint", { n: spacingMin })}
      value={settings.scheduler.spacing_s}
      onchange={(v) => setSched({ spacing_s: clampInt(v, spacingMin, 3600, settings.scheduler.spacing_s) })}
    />
    <SettingInput
      id="sched-cap"
      size="num"
      type="number"
      min="1"
      max="30"
      label={t("scheduler.perMinute")}
      hint={t("scheduler.perMinuteHint")}
      value={settings.scheduler.per_minute}
      onchange={(v) => setSched({ per_minute: clampInt(v, 1, 30, settings.scheduler.per_minute) })}
    />
  </div>

  {#each groups as g (g.name)}
    {@const f = form(g.name)}
    {@const st = status(g.name)}
    {@const configured = !!saved(g.name)}
    <section class="grp" data-group={g.name}>
      <header>
        <StateGlyph state={st?.on ? "playing" : "idle"} />
        <h3>{g.title}</h3>
        <span class="t3">{t("scheduler.size", { n: g.size })}</span>
        {#if st}<span class="t3 num">{t("scheduler.active", { n: st.active, of: saved(g.name)?.target ?? 0 })}</span>{/if}
        <span class="grow"></span>
        {#if configured}
          {#if st?.on}
            <Button size="sm" icon="stop" onclick={() => stopSchedule(g.name, false).catch(fail)}>{t("scheduler.stop")}</Button>
            <Button size="sm" onclick={() => stopSchedule(g.name, true).catch(fail)}>{t("scheduler.stopClose")}</Button>
          {:else}
            <Button size="sm" variant="primary" icon="play" onclick={() => startSchedule(g.name).catch(fail)}>{t("scheduler.start")}</Button>
          {/if}
        {/if}
      </header>
      <div class="fields">
        <label>
          <span>{t("scheduler.target")}</span>
          <Input inputmode="numeric" bind:value={f.target} aria-label={t("scheduler.target")} />
        </label>
        <label>
          <span>{t("scheduler.session")}</span>
          <Input inputmode="numeric" bind:value={f.session} aria-label={t("scheduler.session")} />
        </label>
        <label class="wide">
          <span>{t("join.placeId")}</span>
          <Input inputmode="numeric" placeholder={t("nexus.savedTarget")} bind:value={f.place} aria-label={t("join.placeId")} />
        </label>
        <label class="wide">
          <span>{t("join.jobId")}</span>
          <Input bind:value={f.job} aria-label={t("join.jobId")} />
        </label>
        <div class="acts">
          <Button size="sm" variant="raised" onclick={() => save(g.name, g.size)}>{t("scheduler.save")}</Button>
          {#if configured && !st?.on}<Button size="sm" onclick={() => removeSchedule(g.name).catch(fail)}>{t("scheduler.remove")}</Button>{/if}
        </div>
      </div>
      {#if st}
        <ul class="plan" aria-label={t("scheduler.plan")}>
          {#each st.actions as a, i (i)}<li>{describe(a)}</li>{/each}
          {#if st.error}<li class="err">{t("scheduler.lastError", { msg: errorText(st.error, "scheduler", "launch") })}</li>{/if}
        </ul>
      {:else}
        <p class="t3 plan">{t("scheduler.notSaved")}</p>
      {/if}
    </section>
  {:else}
    <p class="t3">{t("scheduler.noGroups")}</p>
  {/each}
</div>

<style>
  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 20px 20px;
    max-width: 880px;
  }
  .intro {
    max-width: 72ch;
    margin-bottom: 6px;
  }
  .warn {
    color: var(--warn);
    font-size: 12.5px;
    margin: 4px 0;
  }
  .global {
    margin-bottom: 12px;
  }
  .grp {
    border-bottom: 1px solid var(--line-row);
    padding: 12px 0;
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  h3 {
    font: 590 14px/20px var(--disp);
    color: var(--t1);
  }
  .grow {
    flex: 1;
  }
  .num {
    font-variant-numeric: tabular-nums;
  }
  .fields {
    display: flex;
    align-items: flex-end;
    gap: 10px;
    flex-wrap: wrap;
    margin-top: 10px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 96px;
    font-size: 12px;
    color: var(--t3);
  }
  label.wide {
    width: 180px;
  }
  .acts {
    display: flex;
    gap: 6px;
  }
  .plan {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
    font-size: 12.5px;
    color: var(--t2);
  }
  .plan li + li {
    margin-top: 2px;
  }
  .err {
    color: var(--crit);
  }
</style>
