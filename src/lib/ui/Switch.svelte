<script lang="ts">
  import type { Snippet } from "svelte";
  import { Switch } from "bits-ui";

  type Props = {
    checked?: boolean;
    onCheckedChange?: (v: boolean) => void;
    /** Required when there is no visible label child. */
    label?: string;
    /** "pill": the whole header pill is the switch (icon + text + track). */
    variant?: "plain" | "pill";
    children?: Snippet;
  };
  let { checked = $bindable(false), onCheckedChange, label, variant = "plain", children }: Props = $props();
</script>

<Switch.Root bind:checked {onCheckedChange} aria-label={label} class="sw {variant}">
  {@render children?.()}
  <span class="track"><Switch.Thumb class="knob" /></span>
</Switch.Root>

<style>
  :global(.sw) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  :global(.sw.pill) {
    height: var(--h-control);
    padding: 0 10px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 510;
    color: var(--t2);
    white-space: nowrap;
    transition:
      background-color var(--t-out) var(--eoq),
      color var(--t-out) var(--eoq);
  }
  :global(.sw.pill:hover) {
    background: var(--o-5);
    color: var(--t1);
    transition: none;
  }
  .track {
    width: 26px;
    height: 15px;
    border-radius: 9px;
    background: var(--switch-off);
    position: relative;
    flex: none;
    transition: background-color var(--t-quick) var(--eoq);
  }
  :global(.sw[data-state="checked"]) .track {
    background: var(--clay);
  }
  .track :global(.knob) {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 11px;
    height: 11px;
    border-radius: 50%;
    background: var(--knob-off);
    transition: transform var(--t-quick) var(--eoq);
  }
  .track :global(.knob[data-state="checked"]) {
    transform: translateX(11px);
    background: var(--knob-on);
  }
</style>
