<script lang="ts" module>
  export type AccountState = "playing" | "idle" | "launching" | "expired" | "online" | "studio";
</script>

<script lang="ts">
  // 14px fill-level circle family (distill §5): colour lives only here.
  let { state, size = 14 }: { state: AccountState; size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 14 14" aria-hidden="true">
  {#if state === "playing"}
    <circle cx="7" cy="7" r="5.9" fill="none" stroke="var(--ok)" stroke-width="1.6" />
    <circle cx="7" cy="7" r="3.3" fill="var(--ok)" />
  {:else if state === "idle"}
    <circle cx="7" cy="7" r="5.9" fill="none" stroke="var(--t3)" stroke-width="1.6" />
  {:else if state === "launching"}
    <circle cx="7" cy="7" r="5.9" fill="none" stroke="var(--info)" stroke-width="1.6" />
    <path class="spin" d="M7 3.7a3.3 3.3 0 0 1 0 6.6z" fill="var(--info)" />
  {:else if state === "online"}
    <circle cx="7" cy="7" r="5.9" fill="none" stroke="var(--info)" stroke-width="1.6" />
    <circle cx="7" cy="7" r="2.2" fill="var(--info)" />
  {:else if state === "studio"}
    <circle cx="7" cy="7" r="5.9" fill="none" stroke="var(--info)" stroke-width="1.6" />
    <rect x="4.6" y="4.6" width="4.8" height="4.8" rx="1" fill="var(--info)" />
  {:else}
    <circle cx="7" cy="7" r="6.7" fill="var(--crit)" />
    <path d="M7 3.9v3.7" stroke="var(--card)" stroke-width="1.7" stroke-linecap="round" />
    <circle cx="7" cy="10" r="1" fill="var(--card)" />
  {/if}
</svg>

<style>
  svg {
    flex: none;
    display: block;
  }
  .spin {
    transform-origin: 7px 7px;
    animation: spin 1.2s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
