<script lang="ts">
  import { untrack } from "svelte";
  import { t } from "../../lib/i18n/index.svelte";
  import { errorText } from "../../lib/errors";
  import { clampInt } from "../../lib/settings.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Dialog from "../../lib/ui/Dialog.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import Switch from "../../lib/ui/Switch.svelte";
  import SettingRow from "../../lib/ui/SettingRow.svelte";
  import CpuPicker from "./CpuPicker.svelte";
  import { PRIORITIES, allCpus, loadStatus, procs, rulesGet, rulesSet, type Priority } from "./procs.svelte";

  /** Per-account resource rules for `ids` (the first account's rules are shown; saving sets them on all). */
  let { open = $bindable(), ids }: { open: boolean; ids: number[] } = $props();

  let priority: Priority | "" = $state("");
  let limitCpus = $state(false);
  let mask = $state(0);
  let autoMinimize = $state(false);
  let autoTrim = $state(false);
  let fps = $state("");
  let error = $state("");
  let busy = $state(false);

  async function load(id: number) {
    error = "";
    try {
      await loadStatus();
      const r = await rulesGet(id);
      priority = r.priority ?? "";
      limitCpus = r.affinity != null;
      mask = r.affinity ?? allCpus(procs.status.cpus);
      autoMinimize = r.autoMinimize;
      autoTrim = r.autoTrim;
      fps = r.maxFps == null ? "" : String(r.maxFps);
    } catch (e) {
      error = errorText(e, "procs", "launch");
    }
  }

  $effect(() => {
    if (open && ids.length) untrack(() => load(ids[0]));
  });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (limitCpus && mask === 0) {
      error = t("procs.err.affinity_invalid");
      return;
    }
    busy = true;
    error = "";
    try {
      await rulesSet(ids, {
        priority: priority || null,
        affinity: limitCpus ? mask : null,
        autoMinimize,
        autoTrim,
        maxFps: fps.trim() ? clampInt(fps, 1, 1000, 60) : null,
      });
      open = false;
    } catch (err) {
      error = errorText(err, "procs", "launch");
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:open title={t("rules.title", { n: ids.length })} text={t("rules.text")} width={480}>
  <form onsubmit={save}>
    <label class="lbl" for="rules-priority">{t("rules.priority")}</label>
    <select id="rules-priority" bind:value={priority}>
      <option value="">{t("rules.priorityNone")}</option>
      {#each PRIORITIES as p (p)}<option value={p}>{t(`procs.priority.${p}`)}</option>{/each}
    </select>
    <SettingRow plain label={t("rules.affinity")} hint={t("rules.affinityHint")}>
      <Switch bind:checked={limitCpus} label={t("rules.affinity")} />
    </SettingRow>
    {#if limitCpus}<CpuPicker cpus={procs.status.cpus} bind:mask />{/if}
    <SettingRow plain label={t("rules.autoMinimize")} hint={t("rules.autoMinimizeHint")}>
      <Switch bind:checked={autoMinimize} label={t("rules.autoMinimize")} />
    </SettingRow>
    <SettingRow plain label={t("rules.autoTrim")} hint={t("rules.autoTrimHint")}>
      <Switch bind:checked={autoTrim} label={t("rules.autoTrim")} />
    </SettingRow>
    <label class="lbl" for="rules-fps">{t("rules.fps")}</label>
    <Input id="rules-fps" inputmode="numeric" placeholder={t("rules.fpsNone")} bind:value={fps} />
    <p class="t3 hint">{t("rules.fpsHint")}</p>
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    <div class="acts">
      <Button type="button" onclick={() => (open = false)}>{t("dialog.cancel")}</Button>
      <Button type="submit" variant="primary" disabled={busy}>{t("dialog.save")}</Button>
    </div>
  </form>
</Dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .lbl {
    font-size: 12px;
    color: var(--t3);
    margin-top: 4px;
  }
  .hint {
    font-size: 12px;
  }
  select {
    height: 30px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--r-item);
    background: var(--field);
    color: var(--t1);
    font: inherit;
    box-shadow: inset 0 0 0 1px var(--o-8);
  }
</style>
