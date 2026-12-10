<script lang="ts">
  import type { HTMLAttributes } from "svelte/elements";
  import Icon from "../Icon.svelte";

  type Props = HTMLAttributes<HTMLDivElement> & { name: string; color: string; count: number; collapsed?: boolean; toggleLabel: string; ontoggle?: () => void };
  let { name, color, count, collapsed = false, toggleLabel, ontoggle, ...rest }: Props = $props();
</script>

<div class="r band" role="row" {...rest}>
  <span></span>
  <span class="lab" role="gridcell">
    <button class="caret" class:collapsed aria-expanded={!collapsed} aria-label={toggleLabel} onclick={ontoggle}><Icon name="down" size={10} /></button>
    <span class="slot"><i class="swatch" style:background={color}></i></span>{name}<span class="c">{count}</span>
  </span>
</div>

<style>
  .band {
    height: var(--h-band);
    background: var(--band);
    color: var(--t2);
    font-weight: 510;
    font-size: 12px;
  }
  .lab {
    display: flex;
    align-items: center;
    gap: 8px;
    grid-column: 2 / -1;
  }
  .slot {
    width: 20px;
    display: grid;
    place-items: center;
  }
  .swatch {
    width: 8px;
    height: 8px;
    border-radius: 2px;
    display: block;
  }
  .c {
    color: var(--t3);
    font-weight: 400;
  }
  .caret {
    display: grid;
    place-items: center;
    margin-left: -6px;
    width: 18px;
    height: 18px;
    border-radius: 4px;
    color: var(--t3);
    transition: transform var(--t-quick) var(--eoq);
  }
  .caret :global(svg) {
    stroke-width: 2.4;
  }
  .caret:hover {
    color: var(--t1);
  }
  .collapsed {
    transform: rotate(-90deg);
  }
</style>
