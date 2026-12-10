<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import { errorText } from "../../lib/errors";
  import { showError, showInfo } from "../../lib/toast.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Dialog from "../../lib/ui/Dialog.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import Prompt from "../../lib/ui/Prompt.svelte";
  import StateGlyph from "../../lib/ui/StateGlyph.svelte";
  import Switch from "../../lib/ui/Switch.svelte";
  import Tabs from "../../lib/ui/Tabs.svelte";
  import Textarea from "../../lib/ui/Textarea.svelte";
  import Avatar from "../../lib/ui/Avatar.svelte";
  import Grid from "../../lib/ui/table/Grid.svelte";
  import HeadCell from "../../lib/ui/table/HeadCell.svelte";
  import Row from "../../lib/ui/table/Row.svelte";
  import Checkbox from "../../lib/ui/table/Checkbox.svelte";
  import { accounts, selected } from "../accounts/store.svelte";
  import { swatch } from "../accounts/format";
  import Elements from "./Elements.svelte";
  import {
    addAccounts,
    automation,
    clearLogs,
    editAccounts,
    importUpstream,
    loadLogs,
    removeAccounts,
    refreshRows,
    send,
    type ClientRow,
    type Command,
    type NexusPatch,
  } from "./automation.svelte";

  const COLS = "40px minmax(0,1.2fr) 112px 92px minmax(0,1fr) 92px 88px";
  const fail = (e: unknown) => showError("nexus.failed", { message: errorText(e, "nexus") });

  // Ping ages tick with the page clock; ping times themselves are re-read every 5 s (pings are not pushed).
  let now = $state(Date.now());
  $effect(() => {
    let n = 0;
    const id = setInterval(() => {
      now = Date.now();
      if (++n % 5 === 0) refreshRows().catch(() => {});
    }, 1000);
    return () => clearInterval(id);
  });

  function age(ms: number) {
    const s = Math.max(0, Math.round((now - ms) / 1000));
    if (s < 60) return t("nexus.ageS", { n: s });
    if (s < 3600) return t("nexus.ageM", { n: Math.floor(s / 60) });
    return t("nexus.ageH", { n: Math.floor(s / 3600) });
  }

  const rows = $derived(automation.rows);
  const allChecked = $derived(rows.length > 0 && rows.every((r) => r.isChecked));
  const someChecked = $derived(rows.some((r) => r.isChecked));
  const checkedOnline = $derived(rows.filter((r) => r.isChecked && r.online).length);

  let focusId: number | null = $state(null);
  const focus = $derived(rows.find((r) => r.userId === focusId) ?? rows[0] ?? null);
  $effect(() => {
    if (focus) loadLogs(focus.userId).catch(fail);
  });
  const logs = $derived(focus ? (automation.logs[focus.userId] ?? []) : []);

  const edit = (ids: number[], patch: NexusPatch) => editAccounts(ids, patch).catch(fail);

  // Commands: to the focused account, or to every ticked one (upstream's default target).
  let target: "one" | "checked" = $state("one");
  let lua = $state("");
  let raw = $state("");
  let tpPlace = $state("");
  let tpJob = $state("");
  let fps = $state("");

  async function run(command: Command) {
    try {
      const n = await send(target === "one" && focus ? [focus.userId] : null, command);
      if (n) showInfo("nexus.sent", { n });
      else showInfo(target === "one" ? "nexus.notConnected" : "nexus.noTicked");
    } catch (e) {
      fail(e);
    }
  }

  function teleport() {
    const place = Number(tpPlace.trim());
    if (!Number.isSafeInteger(place) || place <= 0) return showError("nexus.failed", { message: t("nexus.placeInvalid") });
    run({ kind: "teleport", place, job: tpJob.trim() || null });
  }

  // Per-account settings, kept in local fields until committed (blur / Enter).
  let autoExec = $state("");
  let place = $state("");
  let job = $state("");
  let delay = $state("");
  let shownFor: number | null = null;
  $effect(() => {
    if (!focus || focus.userId === shownFor) return;
    shownFor = focus.userId;
    autoExec = focus.autoExecute;
    place = focus.placeId ? String(focus.placeId) : "";
    job = focus.jobId;
    delay = String(focus.relaunchDelay);
  });

  function commitPlace(r: ClientRow) {
    const v = place.trim() === "" ? 0 : Number(place.trim());
    if (Number.isSafeInteger(v) && v >= 0) edit([r.userId], { placeId: v });
    else place = r.placeId ? String(r.placeId) : "";
  }

  function commitDelay(r: ClientRow) {
    const v = Number(delay.trim());
    if (delay.trim() !== "" && Number.isFinite(v) && v >= 0) edit([r.userId], { relaunchDelay: v });
    else delay = String(r.relaunchDelay);
  }

  // Add accounts: the accounts not yet controlled, the Accounts page selection ticked first.
  let addOpen = $state(false);
  let addFilter = $state("");
  let picks: number[] = $state([]);
  const addable = $derived(
    accounts.list.filter((a) => !rows.some((r) => r.userId === a.userId) && a.username.toLowerCase().includes(addFilter.trim().toLowerCase())),
  );
  function openAdd() {
    addFilter = "";
    picks = accounts.list.filter((a) => selected.has(a.userId) && !rows.some((r) => r.userId === a.userId)).map((a) => a.userId);
    addOpen = true;
  }
  async function add() {
    try {
      const n = await addAccounts(picks);
      showInfo("nexus.added", { n });
      addOpen = false;
    } catch (e) {
      fail(e);
    }
  }

  async function importFile() {
    try {
      const n = await importUpstream();
      if (n != null) showInfo("nexus.imported", { n });
    } catch (e) {
      fail(e);
    }
  }

  let removeOpen = $state(false);
</script>

<div class="wrap">
  <main class="main">
    <div class="bar">
      <Button variant="raised" icon="plus" onclick={openAdd}>{t("nexus.add")}</Button>
      <Button icon="move" onclick={importFile}>{t("nexus.import")}</Button>
      <span class="t3 cnt">{t("nexus.counts", { n: rows.length, on: rows.filter((r) => r.online).length, c: rows.filter((r) => r.isChecked).length })}</span>
    </div>
    {#if rows.length === 0}
      <div class="blank">
        <h2>{t("nexus.emptyTitle")}</h2>
        <p>{t("nexus.emptyText")}</p>
      </div>
    {:else}
      <Grid cols={COLS} label={t("nexus.listLabel")}>
        {#snippet head()}
          <span role="columnheader">
            <Checkbox
              checked={allChecked}
              indeterminate={!allChecked && someChecked}
              label={t("nexus.tickAll")}
              onCheckedChange={(v) =>
                edit(
                  rows.map((r) => r.userId),
                  { isChecked: v },
                )}
            />
          </span>
          <HeadCell>{t("nexus.col.account")}</HeadCell>
          <HeadCell>{t("nexus.col.connected")}</HeadCell>
          <HeadCell num>{t("nexus.col.ping")}</HeadCell>
          <HeadCell>{t("nexus.col.where")}</HeadCell>
          <HeadCell>{t("nexus.col.relaunch")}</HeadCell>
          <HeadCell num>{t("nexus.col.delay")}</HeadCell>
        {/snippet}
        {#each rows as r (r.userId)}
          <Row
            selected={focus?.userId === r.userId}
            data-user={r.username}
            onclick={(e) => {
              if (!(e.target as HTMLElement).closest("button")) focusId = r.userId;
            }}
          >
            <span role="gridcell"><Checkbox checked={r.isChecked} label={r.username} onCheckedChange={(v) => edit([r.userId], { isChecked: v })} /></span>
            <span class="who" role="gridcell">
              <Avatar name={r.username} color={swatch(r.userId)} src={accounts.headshots[r.userId]} />
              <span class="nm priv">{r.username}</span>
            </span>
            <span class="st" role="gridcell">
              <StateGlyph state={r.online ? (r.canReceive ? "playing" : "launching") : "idle"} />
              {r.online ? t("nexus.online") : t("nexus.offline")}
            </span>
            <span class="num t3" role="gridcell" title={new Date(r.lastPing).toLocaleTimeString()}>{age(r.lastPing)}</span>
            <span class="t3 mono" role="gridcell" title={r.inGameJobId}>{r.placeId || "—"}{r.online ? ` · ${r.inGameJobId}` : ""}</span>
            <span role="gridcell"><Switch checked={r.autoRelaunch} onCheckedChange={(v) => edit([r.userId], { autoRelaunch: v })} label={t("nexus.col.relaunch")} /></span>
            <span class="num t3" role="gridcell">{r.relaunchDelay} s</span>
          </Row>
        {/each}
      </Grid>
    {/if}
    <Elements />
  </main>

  <aside class="aux">
    {#if focus}
      <div class="sec">
        <div class="ttl">
          <StateGlyph state={focus.online ? "playing" : "idle"} />
          <h2 class="priv">{focus.username}</h2>
          <span class="t3">{focus.online ? t("nexus.pingAge", { age: age(focus.lastPing) }) : t("nexus.offline")}</span>
        </div>
      </div>

      <div class="sec">
        <div class="sh">
          <h3>{t("nexus.output")}</h3>
          <Button size="sm" onclick={() => clearLogs(focus.userId).catch(fail)} disabled={!logs.length}>{t("nexus.clear")}</Button>
        </div>
        <ol class="log" aria-label={t("nexus.output")}>
          {#each [...logs].reverse() as l, i (i)}
            <li><span class="when">{new Date(l.at).toLocaleTimeString()}</span>{l.text}</li>
          {:else}
            <li class="t3">{t("nexus.outputNone")}</li>
          {/each}
        </ol>
      </div>

      <div class="sec">
        <div class="sh">
          <h3>{t("nexus.commands")}</h3>
          <Tabs
            bind:value={target}
            label={t("nexus.target")}
            items={[
              { value: "one", label: t("nexus.target.one") },
              { value: "checked", label: t("nexus.target.checked"), count: checkedOnline },
            ]}
          />
        </div>
        <div class="btns">
          <Button size="sm" icon="refresh" onclick={() => run({ kind: "rejoin" })}>{t("nexus.rejoin")}</Button>
          <Button size="sm" onclick={() => run({ kind: "mute" })}>{t("nexus.mute")}</Button>
          <Button size="sm" onclick={() => run({ kind: "unmute" })}>{t("nexus.unmute")}</Button>
        </div>
        <div class="line">
          <Input placeholder={t("nexus.fps")} aria-label={t("nexus.fps")} inputmode="numeric" bind:value={fps} />
          <Button size="sm" icon="gauge" onclick={() => run({ kind: "performance", fps: Number.isSafeInteger(Number(fps)) && Number(fps) > 0 ? Number(fps) : null })}
            >{t("nexus.performance")}</Button
          >
        </div>
        <div class="line">
          <Input placeholder={t("join.placeId")} aria-label={t("join.placeId")} inputmode="numeric" bind:value={tpPlace} />
          <Input placeholder={t("join.jobId")} aria-label={t("join.jobId")} bind:value={tpJob} />
          <Button size="sm" onclick={teleport}>{t("nexus.teleport")}</Button>
        </div>
        <label class="field-label" for="nexus-lua">{t("nexus.lua")}</label>
        <Textarea id="nexus-lua" mono rows={4} bind:value={lua} placeholder="print(game.JobId)" />
        <div class="line end">
          <Button size="sm" variant="primary" icon="play" disabled={!lua.trim()} onclick={() => run({ kind: "execute", lua })}>{t("nexus.execute")}</Button>
        </div>
        <label class="field-label" for="nexus-raw">{t("nexus.raw")}</label>
        <Input
          id="nexus-raw"
          placeholder={t("nexus.rawHint")}
          bind:value={raw}
          onkeydown={(e) => {
            if (e.key === "Enter" && raw.trim()) {
              run({ kind: "raw", text: raw });
              raw = "";
            }
          }}
        />
      </div>

      <div class="sec">
        <h3>{t("nexus.autoExecute")}</h3>
        <p class="t3 hint">{t("nexus.autoExecuteHint")}</p>
        <Textarea mono rows={4} bind:value={autoExec} aria-label={t("nexus.autoExecute")} onblur={() => autoExec !== focus.autoExecute && edit([focus.userId], { autoExecute: autoExec })} />
      </div>

      <div class="sec">
        <h3>{t("nexus.relaunch")}</h3>
        <div class="kv">
          <span>{t("nexus.relaunchOn")}</span>
          <Switch checked={focus.autoRelaunch} onCheckedChange={(v) => edit([focus.userId], { autoRelaunch: v })} label={t("nexus.relaunchOn")} />
        </div>
        <label class="field-label" for="nexus-place">{t("nexus.relaunchPlace")}</label>
        <Input id="nexus-place" inputmode="numeric" placeholder={t("nexus.savedTarget")} bind:value={place} onchange={() => commitPlace(focus)} />
        <label class="field-label" for="nexus-job">{t("join.jobId")}</label>
        <Input id="nexus-job" bind:value={job} onchange={() => edit([focus.userId], { jobId: job })} />
        <label class="field-label" for="nexus-delay">{t("nexus.relaunchDelay")}</label>
        <Input id="nexus-delay" inputmode="decimal" bind:value={delay} onchange={() => commitDelay(focus)} />
      </div>

      <div class="sec">
        <Button variant="danger" onclick={() => (removeOpen = true)}>{t("nexus.remove")}</Button>
      </div>
    {:else}
      <p class="t3 pad">{t("nexus.noFocus")}</p>
    {/if}
  </aside>
</div>

<Dialog bind:open={addOpen} title={t("nexus.addTitle")} text={t("nexus.addText")} width={440}>
  <Input icon="search" placeholder={t("nexus.addFilter")} bind:value={addFilter} />
  <ul class="pick">
    {#each addable as a (a.userId)}
      <li>
        <Checkbox
          checked={picks.includes(a.userId)}
          label={a.username}
          onCheckedChange={(v) => (picks = v ? [...picks, a.userId] : picks.filter((x) => x !== a.userId))}
        />
        <span class="priv">{a.username}</span>
        <span class="t3">{a.groupTitle}</span>
      </li>
    {:else}
      <li class="t3">{t("nexus.addNone")}</li>
    {/each}
  </ul>
  <div class="acts">
    <Button onclick={() => (addOpen = false)}>{t("dialog.cancel")}</Button>
    <Button variant="primary" disabled={!picks.length} onclick={add}>{t("nexus.addN", { n: picks.length })}</Button>
  </div>
</Dialog>

{#if focus}
  <Prompt
    bind:open={removeOpen}
    title={t("nexus.removeTitle", { name: focus.username })}
    text={t("nexus.removeText")}
    confirmLabel={t("nexus.remove")}
    danger
    onconfirm={() => removeAccounts([focus.userId]).catch(fail)}
  />
{/if}

<style>
  .wrap {
    flex: 1;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 340px;
    min-height: 0;
  }
  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 20px 10px 18px;
  }
  .cnt {
    margin-left: auto;
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
  }
  .blank {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 0 20px 48px;
    text-align: center;
  }
  .blank h2 {
    font: 590 15px/22px var(--disp);
    color: var(--t1);
  }
  .blank p {
    color: var(--t2);
    max-width: 56ch;
  }
  .who,
  .st {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .nm {
    font-weight: 510;
    color: var(--t1);
  }
  .st {
    color: var(--t2);
  }
  .mono {
    font: 12px var(--mono);
  }
  .aux {
    border-left: 1px solid var(--line);
    min-height: 0;
    overflow: auto;
  }
  .sec {
    padding: 12px 16px;
    border-bottom: 1px solid var(--line-row);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .ttl {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  h2 {
    font: 590 15px/22px var(--disp);
    color: var(--t1);
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  h3 {
    font: 590 13px/20px var(--disp);
    color: var(--t1);
  }
  .sh {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .log {
    list-style: none;
    margin: 0;
    padding: 6px 8px;
    height: 180px;
    overflow: auto;
    background: var(--field);
    border-radius: var(--r-item);
    box-shadow: inset 0 0 0 1px var(--o-8);
    font: 12px/1.5 var(--mono);
    color: var(--t2);
    display: flex;
    /* Newest first in the DOM, shown at the bottom: the view stays pinned to new output. */
    flex-direction: column-reverse;
  }
  .log li {
    white-space: pre-wrap;
    word-break: break-word;
  }
  .when {
    color: var(--t4);
    margin-right: 6px;
  }
  .btns,
  .line {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .line :global(.inp) {
    flex: 1;
    min-width: 80px;
  }
  .end {
    justify-content: flex-end;
  }
  .hint {
    font-size: 12px;
  }
  .kv {
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: var(--t2);
  }
  .pad {
    padding: 16px;
  }
  .pick {
    list-style: none;
    margin: 10px 0;
    padding: 0;
    max-height: 280px;
    overflow: auto;
  }
  .pick li {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 32px;
    border-bottom: 1px solid var(--line-row);
  }
  .pick li .t3 {
    margin-left: auto;
    font-size: 12px;
  }
</style>
