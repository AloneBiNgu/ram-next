<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";

  type Props = HTMLAttributes<HTMLDivElement> & { selected?: boolean; focused?: boolean; children: Snippet };
  let { selected = false, focused = false, children, ...rest }: Props = $props();
</script>

<!-- Roving tabindex: only the focused row is in the tab order. -->
<div class="r row" class:sel={selected} class:focus={focused} role="row" aria-selected={selected} tabindex={focused ? 0 : -1} {...rest}>
  {@render children()}
</div>

<style>
  .row {
    height: var(--h-row);
    border-bottom: 1px solid var(--line-row);
    color: var(--t2);
    cursor: default;
    transition: background-color var(--t-out) var(--eoq);
  }
  .row:hover {
    background: var(--hover);
    transition-duration: 0s;
  }
  .sel {
    background: var(--clay-tint);
  }
  .sel:hover {
    background: var(--clay-tint-hi);
  }
  .row:focus-visible,
  .focus {
    outline: 1px solid var(--clay-line);
    outline-offset: -1px;
    border-radius: 0;
  }
</style>
