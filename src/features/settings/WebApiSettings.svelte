<script lang="ts">
  import { t, type Key } from "../../lib/i18n/index.svelte";
  import { errorText } from "../../lib/errors";
  import { settings, saveSettings, clampInt, type WebServerSettings } from "../../lib/settings.svelte";
  import { showError } from "../../lib/toast.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import SettingInput from "../../lib/ui/SettingInput.svelte";
  import SettingRow from "../../lib/ui/SettingRow.svelte";
  import SettingsHeading from "../../lib/ui/SettingsHeading.svelte";
  import Switch from "../../lib/ui/Switch.svelte";
  import { accounts, type AppError } from "../accounts/store.svelte";
  import { setPassword, webapi } from "./webapi.svelte";

  type Flag = "every_request_requires_password" | "allow_get_cookie" | "allow_get_accounts" | "allow_launch_account" | "allow_account_editing";

  const ws = $derived(settings.webserver);
  const set = (patch: Partial<WebServerSettings>) => saveSettings({ webserver: { ...settings.webserver, ...patch } });

  // Each allow flag with its one-line risk; every one of them also needs the password.
  const FLAGS: [Flag, Key, Key][] = [
    ["every_request_requires_password", "webapi.everyRequest", "webapi.everyRequestHint"],
    ["allow_get_accounts", "webapi.allowGetAccounts", "webapi.allowGetAccountsHint"],
    ["allow_launch_account", "webapi.allowLaunch", "webapi.allowLaunchHint"],
    ["allow_account_editing", "webapi.allowEditing", "webapi.allowEditingHint"],
    ["allow_get_cookie", "webapi.allowGetCookie", "webapi.allowGetCookieHint"],
  ];

  const statusText = $derived.by(() => {
    const s = webapi.status;
    if (s.listening) return t("webapi.listening", { addr: s.listening });
    if (s.error) return errorText(s.error, "webapi");
    return t("webapi.off");
  });

  // No password in the example: the user adds their own.
  const example = $derived(`http://localhost:${ws.port}/v2/GetAccounts?Password=`);
  let copied = $state(false);
  async function copy() {
    try {
      await navigator.clipboard.writeText(example);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch (e) {
      showError("webapi.copyFailed", e);
    }
  }

  let editing = $state(false);
  let next = $state("");
  let confirm = $state("");
  let busy = $state(false);
  let error: string | null = $state(null);
  let done: Key | null = $state(null);
  // Same rule as ram_core::webapi::PASSWORD_MIN, counted in characters like the backend.
  const min = $derived(webapi.status.passwordMin);
  const invalid = $derived([...next].length < min || next !== confirm);

  function start() {
    editing = true;
    next = confirm = "";
    error = done = null;
  }

  async function save(password: string | null) {
    busy = true;
    error = null;
    try {
      await setPassword(password);
      done = password === null ? "webapi.passwordRemoved" : "webapi.passwordSaved";
      editing = false;
      next = confirm = "";
    } catch (e) {
      // The length rule comes with the status (`passwordMin`), so the message shows it.
      error = (e as AppError).code === "password_too_short" ? t("webapi.password.err.password_too_short", { n: min }) : errorText(e, "webapi.password");
    } finally {
      busy = false;
    }
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!invalid && !busy) save(next);
  }

  const who = (id: number | null) => (id === null ? "–" : (accounts.list.find((a) => a.userId === id)?.username ?? String(id)));
  const time = (at: number) => new Date(at * 1000).toLocaleTimeString();
</script>

<SettingsHeading>{t("webapi.title")}</SettingsHeading>
<SettingRow label={t("webapi.enabled")} hint={t("webapi.enabledHint")}>
  <Switch checked={ws.enabled} onCheckedChange={(v) => set({ enabled: v })} label={t("webapi.enabled")} />
</SettingRow>
<p class="status" class:err={!webapi.status.listening && !!webapi.status.error} class:ok={!!webapi.status.listening} role="status">{statusText}</p>
<SettingInput
  id="set-webapi-port"
  size="num"
  type="number"
  inputmode="numeric"
  min="1024"
  max="65535"
  label={t("webapi.port")}
  hint={t("webapi.portHint")}
  value={ws.port}
  onchange={(v) => set({ port: clampInt(v, 1024, 65535, ws.port) })}
/>
<SettingRow label={t("webapi.password")} hint={t(webapi.status.hasPassword ? "webapi.passwordSet" : "webapi.passwordNone", { n: min })}>
  <div class="btns">
    <Button variant="raised" onclick={start}>{t(webapi.status.hasPassword ? "webapi.changePassword" : "webapi.setPassword")}</Button>
    {#if webapi.status.hasPassword}<Button onclick={() => save(null)} disabled={busy}>{t("webapi.removePassword")}</Button>{/if}
  </div>
</SettingRow>
{#if done}<p class="ok done" role="status">{t(done)}</p>{/if}
{#if error && !editing}<p class="err" role="alert">{error}</p>{/if}
{#if editing}
  <form onsubmit={submit}>
    <label for="webapi-new">{t("webapi.newPassword", { n: min })}</label>
    <Input id="webapi-new" type="password" autocomplete="new-password" bind:value={next} />
    <label for="webapi-confirm">{t("webapi.confirm")}</label>
    <Input id="webapi-confirm" type="password" autocomplete="new-password" bind:value={confirm} aria-invalid={!!confirm && confirm !== next} />
    {#if next && [...next].length < min}<p class="t3">{t("webapi.tooShort", { n: min })}</p>{/if}
    {#if confirm && confirm !== next}<p class="err">{t("webapi.mismatch")}</p>{/if}
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    <div class="acts">
      <Button type="button" onclick={() => (editing = false)}>{t("dialog.cancel")}</Button>
      <Button type="submit" variant="primary" disabled={invalid || busy}>{t("webapi.save")}</Button>
    </div>
  </form>
{/if}
{#each FLAGS as [key, label, hint] (key)}
  <SettingRow label={t(label)} hint={t(hint)}>
    <Switch checked={ws[key]} onCheckedChange={(v) => set({ [key]: v })} label={t(label)} />
  </SettingRow>
{/each}
<SettingRow label={t("webapi.external")} hint={t("webapi.externalHint")}>
  <Switch checked={ws.allow_external_connections} onCheckedChange={(v) => set({ allow_external_connections: v })} label={t("webapi.external")} />
</SettingRow>
<SettingRow label={t("webapi.example")} hint={t("webapi.exampleHint")}>
  <div class="example">
    <code>{example}</code>
    <Button size="sm" icon="copy" onclick={copy}>{copied ? t("webapi.copied") : t("webapi.copy")}</Button>
  </div>
</SettingRow>
<section class="log" aria-label={t("webapi.log")}>
  <h3>{t("webapi.log")}</h3>
  <p class="t3 hint">{t("webapi.logHint")}</p>
  {#if webapi.log.length}
    <ul>
      {#each webapi.log as r (r.id)}
        <li>
          <span class="when num">{time(r.at)}</span>
          <span class="method">{r.method ?? t("webapi.otherPath")}</span>
          <span class="priv who">{who(r.accountId)}</span>
          <span class="code num" class:bad={r.status >= 400}>{r.status}</span>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="t3">{t("webapi.logNone")}</p>
  {/if}
</section>

<style>
  .status {
    padding: 8px 0;
    font-size: 12.5px;
    color: var(--t3);
    border-bottom: 1px solid var(--line-row);
  }
  .status.ok {
    color: var(--ok);
  }
  .err {
    color: var(--crit);
  }
  .done {
    padding-top: 10px;
  }
  .btns,
  .acts,
  .example {
    display: flex;
    align-items: center;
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
  .acts {
    margin-top: 6px;
  }
  code {
    font: 12px/1.4 var(--mono);
    color: var(--t2);
    user-select: all;
  }
  .log {
    padding: 16px 0;
  }
  h3 {
    font: 590 13px/20px var(--disp);
    color: var(--t1);
  }
  .hint {
    font-size: 12px;
    margin-bottom: 8px;
  }
  ul {
    list-style: none;
    padding: 0;
    margin: 0;
    max-height: 240px;
    overflow-y: auto;
    font-size: 12.5px;
  }
  li {
    display: grid;
    grid-template-columns: 72px minmax(0, 1fr) minmax(0, 1fr) 40px;
    gap: 8px;
    padding: 4px 0;
    border-bottom: 1px solid var(--line-row);
  }
  .when {
    color: var(--t3);
  }
  .method {
    color: var(--t1);
    font-family: var(--mono);
    font-size: 12px;
  }
  .who {
    color: var(--t2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .code {
    text-align: right;
    color: var(--ok);
  }
  .code.bad {
    color: var(--crit);
  }
</style>
