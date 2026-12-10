<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import StateGlyph from "../../lib/ui/StateGlyph.svelte";
  import Avatar from "../../lib/ui/Avatar.svelte";
  import type { Account } from "./store.svelte";
  import { minutesAgo, minutesSince, swatch } from "./format";

  type Props = { account: Account | null; position: number; total: number; oncopycookie: () => void; onnote: () => void };
  let { account, position, total, oncopycookie, onnote }: Props = $props();
  const groupDigits = (n: number) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, " ");
</script>

<section class="sec det">
  <h2>{t("detail.title")}{#if position > 0}<span class="meta">{t("detail.position", { i: position, n: total })}</span>{/if}</h2>
  {#if account}
    {@const a = account}
    {@const last = minutesSince(a.lastUse)}
    <div class="dhead">
      <Avatar name={a.username} color={swatch(a.userId)} size="lg" />
      <div>
        <div class="nm priv">{a.username}</div>
        <div class="al">{#if a.alias}“{a.alias}” · {/if}<span class="priv">UserId {groupDigits(a.userId)}</span></div>
      </div>
    </div>
    <dl>
      <dt>{t("detail.state")}</dt>
      <dd><span class="st"><StateGlyph state="idle" />{t("state.idle")}</span></dd>
      <dt>{t("detail.lastUsed")}</dt>
      <dd>{last == null ? t("time.never") : minutesAgo(last)}</dd>
      <dt>{t("detail.cookie")}</dt>
      <dd>{#if a.valid}<span class="ok">{t("detail.cookieOk")}</span>{:else}<span class="bad">{t("detail.cookieBad")}</span>{/if}</dd>
      <dt>{t("detail.group")}</dt>
      <dd>{a.groupTitle}</dd>
      <dt>{t("detail.description")}</dt>
      <dd class:t3={!a.description} title={a.description || undefined}>{a.description || "—"}</dd>
    </dl>
    <div class="acts">
      <Button variant="raised" icon="globe">{t("detail.openBrowser")}</Button>
      <Button variant="raised" icon="copy" onclick={oncopycookie}>{t("detail.copyCookie")}</Button>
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
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 12px;
  }
</style>
