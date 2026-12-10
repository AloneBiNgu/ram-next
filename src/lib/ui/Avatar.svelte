<script lang="ts" module>
  /** Two-letter initials: first letter + trailing digit, else next capital, else second letter. */
  export function initials(name: string): string {
    const second = name.match(/\d$/)?.[0] ?? name.slice(1).match(/[A-Z]/)?.[0] ?? name[1] ?? "";
    return (name[0] + second).toUpperCase();
  }
</script>

<script lang="ts">
  let { name, color, size = "md" }: { name: string; color: string; size?: "xs" | "sm" | "md" | "lg" } = $props();
</script>

<span class="av priv {size}" style:background={color} aria-hidden="true">{initials(name)}</span>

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
