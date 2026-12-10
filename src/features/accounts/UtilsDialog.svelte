<script lang="ts">
  import { untrack } from "svelte";
  import { t, type Key } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Dialog from "../../lib/ui/Dialog.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import Prompt from "../../lib/ui/Prompt.svelte";
  import Tabs from "../../lib/ui/Tabs.svelte";
  import type { Account } from "./store.svelte";
  import { browserOpen } from "./store.svelte";
  import * as u from "./utils.svelte";
  import { errorText } from "../../lib/errors";

  let { open = $bindable(), account }: { open: boolean; account: Account | null } = $props();

  type Section = "password" | "email" | "privacy" | "pin" | "displayName" | "blocked" | "sessions" | "group";
  const SECTIONS: Section[] = ["password", "email", "privacy", "pin", "displayName", "blocked", "sessions", "group"];

  let section: Section = $state("password");
  let info: u.Overview | null = $state(null);
  let loading = $state(false);
  let busy = $state(false);
  /** Outcome line of the last action, per section. */
  let note: { section: Section; ok: boolean; text: string } | null = $state(null);
  let ask: { title: string; text: string; label: string; danger: boolean; run: () => Promise<string> } | null = $state(null);
  let askOpen = $state(false);

  // Fields. Password fields start empty every time and are never filled from stored values.
  let current = $state("");
  let next = $state("");
  let again = $state("");
  let emailPassword = $state("");
  let email = $state("");
  let privacy: u.JoinPrivacy = $state("Friends");
  let pinValue = $state("");
  let displayName = $state("");
  let blockUser = $state("");
  let list: u.NamedUser[] | null = $state(null);
  let group = $state("");

  const id = $derived(account?.userId ?? 0);
  const pinOk = $derived(/^\d{4}$/.test(pinValue));
  const gid = $derived(u.groupId(group));

  // Keyed on open + account id only: the list is replaced on every store change (new object, same account).
  $effect(() => {
    if (!open || !id) return;
    untrack(() => {
      current = next = again = emailPassword = email = pinValue = blockUser = group = "";
      displayName = account?.displayName ?? "";
      list = null;
      note = null;
      section = "password";
      load(id);
    });
  });

  async function load(accountId: number) {
    loading = true;
    info = null;
    try {
      info = await u.overview(accountId);
      if (info.privacy) privacy = info.privacy;
    } catch (e) {
      info = { email: null, pin: null, privacy: null, error: e as u.Overview["error"] };
    } finally {
      loading = false;
    }
  }

  /** Every change goes through a confirm step first. */
  function confirm(title: Key, text: Key, label: Key, run: () => Promise<string>, danger = false) {
    const name = account?.username ?? "";
    ask = { title: t(title, { name }), text: t(text, { name }), label: t(label), danger, run };
    askOpen = true;
  }

  async function perform(run: () => Promise<string>) {
    const at = section;
    busy = true;
    note = null;
    try {
      note = { section: at, ok: true, text: await run() };
    } catch (e) {
      note = { section: at, ok: false, text: errorText(e, "utils") };
    } finally {
      busy = false;
    }
  }

  const doPassword = () =>
    confirm("utils.password.confirm", "utils.password.confirmText", "utils.password.submit", async () => {
      const replaced = await u.changePassword(id, current, next);
      current = next = again = "";
      return t(replaced ? "utils.password.done" : "utils.password.doneRelogin");
    }, true);

  const doEmail = () =>
    confirm("utils.email.confirm", "utils.email.confirmText", "utils.email.submit", async () => {
      await u.changeEmail(id, emailPassword, email);
      emailPassword = "";
      return t("utils.email.done", { email });
    });

  const doPrivacy = () =>
    confirm("utils.privacy.confirm", "utils.privacy.confirmText", "utils.privacy.submit", async () => {
      await u.setPrivacy(id, privacy);
      return t("utils.privacy.done", { value: t(`utils.privacy.${privacy}`) });
    });

  const doPin = (action: u.PinAction) =>
    confirm(`utils.pin.${action}Confirm`, "utils.pin.confirmText", `utils.pin.${action}`, async () => {
      const st = await u.pin(id, action, pinValue);
      pinValue = "";
      if (info) info.pin = st;
      return t(`utils.pin.${action}Done`);
    });

  const doDisplayName = () =>
    confirm("utils.displayName.confirm", "utils.displayName.confirmText", "utils.displayName.submit", async () => {
      await u.setDisplayName(id, displayName);
      return t("utils.displayName.done", { value: displayName.trim() });
    });

  async function loadBlocked() {
    let namesError: unknown = null;
    await perform(async () => {
      const r = await u.blocked(id);
      list = r.users;
      namesError = r.namesError;
      return t("utils.blocked.count", { n: list.length });
    });
    // The list still shows (unnamed); the missing names are said, not hidden.
    if (namesError) note = { section: "blocked", ok: false, text: errorText(namesError, "utils") };
  }

  const doBlock = (user: string, on: boolean) =>
    confirm(on ? "utils.blocked.blockConfirm" : "utils.blocked.unblockConfirm", "utils.blocked.confirmText", on ? "utils.blocked.block" : "utils.blocked.unblock", async () => {
      await u.block(id, user, on);
      if (list && !on) list = list.filter((x) => String(x.id) !== user);
      blockUser = "";
      return t(on ? "utils.blocked.blocked" : "utils.blocked.unblocked", { user });
    });

  const doUnblockAll = () =>
    confirm("utils.blocked.allConfirm", "utils.blocked.allText", "utils.blocked.all", async () => {
      const r = await u.unblockAll(id);
      list = null;
      return t("utils.blocked.allDone", { n: r.unblocked, failed: r.failed.length });
    }, true);

  const doSignOut = () =>
    confirm("utils.sessions.confirm", "utils.sessions.confirmText", "utils.sessions.submit", async () => {
      const replaced = await u.signOut(id);
      return t(replaced ? "utils.sessions.done" : "utils.sessions.doneRelogin");
    }, true);

  const doGroup = () =>
    confirm("utils.group.confirm", "utils.group.confirmText", "utils.group.submit", async () => {
      const r = await u.joinGroup(id, gid ?? 0);
      return t(r === "joined" ? "utils.group.joined" : "utils.group.captcha");
    });

  const pinText = $derived.by(() => {
    const p = info?.pin;
    if (!p) return "—";
    if (!p.isEnabled) return t("utils.pin.off");
    return p.unlockedUntil && p.unlockedUntil > 0 ? t("utils.pin.unlocked", { n: Math.ceil(p.unlockedUntil / 60) }) : t("utils.pin.locked");
  });

  const submit = (fn: () => void) => (e: SubmitEvent) => {
    e.preventDefault();
    if (!busy) fn();
  };
</script>

<Dialog bind:open title={t("utils.title", { name: account?.username ?? "" })} width={640} top={80}>
  <div class="body">
    <nav aria-label={t("utils.sections")}>
      {#each SECTIONS as s (s)}
        <button type="button" class="nav" aria-current={section === s ? "page" : undefined} onclick={() => (section = s)}>{t(`utils.s.${s}`)}</button>
      {/each}
    </nav>

    <div class="pane">
      {#if loading}
        <p class="t3" role="status">{t("utils.loading")}</p>
      {:else if info?.error}
        <p class="err" role="alert">{errorText(info.error, "utils")}</p>
      {/if}

      {#if section === "password"}
        <form onsubmit={submit(doPassword)}>
          <p class="hint">{t("utils.password.hint")}</p>
          <label class="field-label" for="u-cur">{t("utils.password.current")}</label>
          <Input id="u-cur" type="password" bind:value={current} placeholder={account?.hasPassword ? t("utils.password.useSaved") : ""} />
          <label class="field-label" for="u-new">{t("utils.password.new")}</label>
          <Input id="u-new" type="password" bind:value={next} />
          <label class="field-label" for="u-again">{t("utils.password.again")}</label>
          <Input id="u-again" type="password" bind:value={again} aria-invalid={!!again && again !== next} />
          {#if again && again !== next}<p class="err">{t("utils.password.mismatch")}</p>{/if}
          <div class="acts"><Button type="submit" variant="primary" disabled={busy || !next || next !== again || (!current && !account?.hasPassword)}>{t("utils.password.submit")}</Button></div>
        </form>
      {:else if section === "email"}
        <form onsubmit={submit(doEmail)}>
          <p class="hint">
            {t("utils.email.current")}: <span class="priv">{info?.email?.emailAddress ?? "—"}</span>
            {#if info?.email}· {info.email.verified ? t("utils.email.verified") : t("utils.email.unverified")}{/if}
          </p>
          <label class="field-label" for="u-epw">{t("utils.password.current")}</label>
          <Input id="u-epw" type="password" bind:value={emailPassword} placeholder={account?.hasPassword ? t("utils.password.useSaved") : ""} />
          <label class="field-label" for="u-email">{t("utils.email.new")}</label>
          <Input id="u-email" type="email" bind:value={email} />
          <div class="acts"><Button type="submit" variant="primary" disabled={busy || !/^\S+@\S+\.\S+$/.test(email) || (!emailPassword && !account?.hasPassword)}>{t("utils.email.submit")}</Button></div>
        </form>
      {:else if section === "privacy"}
        <form onsubmit={submit(doPrivacy)}>
          <p class="hint">{t("utils.privacy.hint")}</p>
          <Tabs bind:value={privacy} label={t("utils.s.privacy")} items={u.PRIVACY.map((v) => ({ value: v, label: t(`utils.privacy.${v}`) }))} />
          <div class="acts"><Button type="submit" variant="primary" disabled={busy}>{t("utils.privacy.submit")}</Button></div>
        </form>
      {:else if section === "pin"}
        <form onsubmit={submit(() => doPin("unlock"))}>
          <p class="hint">{t("utils.pin.state")}: {pinText}</p>
          <label class="field-label" for="u-pin">{t("utils.pin.label")}</label>
          <Input id="u-pin" type="password" inputmode="numeric" maxlength={4} bind:value={pinValue} />
          <div class="acts">
            <Button type="button" disabled={busy || !pinOk} onclick={() => doPin("set")}>{t("utils.pin.set")}</Button>
            <Button type="button" disabled={busy || !pinOk} onclick={() => doPin("remove")}>{t("utils.pin.remove")}</Button>
            <Button type="button" disabled={busy} onclick={() => doPin("lock")}>{t("utils.pin.lock")}</Button>
            <Button type="submit" variant="primary" disabled={busy || !pinOk}>{t("utils.pin.unlock")}</Button>
          </div>
        </form>
      {:else if section === "displayName"}
        <form onsubmit={submit(doDisplayName)}>
          <p class="hint">{t("utils.displayName.hint")}</p>
          <label class="field-label" for="u-dn">{t("utils.displayName.label")}</label>
          <Input id="u-dn" bind:value={displayName} maxlength={20} />
          <div class="acts"><Button type="submit" variant="primary" disabled={busy || displayName.trim().length < 3}>{t("utils.displayName.submit")}</Button></div>
        </form>
      {:else if section === "blocked"}
        <form onsubmit={submit(() => doBlock(blockUser.trim(), true))}>
          <label class="field-label" for="u-block">{t("utils.blocked.user")}</label>
          <div class="line">
            <Input id="u-block" bind:value={blockUser} />
            <Button type="submit" variant="raised" disabled={busy || !blockUser.trim()}>{t("utils.blocked.block")}</Button>
          </div>
        </form>
        <div class="acts left">
          <Button disabled={busy} icon="refresh" onclick={loadBlocked}>{t("utils.blocked.load")}</Button>
          <Button variant="danger" disabled={busy} onclick={doUnblockAll}>{t("utils.blocked.all")}</Button>
          {#if busy}<Button onclick={() => u.cancelRun()}>{t("utils.stop")}</Button>{/if}
        </div>
        {#if list}
          <ul class="list" aria-label={t("utils.s.blocked")}>
            {#each list as b (b.id)}
              <li>
                <span class="priv">{b.name || "—"}</span><span class="t3 num">{b.id}</span>
                <Button size="sm" disabled={busy} onclick={() => doBlock(String(b.id), false)}>{t("utils.blocked.unblock")}</Button>
              </li>
            {:else}
              <li class="t3">{t("utils.blocked.none")}</li>
            {/each}
          </ul>
        {/if}
      {:else if section === "sessions"}
        <p class="hint">{t("utils.sessions.hint")}</p>
        <div class="acts left"><Button variant="danger" disabled={busy} onclick={doSignOut}>{t("utils.sessions.submit")}</Button></div>
      {:else if section === "group"}
        <form onsubmit={submit(doGroup)}>
          <p class="hint">{t("utils.group.hint")}</p>
          <label class="field-label" for="u-group">{t("utils.group.label")}</label>
          <Input id="u-group" bind:value={group} placeholder="https://www.roblox.com/communities/…" />
          <div class="acts">
            <Button type="button" disabled={!account} onclick={() => account && browserOpen(account.userId)}>{t("utils.group.browser")}</Button>
            <Button type="submit" variant="primary" disabled={busy || gid == null}>{t("utils.group.submit")}</Button>
          </div>
        </form>
      {/if}

      {#if busy}<p class="t3" role="status">{t("utils.working")}</p>{/if}
      {#if note && note.section === section}<p class={note.ok ? "ok" : "err"} role={note.ok ? "status" : "alert"}>{note.text}</p>{/if}
    </div>
  </div>
  <div class="acts"><Button onclick={() => (open = false)}>{t("utils.close")}</Button></div>
</Dialog>

{#if ask}
  <Prompt bind:open={askOpen} title={ask.title} text={ask.text} confirmLabel={ask.label} danger={ask.danger} onconfirm={() => ask && perform(ask.run)} />
{/if}

<style>
  .body {
    display: grid;
    grid-template-columns: 150px minmax(0, 1fr);
    gap: 18px;
    min-height: 320px;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .nav {
    height: 28px;
    padding: 0 10px;
    border-radius: var(--r-item);
    text-align: left;
    color: var(--t2);
    transition: background-color var(--t-out) var(--eoq);
  }
  .nav:hover {
    background: var(--o-4);
    color: var(--t1);
    transition-duration: 0s;
  }
  .nav[aria-current="page"] {
    background: var(--band);
    color: var(--t1);
    box-shadow: var(--ring);
  }
  .pane,
  form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .hint {
    color: var(--t2);
  }
  .acts.left {
    justify-content: flex-start;
  }
  .line {
    display: flex;
    gap: 6px;
  }
  .line > :global(:first-child) {
    flex: 1;
  }
  .list {
    list-style: none;
    padding: 0;
    max-height: 180px;
    overflow: auto;
    border-top: 1px solid var(--line-row);
  }
  .list li {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 32px;
    border-bottom: 1px solid var(--line-row);
  }
  .list li > :global(:last-child) {
    margin-left: auto;
  }
</style>
