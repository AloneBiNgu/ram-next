<script lang="ts">
  import type { HTMLTextareaAttributes } from "svelte/elements";

  /** Multi-line field. `count` = right-aligned status line under it (live counts, length), `over` turns it red; `mono` for pasted data. */
  type Props = HTMLTextareaAttributes & { value?: string; mono?: boolean; count?: string; over?: boolean };
  let { value = $bindable(""), mono = false, count, over = false, ...rest }: Props = $props();
</script>

<textarea class:mono bind:value spellcheck="false" aria-invalid={over || undefined} {...rest}></textarea>
{#if count != null}<p class="count" class:over role="status">{count}</p>{/if}

<style>
  textarea {
    width: 100%;
    resize: vertical;
    padding: 8px 10px;
    background: var(--field);
    border: 0;
    border-radius: var(--r-item);
    box-shadow: inset 0 0 0 1px var(--o-8);
    color: var(--t1);
    font: inherit;
    outline: 0;
  }
  textarea:focus {
    box-shadow:
      inset 0 0 0 1px var(--clay-line),
      0 0 0 3px var(--clay-glow);
  }
  .mono {
    font: 12px/1.5 var(--mono);
    word-break: break-all;
  }
  .count {
    align-self: flex-end;
    font-size: 12px;
    color: var(--t3);
    font-variant-numeric: tabular-nums;
  }
  .over {
    color: var(--crit);
  }
</style>
