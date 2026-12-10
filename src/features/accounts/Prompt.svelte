<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Dialog from "../../lib/ui/Dialog.svelte";
  import Input from "../../lib/ui/Input.svelte";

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
    {:else if field === "textarea"}
      <textarea bind:value aria-label={title} aria-invalid={tooLong} rows="6" spellcheck="false"></textarea>
    {/if}
    {#if max != null && field}
      <p class="count" class:over={tooLong}>{[...value].length} / {max}</p>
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
