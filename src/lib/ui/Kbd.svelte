<script lang="ts">
  let { keys, size = "md" }: { keys: string[]; size?: "md" | "sm" } = $props();
</script>

{#each keys as k, i (i)}<kbd class={size}>{k}</kbd>{/each}

<style>
  kbd {
    display: inline-grid;
    place-items: center;
    min-width: 20px;
    height: 20px;
    padding: 0 5px;
    border-radius: 5px;
    font: 510 11px/1 var(--ui);
    color: var(--t2);
    background: var(--o-6);
    box-shadow: inset 0 0 0 0.5px var(--o-10);
  }
  kbd + kbd {
    margin-left: 3px;
  }
  .sm {
    height: 18px;
    min-width: 18px;
    font-size: 10.5px;
  }
</style>
