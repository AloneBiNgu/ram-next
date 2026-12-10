<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Icon from "../../lib/ui/Icon.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import { unlock, type AppError } from "./store.svelte";

  let password = $state("");
  let busy = $state(false);
  let error: string | null = $state(null);
  let ref: HTMLInputElement | null = $state(null);

  $effect(() => ref?.focus());

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!password || busy) return;
    busy = true;
    error = null;
    try {
      await unlock(password);
    } catch (err) {
      const { code, message } = err as AppError;
      error = code === "store_wrong_password" ? t("unlock.wrong") : t("unlock.failed", { msg: message ?? String(err) });
      password = "";
      ref?.focus();
    } finally {
      busy = false;
    }
  }
</script>

<main class="lock">
  <form onsubmit={submit}>
    <span class="mark"><Icon name="shield" size={18} /></span>
    <h1>{t("unlock.title")}</h1>
    <p>{t("unlock.text")}</p>
    <Input type="password" bind:value={password} bind:ref aria-label={t("unlock.password")} placeholder={t("unlock.password")} aria-invalid={!!error} />
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    <Button type="submit" variant="primary" disabled={!password || busy}>{busy ? t("unlock.working") : t("unlock.submit")}</Button>
  </form>
</main>

<style>
  .lock {
    display: grid;
    place-items: center;
    min-height: 0;
    padding-bottom: 64px;
  }
  form {
    width: 320px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .mark {
    width: 36px;
    height: 36px;
    border-radius: var(--r-item);
    display: grid;
    place-items: center;
    background: var(--o-5);
    color: var(--t2);
    margin-bottom: 6px;
  }
  h1 {
    font: 590 20px/28px var(--disp);
    letter-spacing: -0.015em;
  }
  p {
    color: var(--t2);
    margin-bottom: 6px;
  }
  .err {
    color: var(--crit);
    margin: 0;
  }
  form :global(.btn) {
    justify-content: center;
    margin-top: 4px;
  }
</style>
