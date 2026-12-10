<script lang="ts">
  import type { HTMLInputAttributes } from "svelte/elements";
  import Icon, { type IconName } from "./Icon.svelte";

  type Props = HTMLInputAttributes & { value?: string; icon?: IconName; tag?: string; ref?: HTMLInputElement | null };
  let { value = $bindable(""), icon, tag, ref = $bindable(null), ...rest }: Props = $props();
</script>

<div class="inp">
  {#if icon}<Icon name={icon} />{/if}
  <input bind:value bind:this={ref} spellcheck="false" autocomplete="off" {...rest} />
  {#if tag}<span class="tag">{tag}</span>{/if}
</div>

<style>
  .inp {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 30px;
    padding: 0 6px 0 10px;
    background: var(--field);
    border-radius: var(--r-item);
    box-shadow: inset 0 0 0 1px var(--o-8);
    color: var(--t3);
    transition: box-shadow var(--t-quick) var(--eoq);
  }
  .inp:hover {
    box-shadow: inset 0 0 0 1px var(--o-14);
  }
  .inp:focus-within {
    box-shadow:
      inset 0 0 0 1px var(--clay-line),
      0 0 0 3px var(--clay-glow);
  }
  input {
    flex: 1;
    min-width: 0;
    background: none;
    border: 0;
    outline: 0;
    color: var(--t1);
    font: inherit;
    font-variant-numeric: tabular-nums;
  }
  input::placeholder {
    color: var(--t3);
  }
  .tag {
    font-size: 11.5px;
    color: var(--t2);
    background: var(--o-6);
    border-radius: 4px;
    padding: 2px 6px;
    white-space: nowrap;
  }
</style>
