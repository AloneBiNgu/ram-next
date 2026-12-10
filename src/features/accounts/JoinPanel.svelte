<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import Kbd from "../../lib/ui/Kbd.svelte";
  import Switch from "../../lib/ui/Switch.svelte";
  import Avatar from "../../lib/ui/Avatar.svelte";
  import { accounts, type Account } from "./fixture";

  let { selected, placeInput = $bindable(null) }: { selected: Account[]; placeInput?: HTMLInputElement | null } = $props();

  let placeId = $state("2753915549");
  let jobId = $state("");
  let vip = $state("");
  let shuffle = $state(true);
  // shortcut: game name resolved from the fixture; S4 resolves it from the Roblox API.
  const gameName = $derived(accounts.find((a) => String(a.placeId) === placeId.trim())?.game ?? undefined);
</script>

<section class="sec">
  <h2>{t("join.title")}<span class="meta"><Kbd keys={["Ctrl", "J"]} /></span></h2>
  <div class="fld">
    <label for="join-place">{t("join.placeId")}</label>
    <Input id="join-place" inputmode="numeric" bind:value={placeId} bind:ref={placeInput} tag={gameName} />
  </div>
  <div class="fld">
    <label for="join-job">{t("join.jobId")}</label>
    <Input id="join-job" bind:value={jobId} placeholder={t("join.jobIdPlaceholder")} />
  </div>
  <div class="fld">
    <label for="join-vip">{t("join.vip")}</label>
    <Input id="join-vip" icon="globe" bind:value={vip} placeholder={t("join.vipPlaceholder")} />
  </div>
  <div class="setrow">
    <div class="lbl"><span>{t("join.shuffle")}</span><small>{t("join.shuffleHint")}</small></div>
    <Switch bind:checked={shuffle} label={t("join.shuffle")} />
  </div>
  <Button variant="join" icon="play" disabled={!selected.length || !placeId.trim()}>
    {t("join.button", { n: selected.length })}
    <span class="stack">
      {#each selected.slice(0, 3) as a (a.userId)}<Avatar name={a.name} color={a.color} size="sm" />{/each}
    </span>
  </Button>
</section>

<style>
  .sec {
    padding: 16px;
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
    display: flex;
    align-items: center;
  }
  .fld {
    margin-bottom: 10px;
  }
  label {
    display: block;
    font-size: 12px;
    color: var(--t3);
    margin-bottom: 5px;
  }
  .setrow {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin: 12px 0 14px;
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
  .stack {
    display: flex;
    margin-left: 4px;
  }
  .stack :global(.av) {
    box-shadow: 0 0 0 1.5px var(--clay);
    margin-left: -4px;
  }
  .stack :global(.av:first-child) {
    margin-left: 0;
  }
</style>
