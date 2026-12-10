<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";
  import Icon, { type IconName } from "./Icon.svelte";

  type Props = HTMLButtonAttributes & {
    variant?: "ghost" | "raised" | "primary" | "join" | "danger";
    size?: "md" | "sm";
    icon?: IconName;
    children?: Snippet;
  };
  let { variant = "ghost", size = "md", icon, children, class: cls = "", ...rest }: Props = $props();
</script>

<button class="btn {variant} {size} {cls}" {...rest}>
  {#if icon}<Icon name={icon} size={variant === "join" ? 14 : 13} class={variant === "join" ? "solid" : ""} />{/if}
  {@render children?.()}
</button>

<style>
  .btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: var(--h-control);
    padding: 0 10px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 510;
    color: var(--t2);
    white-space: nowrap;
    transition:
      background-color var(--t-out) var(--eoq),
      color var(--t-out) var(--eoq),
      box-shadow var(--t-out) var(--eoq);
  }
  .btn:hover:not(:disabled) {
    background: var(--o-5);
    color: var(--t1);
    transition: none;
  }
  .btn:disabled {
    color: var(--t4);
  }
  .sm {
    height: 24px;
    padding: 0 9px;
  }
  .raised {
    background: var(--raised);
    box-shadow: var(--ring);
    color: var(--t1);
  }
  .raised:hover:not(:disabled) {
    background: var(--raised-hover);
    box-shadow: var(--ring-hi);
  }
  .primary {
    background: var(--inv);
    color: var(--inv-ink);
    box-shadow: 0 0.5px 1px 1px var(--shadow-drop);
  }
  .primary:hover:not(:disabled) {
    background: var(--inv-hover);
    color: var(--inv-ink);
  }
  .danger {
    height: 22px;
    padding: 0 9px;
    font-size: 11.5px;
    color: var(--t1);
    box-shadow: inset 0 0 0 1px var(--crit-line);
  }
  .danger:hover:not(:disabled) {
    background: var(--crit-tint);
  }
  .join {
    width: 100%;
    height: 32px;
    justify-content: center;
    gap: 8px;
    border-radius: 8px;
    background: var(--clay);
    color: var(--clay-ink);
    font: 590 13px/1 var(--ui);
    box-shadow:
      inset 0 1px 0 var(--join-highlight),
      0 0 0 0.5px var(--join-edge),
      0 1px 2px var(--shadow-drop);
  }
  .join:hover:not(:disabled) {
    background: var(--clay-hover);
    color: var(--clay-ink);
  }
  .join:disabled {
    opacity: 0.5;
    color: var(--clay-ink);
  }
</style>
