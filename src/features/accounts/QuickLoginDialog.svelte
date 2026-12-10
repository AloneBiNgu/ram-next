<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import { showInfo } from "../../lib/toast.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Dialog from "../../lib/ui/Dialog.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import { quickLogin, type Account, type AppError, type QuickLoginInfo } from "./store.svelte";

  let { open = $bindable(), account }: { open: boolean; account: Account | null } = $props();

  let code = $state("");
  let busy = $state(false);
  let error: string | null = $state(null);
  /** Set after step 1: the device asking to log in, shown before the user approves. */
  let info: QuickLoginInfo | null = $state(null);
  const valid = $derived(/^[A-Za-z0-9]{6}$/.test(code.trim()));

  $effect(() => {
    if (open) {
      code = "";
      info = null;
      error = null;
    }
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!account || busy || !valid) return;
    busy = true;
    error = null;
    try {
      if (!info) {
        info = (await quickLogin(account.userId, code, false)) ?? { deviceInfo: null, location: null };
      } else {
        await quickLogin(account.userId, code, true);
        open = false;
        showInfo("quick.done", { name: account.username });
      }
    } catch (err) {
      const { code: c, message } = err as AppError;
      error = c === "cookie_invalid" ? t("quick.cookieInvalid") : c === "roblox_error" ? t("quick.rejected") : t("add.failed", { msg: message ?? String(err) });
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:open title={t("quick.title", { name: account?.username ?? "" })} text={info ? t("quick.confirmText") : t("quick.text")}>
  <form onsubmit={submit}>
    {#if info}
      <dl>
        <dt>{t("quick.device")}</dt>
        <dd>{info.deviceInfo ?? t("quick.unknown")}</dd>
        <dt>{t("quick.location")}</dt>
        <dd>{info.location ?? t("quick.unknown")}</dd>
      </dl>
    {:else}
      <Input bind:value={code} maxlength={6} aria-label={t("quick.code")} placeholder={t("quick.code")} />
    {/if}
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    <div class="acts">
      <Button type="button" onclick={() => (open = false)}>{t("dialog.cancel")}</Button>
      <Button type="submit" variant="primary" disabled={!valid || busy}>{info ? t("quick.approve") : t("quick.next")}</Button>
    </div>
  </form>
</Dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  dl {
    display: grid;
    grid-template-columns: 92px minmax(0, 1fr);
    grid-auto-rows: 28px;
    align-items: center;
  }
  dt {
    color: var(--t3);
  }
  dd {
    color: var(--t1);
  }
</style>
