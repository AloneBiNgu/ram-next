<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Checkbox from "../../lib/ui/table/Checkbox.svelte";
  import { allCpus } from "./procs.svelte";

  /** Affinity mask editor: one box per logical CPU (bit n = CPU n). */
  let { cpus, mask = $bindable() }: { cpus: number; mask: number } = $props();

  const all = $derived(allCpus(cpus));
  const on = (i: number) => Math.floor(mask / 2 ** i) % 2 === 1;
  const flip = (i: number, v: boolean) => (mask += (v ? 1 : -1) * 2 ** i);
</script>

<div class="cpus" role="group" aria-label={t("procs.cpus")}>
  <label class="one all">
    <Checkbox checked={mask === all} indeterminate={mask > 0 && mask !== all} label={t("procs.cpuAll")} onCheckedChange={(v) => (mask = v ? all : 0)} />
    {t("procs.cpuAll")}
  </label>
  {#each { length: cpus }, i (i)}
    <label class="one">
      <Checkbox checked={on(i)} label={t("procs.cpu", { n: i })} onCheckedChange={(v) => v !== on(i) && flip(i, v)} />
      {i}
    </label>
  {/each}
</div>

<style>
  .cpus {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(52px, 1fr));
    gap: 6px 8px;
  }
  .one {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--t2);
    font-variant-numeric: tabular-nums;
  }
  .all {
    grid-column: 1 / -1;
  }
</style>
