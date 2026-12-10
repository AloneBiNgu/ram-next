<script lang="ts">
  import { Checkbox } from "bits-ui";
  import Icon from "../Icon.svelte";

  type Props = { checked: boolean; indeterminate?: boolean; label: string; onCheckedChange: (v: boolean) => void };
  let { checked, indeterminate = false, label, onCheckedChange }: Props = $props();
</script>

<Checkbox.Root {checked} {indeterminate} {onCheckedChange} aria-label={label} class="cb" tabindex={-1}>
  {#snippet children({ checked, indeterminate })}
    {#if indeterminate}<Icon name="minus" size={10} />{:else if checked}<Icon name="check" size={10} />{/if}
  {/snippet}
</Checkbox.Root>

<style>
  :global(.cb) {
    width: 14px;
    height: 14px;
    border-radius: 4px;
    box-shadow: inset 0 0 0 1.5px var(--t4);
    display: grid;
    place-items: center;
    margin-left: 4px;
    color: var(--check-ink);
  }
  :global(.cb) :global(svg) {
    stroke-width: 3;
  }
  :global(.row:hover .cb[data-state="unchecked"]) {
    box-shadow: inset 0 0 0 1.5px var(--t3);
  }
  :global(.cb[data-state="checked"]),
  :global(.cb[data-state="indeterminate"]) {
    background: var(--clay);
    box-shadow: none;
  }
</style>
