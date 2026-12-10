<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import { accounts, setMode, type AppError } from "./store.svelte";

  type Action = "set" | "change" | "remove";

  let action: Action | null = $state(null);
  let current = $state("");
  let next = $state("");
  let confirm = $state("");
  let busy = $state(false);
  let error: string | null = $state(null);
  let done: string | null = $state(null);

  const mode = $derived(accounts.status.mode);
  // Same rule as ram_core::store::MASTER_PASSWORD_MIN (counted in characters, like the backend).
  const min = $derived(accounts.status.passwordMin);
  const needsNew = $derived(action === "set" || action === "change");
  const invalid = $derived(
    (action !== "set" && !current) || (needsNew && ([...next].length < min || next !== confirm)),
  );

  function start(a: Action) {
    action = a;
    current = next = confirm = "";
    error = done = null;
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!action || invalid || busy) return;
    busy = true;
    error = null;
    try {
      await setMode(action === "remove" ? "dpapi" : "password", needsNew ? next : null, action === "set" ? null : current);
      done = t(`security.done.${action}`);
      action = null;
    } catch (err) {
      const { code, message } = err as AppError;
      if (code === "store_wrong_password") error = t("security.wrongCurrent");
      else if (code === "password_too_short") error = t("security.tooShort", { n: min });
      else error = t("security.failed", { msg: message ?? String(err) });
    } finally {
      busy = false;
    }
  }
</script>

<h2>{t("security.title")}</h2>
<div class="setrow">
  <div class="lbl">
    <span>{t("security.protection")}</span>
    <small>{mode === "password" ? t("security.modePassword") : t("security.modeDpapi")}</small>
  </div>
  <div class="btns">
    {#if mode === "password"}
      <Button variant="raised" onclick={() => start("change")}>{t("security.change")}</Button>
      <Button onclick={() => start("remove")}>{t("security.remove")}</Button>
    {:else}
      <Button variant="raised" onclick={() => start("set")}>{t("security.set")}</Button>
    {/if}
  </div>
</div>
{#if done}<p class="ok" role="status">{done}</p>{/if}
{#if action}
  <form onsubmit={submit}>
    <p class="hint">{t(`security.hint.${action}`)}</p>
    {#if action !== "set"}
      <label for="sec-current">{t("security.current")}</label>
      <Input id="sec-current" type="password" bind:value={current} />
    {/if}
    {#if needsNew}
      <label for="sec-new">{t("security.new", { n: min })}</label>
      <Input id="sec-new" type="password" bind:value={next} />
      <label for="sec-confirm">{t("security.confirm")}</label>
      <Input id="sec-confirm" type="password" bind:value={confirm} aria-invalid={!!confirm && confirm !== next} />
      {#if confirm && confirm !== next}<p class="err">{t("security.mismatch")}</p>{/if}
    {/if}
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    <div class="acts">
      <Button type="button" onclick={() => (action = null)}>{t("dialog.cancel")}</Button>
      <Button type="submit" variant="primary" disabled={invalid || busy}>{t(`security.submit.${action}`)}</Button>
    </div>
  </form>
{/if}

<style>
  h2 {
    font: 590 13px/20px var(--disp);
    color: var(--t1);
    margin: 28px 0 4px;
  }
  .setrow {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 24px;
    min-height: 56px;
    border-bottom: 1px solid var(--line-row);
  }
  .lbl {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  small {
    color: var(--t3);
    font-size: 12px;
  }
  .btns {
    display: flex;
    gap: 6px;
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-width: 360px;
    padding: 14px 0;
  }
  label {
    font-size: 12px;
    color: var(--t3);
    margin-top: 4px;
  }
  .hint {
    color: var(--t2);
  }
  .err {
    color: var(--crit);
  }
  .ok {
    color: var(--ok);
    padding-top: 10px;
  }
  .acts {
    display: flex;
    gap: 6px;
    margin-top: 6px;
  }
</style>
