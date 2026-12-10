<script lang="ts">
  import { t } from "../i18n/index.svelte";
  import { toast } from "../toast.svelte";
  import IconButton from "./IconButton.svelte";
  import StateGlyph from "./StateGlyph.svelte";
</script>

{#if toast.message}
  <div class="toast" role="alert">
    <StateGlyph state="expired" />
    <p>{t(toast.message.key, toast.message.vars)}</p>
    <IconButton icon="x" size={12} label={t("toast.dismiss")} onclick={() => (toast.message = null)} />
  </div>
{/if}

<style>
  .toast {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 20;
    width: 360px;
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 14px 12px 14px 14px;
    border-radius: var(--r-item);
    background: var(--card);
    color: var(--t2);
    box-shadow: var(--pop-shadow);
  }
  .toast :global(svg) {
    margin-top: 2px;
  }
  p {
    flex: 1;
  }
  .toast :global(.ib) {
    width: 22px;
    height: 22px;
    margin: -2px 0;
  }
</style>
