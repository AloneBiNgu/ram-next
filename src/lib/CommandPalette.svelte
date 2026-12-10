<script lang="ts">
  import { Command, Dialog } from "bits-ui";
  import { GROUPS, palette, registry, type Command as Cmd } from "./commands.svelte";
  import { t } from "./i18n/index.svelte";
  import Icon from "./ui/Icon.svelte";
  import Kbd from "./ui/Kbd.svelte";
  import Avatar from "./ui/Avatar.svelte";

  const groups = $derived(GROUPS.map((g) => ({ g, items: registry.list.filter((c) => c.group === g) })).filter((x) => x.items.length));

  function run(c: Cmd) {
    palette.open = false;
    c.run?.();
  }
</script>

<Dialog.Root bind:open={palette.open}>
  <Dialog.Portal>
    <Dialog.Overlay class="scrim" />
    <Dialog.Content class="pal" aria-label={t("palette.label")}>
      <Command.Root loop>
        {#if palette.context}
          <div class="ctx">
            <span class="chip">
              <span class="stack">
                {#each palette.context.avatars as a (a.name)}<Avatar name={a.name} color={a.color} size="xs" />{/each}
              </span>
              {palette.context.label}
            </span>
          </div>
        {/if}
        <div class="q"><Command.Input placeholder={t("palette.placeholder")} aria-label={t("palette.label")} /></div>
        <Command.List class="lst">
          <Command.Viewport>
            <Command.Empty class="empty">{t("palette.empty")}</Command.Empty>
            {#each groups as { g, items } (g)}
              <Command.Group value={g}>
                <Command.GroupHeading class="gl">{t(`palette.group.${g}`)}</Command.GroupHeading>
                <Command.GroupItems>
                  {#each items as c (c.id)}
                    <Command.Item class="opt" value={c.id} keywords={[c.label()]} disabled={!c.run || c.disabled?.()} onSelect={() => run(c)}>
                      <Icon name={c.icon} />{c.label()}
                      <span class="k">
                        {#if c.hint}{c.hint()}{:else if c.keys}<Kbd keys={c.keys} />{/if}
                        {#if c.submenu}<Icon name="right" size={12} />{/if}
                      </span>
                    </Command.Item>
                  {/each}
                </Command.GroupItems>
              </Command.Group>
            {/each}
          </Command.Viewport>
        </Command.List>
      </Command.Root>
      <div class="ft">
        <span><Kbd size="sm" keys={["↑", "↓"]} /> {t("palette.choose")}</span>
        <span><Kbd size="sm" keys={["Enter"]} /> {t("palette.run")}</span>
        <span><Kbd size="sm" keys={["Esc"]} /> {t("palette.close")}</span>
      </div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<style>
  :global(.scrim) {
    position: fixed;
    inset: 0;
    background: var(--scrim);
    z-index: 10;
    animation: fade var(--t-menu-in) var(--eoq);
  }
  :global(.pal) {
    position: fixed;
    top: 92px;
    left: calc(50% + 106px);
    transform: translateX(-50%);
    width: 640px;
    background: var(--pop);
    backdrop-filter: blur(20px);
    border-radius: var(--r-card);
    box-shadow: var(--pop-shadow);
    z-index: 11;
    overflow: hidden;
    animation: enter var(--t-menu-in) var(--eoq);
  }
  :global(.pal:focus-visible) {
    outline: none;
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @keyframes enter {
    from {
      opacity: 0;
      transform: translate(-50%, -4px);
    }
  }
  .ctx {
    display: flex;
    padding: 12px 14px 0;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 24px;
    padding: 0 8px 0 5px;
    border-radius: var(--r-item);
    background: var(--o-6);
    font-size: 12px;
    color: var(--t2);
  }
  .stack {
    display: flex;
  }
  .stack :global(.av) {
    box-shadow: 0 0 0 1.5px var(--pop);
    margin-left: -4px;
  }
  .stack :global(.av:first-child) {
    margin-left: 0;
  }
  .q {
    display: flex;
    align-items: center;
    height: 50px;
    padding: 0 16px;
    border-bottom: 1px solid var(--line);
  }
  .q :global(input) {
    flex: 1;
    background: none;
    border: 0;
    outline: 0;
    color: var(--t1);
    font: 400 16px/1 var(--ui);
    letter-spacing: -0.01em;
  }
  .q :global(input::placeholder) {
    color: var(--t3);
  }
  :global(.lst) {
    padding: 6px 0;
    max-height: min(480px, calc(100vh - 260px));
    overflow: auto;
  }
  :global(.pal .gl) {
    padding: 8px 18px 4px;
    font: 510 11.5px/1.4 var(--ui);
    color: var(--t3);
  }
  :global(.pal .empty) {
    padding: 14px 18px;
    color: var(--t3);
  }
  :global(.opt) {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 36px;
    margin: 0 6px;
    padding: 0 10px 0 12px;
    border-radius: 8px;
    color: var(--t2);
    cursor: default;
  }
  :global(.opt > svg) {
    color: var(--t3);
  }
  :global(.opt[data-selected]) {
    background: var(--o-6);
    color: var(--t1);
  }
  :global(.opt[data-selected] > svg) {
    color: var(--t1);
  }
  :global(.opt[data-disabled]) {
    color: var(--t3);
  }
  .k {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--t3);
    font-size: 12px;
  }
  .ft {
    display: flex;
    align-items: center;
    gap: 14px;
    height: 36px;
    padding: 0 16px;
    border-top: 1px solid var(--line);
    color: var(--t3);
    font-size: 12px;
  }
  .ft span {
    display: flex;
    align-items: center;
    gap: 6px;
  }
</style>
