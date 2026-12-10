<script lang="ts">
  import { untrack } from "svelte";
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Dialog from "../../lib/ui/Dialog.svelte";
  import Checkbox from "../../lib/ui/table/Checkbox.svelte";
  import { bulk, cancelRun, runBulk, type Check } from "./utils.svelte";
  import { errorText } from "../../lib/errors";

  /** Read-only checks over the selected accounts; results land in the table's columns. */
  let { open = $bindable(), ids }: { open: boolean; ids: number[] } = $props();

  const CHECKS: Check[] = ["cookie", "robux", "limiteds"];
  const picked = $state<Record<Check, boolean>>({ cookie: true, robux: true, limiteds: false });
  let note: { ok: boolean; text: string } | null = $state(null);
  /** Ids of the run on screen (the selection may change while it runs). */
  let runIds: number[] = $state([]);

  // A fresh dialog clears the last outcome, unless a run is still going (reopened mid-run).
  $effect(() => {
    if (open) untrack(() => !bulk.running && (note = null));
  });

  const checks = $derived(CHECKS.filter((c) => picked[c]));

  async function start(e: SubmitEvent) {
    e.preventDefault();
    if (bulk.running || !checks.length || !ids.length) return;
    runIds = [...ids];
    note = null;
    try {
      const cancelled = await runBulk(runIds, checks);
      const invalid = runIds.filter((id) => bulk.rows.get(id)?.cookie === false).length;
      note = { ok: true, text: t(cancelled ? "bulk.cancelled" : "bulk.done", { n: bulk.done, total: runIds.length, invalid }) };
    } catch (err) {
      note = { ok: false, text: errorText(err, "utils") };
    }
  }
</script>

<Dialog bind:open title={t("bulk.title", { n: ids.length })} text={t("bulk.text")}>
  <form onsubmit={start}>
    <div class="checks" role="group" aria-label={t("bulk.checks")}>
      {#each CHECKS as c (c)}
        <span class="ck">
          <Checkbox checked={picked[c]} label={t(`bulk.check.${c}`)} onCheckedChange={(v) => (picked[c] = v)} />
          <span aria-hidden="true">{t(`bulk.check.${c}`)}</span>
        </span>
      {/each}
    </div>
    {#if bulk.running}
      <div class="prog" role="status">
        <span>{t("bulk.progress", { done: bulk.done, total: bulk.total })}</span>
        <progress max={bulk.total || 1} value={bulk.done}></progress>
      </div>
    {/if}
    {#if note}<p class={note.ok ? "ok" : "err"} role={note.ok ? "status" : "alert"}>{note.text}</p>{/if}
    <div class="acts">
      {#if bulk.running}
        <Button type="button" onclick={() => cancelRun()}>{t("utils.stop")}</Button>
      {:else}
        <Button type="button" onclick={() => (open = false)}>{t("utils.close")}</Button>
      {/if}
      <Button type="submit" variant="primary" disabled={bulk.running || !checks.length || !ids.length}>{t("bulk.run")}</Button>
    </div>
  </form>
</Dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .checks {
    display: flex;
    gap: 18px;
  }
  .ck {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--t2);
  }
  .prog {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--t2);
    font-variant-numeric: tabular-nums;
  }
  progress {
    flex: 1;
    height: 4px;
    appearance: none;
    border: 0;
    border-radius: 2px;
    background: var(--o-8);
    overflow: hidden;
  }
  progress::-webkit-progress-bar {
    background: var(--o-8);
  }
  progress::-webkit-progress-value {
    background: var(--clay);
  }
</style>
