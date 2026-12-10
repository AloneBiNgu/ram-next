<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "../Icon.svelte";

  type Props = { sort?: "ascending" | "descending" | null; num?: boolean; onsort?: () => void; children: Snippet };
  let { sort = null, num = false, onsort, children }: Props = $props();
</script>

<!-- No whitespace around the button: a stray space would overflow narrow numeric columns into an ellipsis. -->
<span role="columnheader" class:num aria-sort={sort ?? undefined}
  >{#if onsort}<button class:active={sort} onclick={onsort}
      >{@render children()}<Icon name={sort === "ascending" ? "up" : sort === "descending" ? "downArrow" : "sort"} size={11} /></button
    >{:else}{@render children()}{/if}</span
>

<style>
  button {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font: 510 12px/1 var(--ui);
    color: var(--t3);
    height: 30px;
    transition: color var(--t-out) var(--eoq);
  }
  /* Flex cell: when a label is wider than its column, the (rest-hidden) sort icon is clipped, never the text. */
  span {
    display: flex;
  }
  .num {
    justify-content: flex-end;
  }
  .num button {
    flex-direction: row-reverse;
  }
  button :global(svg) {
    opacity: 0;
    transition: opacity var(--t-out) var(--eoq);
  }
  button:hover {
    color: var(--t1);
    transition-duration: 0s;
  }
  button:hover :global(svg) {
    opacity: 0.6;
    transition-duration: 0s;
  }
  .active {
    color: var(--t2);
  }
  button.active :global(svg) {
    opacity: 1;
  }
</style>
