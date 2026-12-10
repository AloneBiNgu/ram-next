<script lang="ts">
  import type { Snippet } from "svelte";
  import { Dialog } from "bits-ui";

  /**
   * Modal frame: scrim, pop surface and entry motion. `title`/`text` render the accessible heading and
   * description; `bare` drops the padding for content that lays itself out (command palette).
   * Inside, `.acts` is the right-aligned button row and `.err` an inline error line.
   */
  type Props = {
    open: boolean;
    title?: string;
    text?: string;
    label?: string;
    width?: number;
    top?: number;
    bare?: boolean;
    class?: string;
    children: Snippet;
  };
  let { open = $bindable(), title, text, label, width = 420, top = 120, bare = false, class: cls = "", children }: Props = $props();
</script>

<Dialog.Root bind:open>
  <Dialog.Portal>
    <Dialog.Overlay class="scrim" />
    <Dialog.Content class="dlg {bare ? 'bare' : ''} {cls}" aria-label={label} style="width: {width}px; top: {top}px">
      {#if title}<Dialog.Title class="dlg-title">{title}</Dialog.Title>{/if}
      {#if text}<Dialog.Description class="dlg-text">{text}</Dialog.Description>{/if}
      {@render children()}
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<style>
  :global(.scrim) {
    position: fixed;
    inset: 0;
    background: var(--scrim);
    z-index: 10;
    animation: dlg-fade var(--t-menu-in) var(--eoq);
  }
  :global(.dlg) {
    position: fixed;
    left: calc(50% + 106px);
    transform: translateX(-50%);
    padding: 18px;
    background: var(--pop);
    backdrop-filter: blur(20px);
    border-radius: var(--r-card);
    box-shadow: var(--pop-shadow);
    z-index: 11;
    overflow: hidden;
    animation: dlg-in var(--t-menu-in) var(--eoq);
  }
  :global(.dlg.bare) {
    padding: 0;
  }
  :global(.dlg:focus-visible) {
    outline: none;
  }
  @keyframes dlg-fade {
    from {
      opacity: 0;
    }
  }
  @keyframes dlg-in {
    from {
      opacity: 0;
      transform: translate(-50%, -4px);
    }
  }
  :global(.dlg-title) {
    font: 590 14px/20px var(--disp);
    color: var(--t1);
    margin-bottom: 6px;
  }
  :global(.dlg-text) {
    color: var(--t2);
    margin-bottom: 14px;
    max-width: 60ch;
  }
  :global(.dlg .acts) {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
    margin-top: 6px;
  }
  :global(.dlg .err) {
    color: var(--crit);
  }
</style>
