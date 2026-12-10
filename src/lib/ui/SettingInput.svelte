<script lang="ts">
  import type { HTMLInputAttributes } from "svelte/elements";
  import Input from "./Input.svelte";
  import SettingRow from "./SettingRow.svelte";

  /**
   * A settings row with a text or number field. `size` "num" is a short field, "txt" a wide one.
   * `onchange` gets the raw text when the field is committed (blur / Enter); clamp numbers with `clampInt`.
   */
  type Props = Omit<HTMLInputAttributes, "value" | "size" | "onchange"> & {
    label: string;
    hint?: string;
    id: string;
    value: string | number;
    size?: "num" | "txt";
    onchange: (raw: string) => void;
  };
  let { label, hint, id, value, size = "txt", onchange, ...rest }: Props = $props();
</script>

<SettingRow {label} {hint} for={id}>
  <div class={size}>
    <Input {id} value={String(value)} onchange={(e) => onchange(e.currentTarget.value)} {...rest} />
  </div>
</SettingRow>

<style>
  .num {
    flex: 0 0 96px;
  }
  .txt {
    flex: 0 1 260px;
    min-width: 160px;
  }
</style>
