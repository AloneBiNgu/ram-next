<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import StateGlyph from "../../lib/ui/StateGlyph.svelte";
  import Avatar from "../../lib/ui/Avatar.svelte";
  import type { Account } from "./fixture";
  import { duration, midTrim, minutesAgo } from "./format";

  let { account, position, total }: { account: Account | null; position: number; total: number } = $props();
  const groupDigits = (n: number) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, " ");
</script>

<section class="sec det">
  <h2>{t("detail.title")}{#if position > 0}<span class="meta">{t("detail.position", { i: position, n: total })}</span>{/if}</h2>
  {#if account}
    {@const a = account}
    <div class="dhead">
      <Avatar name={a.name} color={a.color} size="lg" />
      <div>
        <div class="nm priv">{a.name}</div>
        <div class="al">“{a.alias}” · <span class="priv">UserId {groupDigits(a.userId)}</span></div>
      </div>
    </div>
    <dl>
      <dt>{t("detail.state")}</dt>
      <dd><span class="st"><StateGlyph state={a.state} />{t(`state.${a.state}`)}{#if a.sessionMin != null} · {duration(a.sessionMin)}{/if}</span></dd>
      <dt>{t("detail.game")}</dt>
      <dd>{a.game ?? "—"}{#if a.placeId}<span class="t3"> · {a.placeId}</span>{/if}</dd>
      <dt>{t("detail.jobId")}</dt>
      <dd><span class="mono" title={a.jobId ?? undefined}>{a.jobId ? midTrim(a.jobId) : "—"}</span></dd>
      <dt>{t("detail.resources")}</dt>
      <dd>{a.cpu != null && a.ramMb != null ? t("detail.resourcesValue", { cpu: a.cpu.toFixed(1), ram: a.ramMb }) : "—"}</dd>
      <dt>{t("detail.limits")}</dt>
      <dd>{t("detail.limitsValue", { ram: a.ramLimitMb, fps: a.fpsCap })}</dd>
      <dt>{t("detail.cookie")}</dt>
      <dd>
        {#if a.state === "expired"}<span class="bad">{t("detail.cookieBad")}</span>{:else}<span class="ok">{t("detail.cookieOk")}</span>{/if}
        <span class="t3"> · {t("detail.checked", { when: minutesAgo(a.cookieCheckedMin) })}</span>
      </dd>
      <dt>{t("detail.group")}</dt>
      <dd>{a.group}</dd>
    </dl>
    <div class="acts">
      <Button variant="raised" icon="globe">{t("detail.openBrowser")}</Button>
      <Button variant="raised" icon="copy">{t("detail.copyCookie")}</Button>
      <Button icon="note">{t("detail.note")}</Button>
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
  .mono {
    font: 12px var(--mono);
    color: var(--t2);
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
