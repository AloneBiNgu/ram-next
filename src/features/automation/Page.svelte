<script lang="ts">
  import { t } from "../../lib/i18n/index.svelte";
  import { errorText } from "../../lib/errors";
  import { registerCommands } from "../../lib/commands.svelte";
  import { showError, showInfo } from "../../lib/toast.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import Tabs from "../../lib/ui/Tabs.svelte";
  import ControlTab from "./ControlTab.svelte";
  import SchedulerTab from "./SchedulerTab.svelte";
  import AutomationSettings from "./AutomationSettings.svelte";
  import { automation, clearElements, send, setNexus, type Command } from "./automation.svelte";

  type Tab = "control" | "scheduler" | "settings";
  let tab: Tab = $state("control");

  const statusText = $derived.by(() => {
    const s = automation.status;
    if (s.listening) return t("nexus.listening", { addr: s.listening, n: s.online });
    if (s.error) return errorText(s.error, "nexus");
    return t("nexus.off");
  });

  async function toggle() {
    try {
      await setNexus(!automation.status.listening);
    } catch (e) {
      showError("nexus.failed", { message: errorText(e, "nexus") });
    }
  }

  async function toChecked(command: Command) {
    try {
      showInfo("nexus.sent", { n: await send(null, command) });
    } catch (e) {
      showError("nexus.failed", { message: errorText(e, "nexus") });
    }
  }

  const ticked = () => automation.rows.filter((r) => r.isChecked && r.online).length;

  $effect(() =>
    registerCommands([
      { id: "nexus.rejoin", group: "selection", icon: "refresh", label: () => t("nexus.cmd.rejoin"), disabled: () => !ticked(), run: () => toChecked({ kind: "rejoin" }) },
      { id: "nexus.mute", group: "selection", icon: "minus", label: () => t("nexus.cmd.mute"), disabled: () => !ticked(), run: () => toChecked({ kind: "mute" }) },
      { id: "nexus.unmute", group: "selection", icon: "play", label: () => t("nexus.cmd.unmute"), disabled: () => !ticked(), run: () => toChecked({ kind: "unmute" }) },
      { id: "nexus.performance", group: "selection", icon: "gauge", label: () => t("nexus.cmd.performance"), disabled: () => !ticked(), run: () => toChecked({ kind: "performance", fps: null }) },
      {
        id: "nexus.clearElements",
        group: "app",
        icon: "x",
        label: () => t("nexus.cmd.clearElements"),
        disabled: () => !automation.elements.length,
        run: () => clearElements().catch((e) => showError("nexus.failed", { message: errorText(e, "nexus") })),
      },
    ]),
  );
</script>

<div class="page">
  <div class="head">
    <h1>{t("nav.automation")}</h1>
    <span class="sub" class:ok={!!automation.status.listening} class:err={!automation.status.listening && !!automation.status.error} role="status">{statusText}</span>
    <Button variant={automation.status.listening ? "raised" : "primary"} icon={automation.status.listening ? "stop" : "play"} onclick={toggle}>
      {automation.status.listening ? t("nexus.stop") : t("nexus.start")}
    </Button>
    <span class="grow"></span>
    <Tabs
      bind:value={tab}
      label={t("automation.tabs")}
      items={[
        { value: "control", label: t("automation.tab.control"), count: automation.rows.length },
        { value: "scheduler", label: t("automation.tab.scheduler") },
        { value: "settings", label: t("automation.tab.settings") },
      ]}
    />
  </div>
  {#if tab === "control"}
    <ControlTab />
  {:else if tab === "scheduler"}
    <SchedulerTab />
  {:else}
    <div class="settings"><AutomationSettings /></div>
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 14px 20px 10px;
  }
  h1 {
    font: 590 20px/28px var(--disp);
    letter-spacing: -0.015em;
  }
  .sub {
    color: var(--t3);
    font-variant-numeric: tabular-nums;
  }
  .sub.ok {
    color: var(--ok);
  }
  .sub.err {
    color: var(--crit);
  }
  .grow {
    flex: 1;
  }
  .settings {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 20px 20px;
    max-width: 760px;
  }
</style>
