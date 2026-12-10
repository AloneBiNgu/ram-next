<script lang="ts">
  import type { Snippet } from "svelte";

  /**
   * One setting: label and hint on the left, the control (children) on the right.
   * `for` makes the label a real <label> for a text field; `plain` drops the row rule and height (inline in a panel).
   */
  type Props = { label: string; hint?: string; for?: string; plain?: boolean; children: Snippet };
  let { label, hint, for: forId, plain = false, children }: Props = $props();
</script>

<div class="row" class:plain>
  {#if forId}
    <label class="lbl" for={forId}><span>{label}</span>{#if hint}<small>{hint}</small>{/if}</label>
  {:else}
    <div class="lbl"><span>{label}</span>{#if hint}<small>{hint}</small>{/if}</div>
  {/if}
  {@render children()}
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    min-height: 56px;
    padding-block: 8px;
    border-bottom: 1px solid var(--line-row);
  }
  .row.plain {
    gap: 12px;
    min-height: 0;
    padding-block: 0;
    border-bottom: 0;
    margin: 12px 0 14px;
  }
  .lbl {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  small {
    color: var(--t3);
    font-size: 12px;
  }
</style>
