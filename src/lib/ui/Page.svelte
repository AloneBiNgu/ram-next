<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  /** Single-column page in the card. With `empty`, shows the centred empty state instead of children. */
  let { title, empty, icon, children }: { title: string; empty?: string; icon?: IconName; children?: Snippet } = $props();
</script>

<main class="page">
  <h1>{title}</h1>
  {#if empty}
    <div class="empty">
      {#if icon}<Icon name={icon} size={14} />{/if}
      <p>{empty}</p>
    </div>
  {:else}
    {@render children?.()}
  {/if}
</main>

<style>
  .page {
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: auto;
    padding: 14px 20px 20px;
  }
  h1 {
    font: 590 20px/28px var(--disp);
    letter-spacing: -0.015em;
    margin-bottom: 16px;
  }
  .empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    color: var(--t4);
    padding-bottom: 48px;
  }
  .empty p {
    color: var(--t2);
    max-width: 52ch;
    text-align: center;
  }
</style>
