<script lang="ts" module>
  import { loginOpen } from "./store.svelte";

  type Kind = "cookies" | "userpass" | "import";
  // Module state so the accounts page (empty state, palette) can open the same dialogs.
  const dialogs = $state({ cookies: false, userpass: false, import: false });
  let pasteText = $state("");
  let pasteRun = $state(false);

  export function openAdd(kind: Kind) {
    dialogs[kind] = true;
  }

  /** Embedded Roblox login (the split button's main action). */
  export const login = () => loginOpen(null);
</script>

<script lang="ts">
  import { DropdownMenu } from "bits-ui";
  import { t } from "../../lib/i18n/index.svelte";
  import { registerCommands } from "../../lib/commands.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Icon from "../../lib/ui/Icon.svelte";
  import ImportDialog from "./ImportDialog.svelte";
  import CookieDialog from "./CookieDialog.svelte";
  import UserPassDialog from "./UserPassDialog.svelte";
  import { bulk, stopBulk } from "./add.svelte";

  const ITEMS = [
    { icon: "globe", label: "add.login", run: login },
    { icon: "copy", label: "add.paste", run: () => openAdd("cookies") },
    { icon: "users", label: "add.userPass", run: () => openAdd("userpass") },
    { icon: "note", label: "accounts.importOld", run: () => openAdd("import") },
  ] as const;

  // Text or .txt files dropped anywhere on the window are scanned for cookies. Drags that start inside the
  // app (rows, selected text, links) never count, only ones from other programs.
  let inside = false;
  const external = (e: DragEvent) => !inside && !!e.dataTransfer?.types.some((x) => x === "Files" || x === "text/plain");

  function dragOver(e: DragEvent) {
    if (!external(e)) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
  }

  async function drop(e: DragEvent) {
    if (!external(e) || !e.dataTransfer) return;
    e.preventDefault();
    const files = [...e.dataTransfer.files];
    const parts = await Promise.all(files.map((f) => f.text().catch(() => "")));
    if (!files.length) parts.push(e.dataTransfer.getData("text/plain"));
    pasteText = parts.join("\n");
    pasteRun = true;
    dialogs.cookies = true;
  }

  $effect(() =>
    registerCommands([
      { id: "add.login", group: "app", icon: "globe", label: () => t("cmd.addLogin"), run: login },
      { id: "add.paste", group: "app", icon: "copy", label: () => t("cmd.addPaste"), run: () => openAdd("cookies") },
      { id: "add.userPass", group: "app", icon: "users", label: () => t("cmd.addUserPass"), run: () => openAdd("userpass") },
      { id: "accounts.import", group: "app", icon: "note", label: () => t("cmd.import"), run: () => openAdd("import") },
    ]),
  );
</script>

<svelte:window
  ondragstartcapture={() => (inside = true)}
  ondragendcapture={() => (inside = false)}
  ondragover={dragOver}
  ondrop={drop}
/>

{#if bulk.queue.length}
  <span class="bulk" role="status">
    {t("add.bulkProgress", { i: bulk.index + 1, n: bulk.queue.length, name: bulk.queue[bulk.index]?.username ?? "" })}
    <IconButton icon="x" size={12} label={t("add.bulkStop")} onclick={stopBulk} />
  </span>
{/if}
<div class="split">
  <Button variant="primary" icon="plus" onclick={login}>{t("header.addAccount")}</Button>
  <DropdownMenu.Root>
    <DropdownMenu.Trigger class="caret" aria-label={t("add.more")}><Icon name="down" size={12} /></DropdownMenu.Trigger>
    <DropdownMenu.Portal>
      <DropdownMenu.Content class="menu" align="end" sideOffset={6}>
        {#each ITEMS as item (item.label)}
          <DropdownMenu.Item class="mi" onSelect={item.run}><Icon name={item.icon} />{t(item.label)}</DropdownMenu.Item>
        {/each}
      </DropdownMenu.Content>
    </DropdownMenu.Portal>
  </DropdownMenu.Root>
</div>

<CookieDialog bind:open={dialogs.cookies} bind:text={pasteText} bind:run={pasteRun} />
<UserPassDialog bind:open={dialogs.userpass} />
<ImportDialog bind:open={dialogs.import} />

<style>
  .split {
    display: flex;
    align-items: center;
  }
  .split :global(.btn) {
    border-radius: 999px 0 0 999px;
    padding-right: 8px;
  }
  .split :global(.caret) {
    display: grid;
    place-items: center;
    width: 26px;
    height: var(--h-control);
    margin-left: 1px;
    border-radius: 0 999px 999px 0;
    background: var(--inv);
    color: var(--inv-ink);
    box-shadow: 0 0.5px 1px 1px var(--shadow-drop);
    transition: background-color var(--t-out) var(--eoq);
  }
  .split :global(.caret:hover),
  .split :global(.caret[data-state="open"]) {
    background: var(--inv-hover);
    transition-duration: 0s;
  }
  .bulk {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-right: 8px;
    font-size: 12px;
    color: var(--t2);
    font-variant-numeric: tabular-nums;
  }
</style>
