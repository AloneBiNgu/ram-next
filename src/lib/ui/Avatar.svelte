<script lang="ts" module>
  /** Two-letter initials: first letter + trailing digit, else next capital, else second letter. */
  export function initials(name: string): string {
    const second = name.match(/\d$/)?.[0] ?? name.slice(1).match(/[A-Z]/)?.[0] ?? name[1] ?? "";
    return (name[0] + second).toUpperCase();
  }
</script>

<script lang="ts">
  type Props = { name: string; color: string; size?: "xs" | "sm" | "md" | "lg"; src?: string };
  let { name, color, size = "md", src = "" }: Props = $props();
</script>

<!-- `src` = Roblox headshot; initials on the swatch until it loads or when there is none. -->
{#if src}
  <img class="av priv {size}" {src} alt="" />
{:else}
  <span class="av priv {size}" style:background={color} aria-hidden="true">{initials(name)}</span>
{/if}

<style>
  .av {
    width: 20px;
    height: 20px;
    border-radius: var(--r-item);
    display: grid;
    place-items: center;
    font: 590 9.5px/1 var(--ui);
    color: var(--avatar-ink);
    flex: none;
    letter-spacing: 0;
  }
  img.av {
    object-fit: cover;
    background: var(--o-5);
  }
  .sm {
    width: 18px;
    height: 18px;
    border-radius: 5px;
    font-size: 8.5px;
  }
  .xs {
    width: 16px;
    height: 16px;
    border-radius: 5px;
    font-size: 7.5px;
  }
  .lg {
    width: 32px;
    height: 32px;
    border-radius: 8px;
    font-size: 12px;
  }
</style>
