<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import { errorText } from "../../lib/errors";
  import { showError, showInfo } from "../../lib/toast.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import { automation, clearElements, click, setText, type Element } from "./automation.svelte";

  // Upstream's WinForms sizes and margins, in px: one flow panel, a NewLine ends the row.
  const box = (e: Element) => `width:${e.size[0]}px;height:${e.size[1]}px;margin:${e.margin[1]}px ${e.margin[2]}px ${e.margin[3]}px ${e.margin[0]}px`;
  const fail = (e: unknown) => showError("nexus.failed", { message: errorText(e, "nexus") });

  async function press(name: string) {
    try {
      const n = await click(name);
      if (!n) showInfo("nexus.noTicked");
    } catch (e) {
      fail(e);
    }
  }

  function numeric(e: Element, raw: string) {
    const v = Number(raw);
    if (Number.isFinite(v)) setText(e.name, v.toFixed(e.decimals)).catch(fail);
  }
</script>

<section class="els" aria-label={t("nexus.elements")}>
  <div class="h">
    <h3>{t("nexus.elements")}</h3>
    <span class="t3 hint">{t("nexus.elementsHint")}</span>
    {#if automation.elements.length}<Button size="sm" icon="x" onclick={() => clearElements().catch(fail)}>{t("nexus.clearElements")}</Button>{/if}
  </div>
  {#if automation.elements.length}
    <div class="flow">
      {#each automation.elements as e, i (i)}
        {#if e.kind === "newLine"}
          <span class="br"></span>
        {:else if e.kind === "button"}
          <button class="el btn" style={box(e)} title={e.name} onclick={() => press(e.name)}>{e.content}</button>
        {:else if e.kind === "textBox"}
          <input class="el fld" style={box(e)} aria-label={e.name} value={e.content} spellcheck="false" oninput={(ev) => setText(e.name, ev.currentTarget.value).catch(fail)} />
        {:else if e.kind === "numeric"}
          <input
            class="el fld num"
            style={box(e)}
            type="number"
            aria-label={e.name}
            step={e.increment}
            value={e.content}
            onchange={(ev) => numeric(e, ev.currentTarget.value)}
          />
        {:else}
          <span class="el script-label" style="margin:{e.margin[1]}px {e.margin[2]}px {e.margin[3]}px {e.margin[0]}px">{e.content}</span>
        {/if}
      {/each}
    </div>
  {:else}
    <p class="t3 none">{t("nexus.elementsNone")}</p>
  {/if}
</section>

<style>
  .els {
    border-top: 1px solid var(--line);
    padding: 10px 20px 14px;
    max-height: 40%;
    overflow: auto;
    flex: none;
  }
  .h {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 8px;
  }
  h3 {
    font: 590 13px/20px var(--disp);
    color: var(--t1);
  }
  .hint {
    flex: 1;
    font-size: 12px;
  }
  .flow {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
  }
  .br {
    flex-basis: 100%;
    height: 0;
  }
  .el {
    flex: none;
    font: inherit;
    font-size: 12px;
  }
  .btn {
    border-radius: var(--r-item);
    background: var(--raised);
    box-shadow: var(--ring);
    color: var(--t1);
    padding: 0 8px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    transition: background-color var(--t-out) var(--eoq);
  }
  .btn:hover {
    background: var(--raised-hover);
    transition-duration: 0s;
  }
  .fld {
    padding: 0 6px;
    background: var(--field);
    border: 0;
    border-radius: var(--r-item);
    box-shadow: inset 0 0 0 1px var(--o-8);
    color: var(--t1);
    outline: 0;
  }
  .fld:focus {
    box-shadow:
      inset 0 0 0 1px var(--clay-line),
      0 0 0 3px var(--clay-glow);
  }
  .num {
    font-variant-numeric: tabular-nums;
  }
  .script-label {
    color: var(--t2);
  }
  .none {
    font-size: 12.5px;
  }
</style>
