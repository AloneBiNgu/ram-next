<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";

  type Props = HTMLAttributes<HTMLDivElement> & { cols: string; label: string; head: Snippet; children: Snippet };
  let { cols, label, head, children, ...rest }: Props = $props();
</script>

<!-- Dense grid list: div rows so hover/selection/focus are one rule each. Rows use class "r". -->
<div class="list" role="grid" aria-label={label} aria-multiselectable="true" style:--cols={cols} {...rest}>
  <div class="r thead" role="row">{@render head()}</div>
  {@render children()}
</div>

<style>
  .list {
    flex: 1;
    min-height: 0;
    overflow: auto;
    font-variant-numeric: tabular-nums;
  }
  .list :global(.r) {
    display: grid;
    grid-template-columns: var(--cols);
    align-items: center;
    padding: 0 12px;
  }
  .list :global(.r > *) {
    padding: 0 8px;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .list :global(.r .num) {
    text-align: right;
  }
  .thead {
    height: 30px;
    border-bottom: 1px solid var(--line);
    position: sticky;
    top: 0;
    background: var(--card);
    z-index: 1;
  }
</style>
