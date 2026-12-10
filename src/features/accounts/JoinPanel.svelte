<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import { registerCommands } from "../../lib/commands.svelte";
  import { settings, saveSettings } from "../../lib/settings.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Input from "../../lib/ui/Input.svelte";
  import Kbd from "../../lib/ui/Kbd.svelte";
  import Switch from "../../lib/ui/Switch.svelte";
  import Tabs from "../../lib/ui/Tabs.svelte";
  import Avatar from "../../lib/ui/Avatar.svelte";
  import StateGlyph from "../../lib/ui/StateGlyph.svelte";
  import SettingRow from "../../lib/ui/SettingRow.svelte";
  import Prompt from "../../lib/ui/Prompt.svelte";
  import { accounts, type Account } from "./store.svelte";
  import { swatch } from "./format";
  import {
    launch,
    join,
    cancelJoin,
    saveTarget,
    copyLink,
    gameInfo,
    gameName,
    toggleFavorite,
    type GameInfo,
    type JoinInput,
    type Step,
  } from "./launch.svelte";
  import { errorText } from "../../lib/errors";

  let { selected }: { selected: Account[] } = $props();

  let mode = $state<"place" | "follow">("place");
  let place = $state("");
  let job = $state("");
  let vip = $state("");
  let follow = $state("");
  let placeInput: HTMLInputElement | null = $state(null);
  let followInput: HTMLInputElement | null = $state(null);
  let info: GameInfo | null = $state(null);
  let lookup: "idle" | "busy" | "missing" = $state("idle");
  let copyOpen = $state(false);

  // Start from the last game played, like upstream's remembered PlaceId; once, so clearing the field sticks.
  let prefilled = false;
  $effect(() => {
    if (prefilled || !launch.recent.length) return;
    prefilled = true;
    if (!place) place = String(launch.recent[0].placeId);
  });

  const placeId = $derived(/^\d+$/.test(place.trim()) ? Number(place.trim()) : null);

  // Game name and icon for a typed PlaceId, after a short pause in typing.
  $effect(() => {
    const id = placeId;
    info = null;
    if (id == null) {
      lookup = "idle";
      return;
    }
    lookup = "busy";
    const timer = setTimeout(async () => {
      const got = await gameInfo(id);
      if (placeId !== id) return;
      info = got;
      lookup = got ? "idle" : "missing";
    }, 400);
    return () => clearTimeout(timer);
  });

  const games = $derived([...launch.favorites, ...launch.recent.filter((r) => !launch.favorites.some((f) => f.placeId === r.placeId))]);
  const isFav = $derived(placeId != null && launch.favorites.some((g) => g.placeId === placeId));
  const target: JoinInput = $derived(mode === "follow" ? { place: "", job: "", vip: "", follow } : { place, job, vip, follow: "" });
  const hasSaved = $derived(selected.some((a) => a.fields.SavedPlaceId));
  const canJoin = $derived(
    selected.length > 0 && !launch.running && (mode === "follow" ? !!follow.trim() : !!(place.trim() || job.trim() || vip.trim()) || hasSaved),
  );
  const batch = $derived(accounts.list.filter((a) => a.userId in launch.progress));

  function start() {
    if (canJoin) join(selected.map((a) => a.userId), target);
    else if (mode === "follow") followInput?.focus();
    else placeInput?.focus();
  }

  function startFollow() {
    mode = "follow";
    queueMicrotask(() => followInput?.focus());
  }

  // An unknown name is stored empty; the list labels it "Place <id>".
  function fav() {
    if (placeId == null) return;
    toggleFavorite({ placeId, name: info?.name ?? launch.recent.find((g) => g.placeId === placeId)?.name ?? "" });
  }

  const STEP_GLYPH: Record<Step, "launching" | "playing" | "expired" | "idle"> = {
    queued: "idle",
    ticket: "launching",
    launching: "launching",
    done: "playing",
    error: "expired",
    cancelled: "idle",
  };

  $effect(() =>
    registerCommands([
      {
        id: "accounts.join",
        group: "selection",
        icon: "play",
        label: () => t("cmd.join", { game: info?.name ?? "Roblox" }),
        keys: ["Ctrl", "J"],
        disabled: () => selected.length === 0 || launch.running,
        run: start,
      },
      { id: "join.follow", group: "selection", icon: "users", label: () => t("cmd.follow"), disabled: () => selected.length === 0, run: startFollow },
      { id: "join.favorite", group: "app", icon: "star", label: () => t(isFav ? "join.fav.remove" : "join.fav.add"), disabled: () => placeId == null, run: fav },
    ]),
  );
</script>

<section class="sec">
  <h2>{t("join.title")}<span class="meta"><Kbd keys={["Ctrl", "J"]} /></span></h2>
  <div class="mode">
    <Tabs
      bind:value={mode}
      label={t("join.title")}
      items={[
        { value: "place", label: t("join.mode.place") },
        { value: "follow", label: t("join.mode.follow") },
      ]}
    />
  </div>

  {#if mode === "place"}
    <div class="fld">
      <label for="join-place">{t("join.placeId")}</label>
      <div class="line">
        <Input
          id="join-place"
          list="join-games"
          bind:value={place}
          bind:ref={placeInput}
          placeholder={hasSaved ? t("join.placeSaved") : t("join.placePlaceholder")}
          tag={lookup === "missing" ? t("join.notFound") : undefined}
        />
        <span class="fav" class:on={isFav}>
          <IconButton icon="star" label={t(isFav ? "join.fav.remove" : "join.fav.add")} aria-pressed={isFav} disabled={placeId == null} onclick={fav} />
        </span>
      </div>
      <datalist id="join-games">
        {#each games as g (g.placeId)}<option value={g.placeId}>{gameName(g)}</option>{/each}
      </datalist>
      {#if info}
        <div class="game" aria-live="polite">
          {#if info.icon}<img src={info.icon} alt="" width="20" height="20" />{/if}
          <span>{info.name}</span>
        </div>
      {/if}
    </div>
    <div class="fld">
      <label for="join-job">{t("join.jobId")}</label>
      <Input id="join-job" bind:value={job} placeholder={t("join.jobIdPlaceholder")} />
    </div>
    <div class="fld">
      <label for="join-vip">{t("join.vip")}</label>
      <Input id="join-vip" icon="globe" bind:value={vip} placeholder={t("join.vipPlaceholder")} />
    </div>
    <SettingRow label={t("join.shuffle")} hint={t("join.shuffleHint")} plain>
      <Switch
        checked={settings.launch.shuffle_job}
        onCheckedChange={(v) => saveSettings({ launch: { ...settings.launch, shuffle_job: v } })}
        label={t("join.shuffle")}
      />
    </SettingRow>
  {:else}
    <div class="fld">
      <label for="join-follow">{t("join.follow")}</label>
      <Input id="join-follow" icon="users" bind:value={follow} bind:ref={followInput} placeholder={t("join.followPlaceholder")} />
      <small class="hint">{t("join.followHint")}</small>
    </div>
  {/if}

  <div class="go">
    <Button variant="join" icon="play" disabled={!canJoin} onclick={start}>
      {t("join.button", { n: selected.length })}
      <span class="stack">
        {#each selected.slice(0, 3) as a (a.userId)}<Avatar name={a.username} color={swatch(a.userId)} src={accounts.headshots[a.userId]} size="sm" />{/each}
      </span>
    </Button>
    {#if mode === "place"}
      <IconButton icon="bookmark" label={t("join.save")} disabled={!selected.length} onclick={() => saveTarget(selected.map((a) => a.userId), place, job)} />
    {/if}
    {#if settings.general.dev_mode}
      <IconButton icon="copy" label={t("join.copyLink")} disabled={selected.length !== 1} onclick={() => (copyOpen = true)} />
    {/if}
  </div>

  {#if batch.length}
    <div class="prog" aria-live="polite">
      <div class="prog-head">
        <span>{t("join.progress")}</span>
        {#if launch.running}<Button size="sm" icon="stop" onclick={cancelJoin}>{t("join.cancel")}</Button>{/if}
      </div>
      <ul>
        {#each batch as a (a.userId)}
          {@const p = launch.progress[a.userId]}
          <li>
            <StateGlyph state={STEP_GLYPH[p.step]} size={12} />
            <span class="nm priv">{a.username}</span>
            <span class="st" class:err={p.step === "error"} title={p.error ? errorText(p.error, "launch") : undefined}>
              {p.error ? errorText(p.error, "launch") : t(`join.step.${p.step}`)}
            </span>
          </li>
        {/each}
      </ul>
    </div>
  {/if}
</section>

{#if selected.length === 1}
  <Prompt
    bind:open={copyOpen}
    title={t("join.copyLinkTitle")}
    text={t("join.copyLinkText")}
    confirmLabel={t("join.copyLinkConfirm")}
    danger
    onconfirm={() => copyLink(selected[0].userId, target)}
  />
{/if}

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
  .mode {
    margin-bottom: 12px;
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
  .line {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .line > :global(.inp) {
    flex: 1;
    min-width: 0;
  }
  .fav.on :global(.i) {
    fill: currentColor;
    color: var(--clay);
  }
  .game {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
    color: var(--t2);
    font-size: 12.5px;
    min-width: 0;
  }
  .game img {
    border-radius: 4px;
    flex: none;
  }
  .game span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint {
    display: block;
    margin-top: 5px;
  }
  small {
    color: var(--t3);
    font-size: 12px;
  }
  .go {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .go > :global(.btn) {
    flex: 1;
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
  .prog {
    margin-top: 14px;
  }
  .prog-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: var(--h-control);
    font-size: 12px;
    color: var(--t3);
    margin-bottom: 4px;
  }
  ul {
    list-style: none;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 168px;
    overflow-y: auto;
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 24px;
    font-size: 12.5px;
    min-width: 0;
  }
  .nm {
    color: var(--t1);
    flex: none;
    max-width: 45%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .st {
    margin-left: auto;
    color: var(--t3);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .st.err {
    color: var(--crit);
  }
</style>
