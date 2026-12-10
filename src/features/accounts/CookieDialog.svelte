<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Dialog from "../../lib/ui/Dialog.svelte";
  import Textarea from "../../lib/ui/Textarea.svelte";
  import { addCookies, type AddReport, type AppError } from "./store.svelte";
  import { cookieCount } from "./add.svelte";

  /** `run` = add as soon as it opens (text dropped on the window); reset after use. */
  let { open = $bindable(), text = $bindable(""), run = $bindable(false) }: { open: boolean; text?: string; run?: boolean } = $props();

  let busy = $state(false);
  let error: string | null = $state(null);
  let report: AddReport | null = $state(null);
  const count = $derived(cookieCount(text));

  async function add() {
    if (busy || !count) return;
    busy = true;
    error = null;
    try {
      report = await addCookies(text);
      text = ""; // drop the cookies from the page as soon as the backend has them
    } catch (err) {
      error = t("add.failed", { msg: (err as AppError).message ?? String(err) });
    } finally {
      busy = false;
    }
  }

  $effect(() => {
    if (!open) return;
    report = null;
    error = null;
    if (run) {
      run = false;
      add();
    }
  });

  function submit(e: SubmitEvent) {
    e.preventDefault();
    add();
  }
</script>

<Dialog bind:open title={t("add.cookieTitle")} text={report ? undefined : t("add.cookieText")} width={480}>
  <form onsubmit={submit}>
    {#if report}
      {@const problems = [...report.invalid.map((l) => t("add.invalidItem", { l })), ...report.failed.map((l) => t("add.failedItem", { l }))]}
      <p class="sum" role="status">
        {t("add.summary", { added: report.added, updated: report.updated, invalid: report.invalid.length, duplicates: report.duplicates })}
        {#if report.failed.length}{t("add.summaryFailed", { n: report.failed.length })}{/if}
      </p>
      {#if problems.length}
        <details>
          <summary>{t("add.problems", { n: problems.length })}</summary>
          <ul>
            {#each problems as p, i (i)}<li>{p}</li>{/each}
          </ul>
        </details>
      {/if}
      <div class="acts">
        <Button type="button" onclick={() => (report = null)}>{t("add.another")}</Button>
        <Button type="button" variant="primary" onclick={() => (open = false)}>{t("import.done")}</Button>
      </div>
    {:else}
      <Textarea
        mono
        bind:value={text}
        rows={7}
        aria-label={t("add.cookieTitle")}
        placeholder={t("add.cookiePlaceholder")}
        disabled={busy}
        count={t("add.detected", { n: count })}
      />
      {#if error}<p class="err" role="alert">{error}</p>{/if}
      <div class="acts">
        <Button type="button" onclick={() => (open = false)}>{t("dialog.cancel")}</Button>
        <Button type="submit" variant="primary" disabled={!count || busy}>{busy ? t("add.checking", { n: count }) : t("add.cookieRun", { n: count })}</Button>
      </div>
    {/if}
  </form>
</Dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .sum {
    color: var(--t1);
  }
  details {
    color: var(--t2);
    font-size: 12.5px;
  }
  summary {
    cursor: default;
    color: var(--t2);
  }
  summary:hover {
    color: var(--t1);
  }
  ul {
    margin: 6px 0 0;
    padding-left: 18px;
    max-height: 160px;
    overflow: auto;
    font-variant-numeric: tabular-nums;
  }
</style>
