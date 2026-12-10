<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Dialog from "../../lib/ui/Dialog.svelte";
  import Textarea from "../../lib/ui/Textarea.svelte";
  import { parseUserPass, startBulk } from "./add.svelte";

  let { open = $bindable() }: { open: boolean } = $props();

  let text = $state("");
  const list = $derived(parseUserPass(text));

  $effect(() => {
    if (open) text = "";
  });

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!list.length) return;
    startBulk(list);
    text = "";
    open = false;
  }
</script>

<Dialog bind:open title={t("add.userPassTitle")} text={t("add.userPassText")} width={480}>
  <form onsubmit={submit}>
    <Textarea
      bind:value={text}
      rows={7}
      aria-label={t("add.userPassTitle")}
      placeholder={t("add.userPassPlaceholder")}
      count={t("add.userPassCount", { n: list.length })}
    />
    <div class="acts">
      <Button type="button" onclick={() => (open = false)}>{t("dialog.cancel")}</Button>
      <Button type="submit" variant="primary" disabled={!list.length}>{t("add.userPassRun", { n: list.length })}</Button>
    </div>
  </form>
</Dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
</style>
