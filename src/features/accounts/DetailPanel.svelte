<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Kbd from "../../lib/ui/Kbd.svelte";
  import StateGlyph from "../../lib/ui/StateGlyph.svelte";
  import Avatar from "../../lib/ui/Avatar.svelte";
  import type { Account } from "./store.svelte";
  import { minutesAgo, minutesSince, swatch } from "./format";

  type Props = {
    account: Account | null;
    position: number;
    total: number;
    avatar: string;
    refreshing: boolean;
    oncopycookie: () => void;
    onnote: () => void;
    onbrowser: () => void;
    onquick: () => void;
    onrefresh: () => void;
    onrelogin: () => void;
    onskip: () => void;
  };
  let { account, position, total, avatar, refreshing, oncopycookie, onnote, onbrowser, onquick, onrefresh, onrelogin, onskip }: Props = $props();
  const groupDigits = (n: number) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, " ");
</script>

<section class="sec det">
  <h2>{t("detail.title")}{#if position > 0}<span class="meta">{t("detail.position", { i: position, n: total })}</span>{/if}</h2>
  {#if account}
    {@const a = account}
    {@const last = minutesSince(a.lastUse)}
    {#if !a.valid}
      <div class="triage" role="group" aria-label={t("detail.attention")}>
        <StateGlyph state="expired" /><span class="tt">{t("detail.attention")}</span>
        <Button size="sm" variant="raised" onclick={onrelogin}>{t("detail.relogin")}<Kbd size="sm" keys={["1"]} /></Button>
        <Button size="sm" onclick={onskip}>{t("detail.skip")}<Kbd size="sm" keys={["2"]} /></Button>
      </div>
    {/if}
    <div class="dhead">
      <Avatar name={a.username} color={swatch(a.userId)} src={avatar} size="lg" />
      <div>
        <div class="nm priv">{a.username}</div>
        {#if a.displayName && a.displayName !== a.username}<div class="al priv">{a.displayName}</div>{/if}
        <div class="al">{#if a.alias}“{a.alias}” · {/if}<span class="priv">UserId {groupDigits(a.userId)}</span></div>
      </div>
    </div>
    <dl>
      <dt>{t("detail.state")}</dt>
      <dd>
        <span class="st">
          {#if a.valid}<StateGlyph state="idle" />{t("state.idle")}{:else}<StateGlyph state="expired" />{t("state.expired")}{/if}
        </span>
      </dd>
      <dt>{t("detail.lastUsed")}</dt>
      <dd>{last == null ? t("time.never") : minutesAgo(last)}</dd>
      <dt>{t("detail.cookie")}</dt>
      <dd>{#if a.valid}<span class="ok">{t("detail.cookieOk")}</span>{:else}<span class="bad">{t("detail.cookieBad")}</span>{/if}</dd>
      <dt>{t("detail.robux")}</dt>
      <dd>{a.robux == null ? "—" : groupDigits(a.robux)}</dd>
      <dt>{t("detail.group")}</dt>
      <dd>{a.groupTitle}</dd>
      <dt>{t("detail.description")}</dt>
      <dd class:t3={!a.description} title={a.description || undefined}>{a.description || "—"}</dd>
    </dl>
    <div class="acts">
      <Button variant="raised" icon="globe" onclick={onbrowser}>{t("detail.openBrowser")}</Button>
      <Button variant="raised" icon="shield" onclick={onquick}>{t("detail.quickLogin")}</Button>
      <Button variant="raised" icon="refresh" disabled={refreshing} onclick={onrefresh}>{refreshing ? t("detail.refreshing") : t("detail.refresh")}</Button>
      <Button icon="copy" onclick={oncopycookie}>{t("detail.copyCookie")}</Button>
      <Button icon="note" onclick={onnote}>{t("detail.note")}</Button>
    </div>
  {:else}
    <p class="t3">{t("detail.none")}</p>
  {/if}
</section>

<style>
  .sec {
    padding: 16px;
    border-top: 1px solid var(--line);
  }
  .det {
    flex: 1;
    overflow: hidden;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 8px;
    font: 590 13px/20px var(--disp);
    color: var(--t1);
    margin-bottom: 12px;
  }
  .meta {
    margin-left: auto;
    font: 400 12px var(--ui);
    color: var(--t3);
  }
  .dhead {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 10px;
  }
  .nm {
    font: 590 14px/1.2 var(--disp);
  }
  .al {
    color: var(--t3);
    font-size: 12px;
    margin-top: 2px;
  }
  dl {
    display: grid;
    grid-template-columns: 92px minmax(0, 1fr);
    grid-auto-rows: 28px;
    align-items: center;
    font-size: 12.5px;
  }
  dt {
    color: var(--t3);
  }
  dd {
    color: var(--t2);
    font-variant-numeric: tabular-nums;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .st {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .ok {
    color: var(--ok);
  }
  .bad {
    color: var(--crit);
  }
  .triage {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin: -2px 0 12px;
    padding: 6px 6px 6px 8px;
    border-radius: var(--r-item);
    background: var(--crit-tint);
  }
  /* Glyph + label take the first line; the 1/2 decisions sit on the second. */
  .tt {
    flex: 1 0 calc(100% - 20px);
    color: var(--t1);
    font-size: 12.5px;
  }
  .triage :global(kbd) {
    margin-left: 2px;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 12px;
  }
</style>
