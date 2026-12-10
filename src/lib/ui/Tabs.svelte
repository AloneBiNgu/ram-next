<script lang="ts" generics="V extends string">
  import { Tabs } from "bits-ui";
  import StateGlyph, { type AccountState } from "./StateGlyph.svelte";

  type Item = { value: V; label: string; count?: number; glyph?: AccountState };
  let { value = $bindable(), items, label }: { value: V; items: Item[]; label: string } = $props();
</script>

<!-- Pill tabs used as a filter or segmented choice; no panels. -->
<Tabs.Root bind:value={() => value, (v) => (value = v as V)}>
  <Tabs.List aria-label={label} class="pills">
    {#each items as it (it.value)}
      <Tabs.Trigger value={it.value} class="pt">
        {#if it.glyph}<StateGlyph state={it.glyph} size={12} />{/if}
        {it.label}
        {#if it.count != null}<span class="n">{it.count}</span>{/if}
      </Tabs.Trigger>
    {/each}
  </Tabs.List>
</Tabs.Root>

<style>
  :global(.pills) {
    display: flex;
    gap: 6px;
  }
  :global(.pt) {
    height: var(--h-control);
    padding: 0 10px;
    border-radius: 999px;
    color: var(--t3);
    font: 510 12px/1 var(--ui);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
    transition:
      background-color var(--t-out) var(--eoq),
      color var(--t-out) var(--eoq);
  }
  :global(.pt:hover) {
    color: var(--t1);
    background: var(--o-4);
    transition-duration: 0s;
  }
  :global(.pt[data-state="active"]) {
    background: var(--band);
    color: var(--t1);
    box-shadow: var(--ring);
  }
  .n {
    color: var(--t3);
    font-variant-numeric: tabular-nums;
  }
</style>
