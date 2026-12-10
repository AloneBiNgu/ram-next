<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Dialog from "../../lib/ui/Dialog.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import Textarea from "../../lib/ui/Textarea.svelte";

  /** Confirm or one-field edit dialog. `field` omitted = plain confirm. */
  type Props = {
    open: boolean;
    title: string;
    text?: string;
    field?: "input" | "textarea";
    value?: string;
    max?: number;
    suggestions?: string[];
    confirmLabel: string;
    danger?: boolean;
    onconfirm: (value: string) => void;
  };
  let { open = $bindable(), title, text, field, value = $bindable(""), max, suggestions = [], confirmLabel, danger = false, onconfirm }: Props = $props();

  const tooLong = $derived(max != null && [...value].length > max);

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (tooLong) return;
    open = false;
    onconfirm(value);
  }
</script>

<Dialog bind:open {title} {text}>
  <form onsubmit={submit}>
    {#if field === "input"}
      <Input bind:value aria-label={title} aria-invalid={tooLong} />
      {#if max != null}<p class="count" class:over={tooLong}>{[...value].length} / {max}</p>{/if}
    {:else if field === "textarea"}
      <Textarea bind:value aria-label={title} rows={6} over={tooLong} count={max != null ? `${[...value].length} / ${max}` : undefined} />
    {/if}
    {#if suggestions.length}
      <div class="chips">
        {#each suggestions as s (s)}
          <button type="button" class="chip" aria-pressed={s === value} onclick={() => (value = s)}>{s}</button>
        {/each}
      </div>
    {/if}
    <div class="acts">
      <Button type="button" onclick={() => (open = false)}>{t("dialog.cancel")}</Button>
      <Button type="submit" variant={danger ? "danger" : "primary"} disabled={tooLong}>{confirmLabel}</Button>
    </div>
  </form>
</Dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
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
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    height: 24px;
    padding: 0 9px;
    border-radius: 999px;
    font-size: 12px;
    color: var(--t2);
    box-shadow: var(--ring);
    transition: background-color var(--t-out) var(--eoq);
  }
  .chip:hover {
    background: var(--o-5);
    color: var(--t1);
    transition-duration: 0s;
  }
  .chip[aria-pressed="true"] {
    background: var(--clay-tint-hi);
    color: var(--t1);
    box-shadow: inset 0 0 0 1px var(--clay-line);
  }
</style>
