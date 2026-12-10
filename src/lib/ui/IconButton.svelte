<script lang="ts">
  import type { HTMLButtonAttributes } from "svelte/elements";
  import Icon, { type IconName } from "./Icon.svelte";

  type Props = HTMLButtonAttributes & { icon: IconName; label: string; size?: number };
  let { icon, label, size = 14, class: cls = "", ...rest }: Props = $props();
</script>

<button class="ib {cls}" aria-label={label} title={label} {...rest}><Icon name={icon} {size} /></button>

<style>
  .ib {
    display: inline-grid;
    place-items: center;
    width: var(--h-control);
    height: var(--h-control);
    border-radius: 999px;
    color: var(--t2);
    transition:
      background-color var(--t-out) var(--eoq),
      color var(--t-out) var(--eoq);
  }
  .ib:hover {
    background: var(--o-5);
    color: var(--t1);
    transition-duration: 0s;
  }
</style>
