<script lang="ts">
  import type { Snippet } from "svelte";

  /** Title of one section of the settings page. */
  let { children }: { children: Snippet } = $props();
</script>

<h2>{@render children()}</h2>

<style>
  h2 {
    font: 590 13px/20px var(--disp);
    color: var(--t1);
    margin: 28px 0 4px;
  }
</style>
