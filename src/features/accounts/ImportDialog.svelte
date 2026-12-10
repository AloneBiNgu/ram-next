<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Dialog from "../../lib/ui/Dialog.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import { importUpstream, pickUpstreamFile, type AppError, type ImportReport } from "./store.svelte";

  let { open = $bindable() }: { open: boolean } = $props();

  let path: string | null = $state(null);
  let password = $state("");
  let needsPassword = $state(false);
  let busy = $state(false);
  let error: string | null = $state(null);
  let report: ImportReport | null = $state(null);

  $effect(() => {
    if (open) {
      path = null;
      password = "";
      needsPassword = false;
      error = null;
      report = null;
    }
  });

  async function pick() {
    try {
      const p = await pickUpstreamFile();
      if (!p) return;
      path = p;
      needsPassword = false;
      error = null;
      report = null;
    } catch (err) {
      error = t("import.failed", { msg: (err as AppError).message ?? String(err) });
    }
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!path || busy) return;
    busy = true;
    error = null;
    try {
      report = await importUpstream(path, needsPassword ? password : null);
    } catch (err) {
      const { code, message } = err as AppError;
      if (code === "import_needs_password") needsPassword = true;
      else if (code === "import_wrong_password") error = t("import.wrongPassword");
      else if (code === "import_unreadable") error = t("import.unreadable");
      else error = t("import.failed", { msg: message ?? String(err) });
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:open title={t("import.title")} text={t("import.text")}>
  <form onsubmit={submit}>
    {#if report}
      <p class="sum" role="status">{t("import.summary", { added: report.added, updated: report.updated, skipped: report.skipped })}</p>
      <div class="acts"><Button type="button" variant="primary" onclick={() => (open = false)}>{t("import.done")}</Button></div>
    {:else}
      <div class="file">
        <span class="path" class:t3={!path} title={path ?? undefined}>{path ?? t("import.noFile")}</span>
        <Button type="button" variant="raised" icon="note" onclick={pick}>{t("import.pick")}</Button>
      </div>
      {#if needsPassword}
        <label for="import-pw">{t("import.passwordLabel")}</label>
        <Input id="import-pw" type="password" bind:value={password} />
      {/if}
      {#if error}<p class="err" role="alert">{error}</p>{/if}
      <div class="acts">
        <Button type="button" onclick={() => (open = false)}>{t("dialog.cancel")}</Button>
        <Button type="submit" variant="primary" disabled={!path || busy || (needsPassword && !password)}>
          {busy ? t("import.working") : t("import.run")}
        </Button>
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
  .file {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--t2);
  }
  label {
    font-size: 12px;
    color: var(--t3);
  }
  .sum {
    color: var(--t1);
  }
</style>
