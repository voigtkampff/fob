<script lang="ts">
  // winperf: the Aurora detail drawer. One 554px shell for all nine detail
  // kinds: 76px header with history navigation, independently scrolling
  // body, 64px footer with the seven resource jumps. The body content is a
  // snippet from the caller; the shell owns the enter/switch/exit motion,
  // focus handling and the cancel-the-old-exit rule, so a fast close followed
  // by a fast open can never be closed by the previous exit callback.
  import type { Snippet } from "svelte";
  import { tick } from "svelte";
  import type { DetailKind } from "./detail";
  import { DETAIL_KINDS, FOOTER_KINDS } from "./detail";
  import { t } from "$lib/i18n";
  import {
    Cpu,
    Gauge,
    MemoryStick,
    HardDrive,
    Globe,
    Thermometer,
    Server,
    HeartPulse,
    ListTree,
    ChevronLeft,
    ChevronRight,
    X,
    Pause,
    Play,
  } from "@lucide/svelte";

  const META: Record<
    DetailKind,
    { icon: typeof Cpu; accent: string; key: string }
  > = {
    cpu: {
      icon: Cpu,
      accent: "var(--fob-cpu, var(--chart-1))",
      key: "detail.cpu",
    },
    gpu: {
      icon: Gauge,
      accent: "var(--fob-gpu, var(--chart-2))",
      key: "detail.gpu",
    },
    memory: {
      icon: MemoryStick,
      accent: "var(--fob-memory, var(--chart-3))",
      key: "detail.memory",
    },
    storage: {
      icon: HardDrive,
      accent: "var(--fob-io, var(--chart-4))",
      key: "detail.storage",
    },
    network: {
      icon: Globe,
      accent: "var(--fob-cpu, var(--chart-1))",
      key: "detail.network",
    },
    temp: {
      icon: Thermometer,
      accent: "var(--fob-temperature, var(--chart-5))",
      key: "detail.temp",
    },
    system: {
      icon: Server,
      accent: "var(--fob-neutral, var(--chart-1))",
      key: "detail.system",
    },
    diskHealth: {
      icon: HeartPulse,
      accent: "var(--fob-io, var(--chart-4))",
      key: "detail.diskHealth",
    },
    process: {
      icon: ListTree,
      accent: "var(--fob-neutral, var(--chart-1))",
      key: "detail.process",
    },
  };

  let {
    kind,
    canBack = false,
    canForward = false,
    statusText = "",
    isFrozen = false,
    onBack = () => {},
    onForward = () => {},
    onClose = () => {},
    onNavigate = (_kind: DetailKind) => {},
    onPause = (_value: boolean) => {},
    pidText = "",
    children,
  }: {
    kind: DetailKind | null;
    canBack?: boolean;
    canForward?: boolean;
    statusText?: string;
    isFrozen?: boolean;
    onBack?: () => void;
    onForward?: () => void;
    onClose?: () => void;
    onNavigate?: (kind: DetailKind) => void;
    onPause?: (value: boolean) => void;
    /** When set (process drawer) the footer shows this instead of the pill. */
    pidText?: string;
    children?: Snippet<[DetailKind]>;
  } = $props();

  let phase = $state<"closed" | "open" | "leaving">("closed");
  /** The kind whose content stays on screen while the shell exits. */
  let shown = $state<DetailKind | null>(null);
  let entering = $state(false);
  let switchDir = $state<"left" | "right">("right");
  let generation = 0;
  let exitTimer: ReturnType<typeof setTimeout> | undefined;
  let opener: HTMLElement | null = null;
  let titleEl: HTMLElement | null = $state(null);
  let prevKind: DetailKind | null = null;

  function reducedMotion() {
    return (
      typeof matchMedia !== "undefined" &&
      matchMedia("(prefers-reduced-motion: reduce)").matches
    );
  }

  function restoreFocus() {
    if (opener?.isConnected) opener.focus();
    opener = null;
  }

  $effect(() => {
    const next = kind;
    if (next === prevKind) return;
    const gen = ++generation;
    clearTimeout(exitTimer);
    if (next) {
      if (phase === "closed") {
        opener =
          document.activeElement instanceof HTMLElement
            ? document.activeElement
            : null;
        shown = next;
        phase = "open";
        entering = !reducedMotion();
        void tick().then(() => {
          if (gen === generation) titleEl?.focus();
        });
      } else {
        // Switch content inside the open drawer (or rescue a leaving one).
        if (prevKind)
          switchDir =
            DETAIL_KINDS.indexOf(next) > DETAIL_KINDS.indexOf(prevKind)
              ? "right"
              : "left";
        shown = next;
        phase = "open";
        entering = false;
      }
    } else if (phase === "open") {
      phase = "leaving";
      if (reducedMotion()) {
        phase = "closed";
        shown = null;
        restoreFocus();
      } else {
        exitTimer = setTimeout(() => {
          // A newer open/cancel bumped the generation: this exit is stale.
          if (gen !== generation) return;
          phase = "closed";
          shown = null;
          restoreFocus();
        }, 145);
      }
    }
    prevKind = next;
  });

  const icon = $derived(shown ? META[shown].icon : null);
  const accent = $derived(shown ? META[shown].accent : "var(--fob-selected)");
  const title = $derived(shown ? $t(META[shown].key) : "");
</script>

{#if phase !== "closed" && shown}
  <div
    class="scrim"
    class:leaving={phase === "leaving"}
    onclick={(event) => {
      if (event.target === event.currentTarget) onClose();
    }}
    role="presentation"
  >
    <div
      class="drawer"
      class:entering
      class:leaving={phase === "leaving"}
      style={`--detail-accent:${accent}`}
      role="dialog"
      aria-label={title}
    >
      <header class="dtop">
        {#if icon}{@const Icon = icon}<Icon class="dicon size-4" />{/if}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <h2 bind:this={titleEl} tabindex={-1} class="dtitle">{title}</h2>
        <span class="spacer"></span>
        <button
          class="dbtn"
          onclick={onBack}
          disabled={!canBack}
          aria-label={$t("drawer.back")}
          title={$t("drawer.back")}><ChevronLeft class="size-4" /></button
        >
        <button
          class="dbtn"
          onclick={onForward}
          disabled={!canForward}
          aria-label={$t("drawer.forward")}
          title={$t("drawer.forward")}><ChevronRight class="size-4" /></button
        >
        <button
          class="dbtn"
          onclick={onClose}
          aria-label={$t("drawer.close")}
          title={$t("drawer.close")}><X class="size-4" /></button
        >
      </header>
      {#each [shown] as bodyKind (bodyKind)}
        <div
          class="dmain"
          class:slide-left={switchDir === "left" && !entering}
          class:slide-right={switchDir === "right" && !entering}
        >
          {@render children?.(bodyKind)}
        </div>
      {/each}
      <footer class="dfoot">
        {#each FOOTER_KINDS as fk (fk)}
          {@const FkIcon = META[fk].icon}
          <button
            class="dbtn chip"
            class:active={shown === fk}
            onclick={() => onNavigate(fk)}
            aria-pressed={shown === fk}
            aria-label={$t(META[fk].key)}
            title={$t(META[fk].key)}><FkIcon class="size-4" /></button
          >
        {/each}
        {#if pidText}
          <span class="dpill">{pidText}</span>
        {:else}
          <button
            type="button"
            class="dpill"
            class:frozen={isFrozen}
            onclick={() => onPause(!isFrozen)}
            aria-pressed={isFrozen}
            title={isFrozen ? $t("mini.resume") : $t("mini.pause")}
            >{statusText ||
              (isFrozen ? $t("mini.paused") : $t("mini.live"))}</button
          >
        {/if}
      </footer>
    </div>
  </div>
{/if}

<style>
  .scrim {
    position: absolute;
    inset: 0;
    z-index: 20;
    background: #050a1d44;
  }
  :global(.light) .scrim {
    background: #1d223124;
  }
  .scrim.leaving {
    animation: scrim-out 145ms cubic-bezier(0.42, 0, 0.85, 0.56) forwards;
  }
  @keyframes scrim-out {
    to {
      background-color: transparent;
    }
  }
  .drawer {
    height: 100%;
    width: 554px;
    max-width: 100%;
    position: absolute;
    right: 0;
    top: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    border-left: 1px solid var(--border);
    border-radius: 20px 0 0 20px;
    /* Translucent glass over the dashboard; the 28px blur makes the
       content behind unreadable so text stays crisp. */
    background: linear-gradient(
      145deg,
      color-mix(
        in srgb,
        var(--detail-accent) 7%,
        color-mix(in srgb, var(--card) 84%, transparent)
      ),
      color-mix(in srgb, var(--background) 90%, transparent)
    );
    -webkit-backdrop-filter: blur(28px) saturate(140%);
    backdrop-filter: blur(28px) saturate(140%);
    box-shadow: -12px 0 64px rgb(0 0 0 / 0.16);
  }
  .drawer.entering {
    animation: drawer-in 235ms var(--ease-aurora);
  }
  @keyframes drawer-in {
    from {
      opacity: 0;
      transform: translateX(76px);
    }
  }
  .drawer.leaving {
    animation: drawer-out 145ms cubic-bezier(0.42, 0, 0.85, 0.56) forwards;
  }
  @keyframes drawer-out {
    to {
      opacity: 0;
      transform: translateX(46px);
    }
  }
  .dtop {
    height: 76px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 23px 0 30px;
    border-bottom: 1px solid var(--border);
  }
  :global(svg.dicon) {
    color: var(--detail-accent);
    flex: none;
  }
  .dtitle {
    font-size: 18px;
    font-weight: 550;
    letter-spacing: -0.037em;
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    outline: none;
  }
  .spacer {
    flex: 1;
  }
  .dbtn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    flex: none;
    border-radius: var(--radius-sm, 6px);
    color: var(--muted-foreground);
  }
  .dbtn:hover:not(:disabled) {
    background: color-mix(in oklab, var(--foreground) 8%, transparent);
    color: var(--foreground);
  }
  .dbtn:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .dmain {
    overflow-y: auto;
    flex: 1;
    min-height: 0;
    scrollbar-width: thin;
    scrollbar-color: var(--border) transparent;
    padding: 0 30px 16px;
    overscroll-behavior: contain;
  }
  .dmain::-webkit-scrollbar {
    width: 4px;
  }
  .dmain::-webkit-scrollbar-thumb {
    background: var(--border);
  }
  .dmain.slide-left {
    animation: slide-left 170ms var(--ease-aurora);
  }
  .dmain.slide-right {
    animation: slide-right 170ms var(--ease-aurora);
  }
  @keyframes slide-left {
    from {
      opacity: 0;
      transform: translateX(-14px);
    }
  }
  @keyframes slide-right {
    from {
      opacity: 0;
      transform: translateX(14px);
    }
  }
  .dfoot {
    height: 64px;
    flex: none;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 28px;
    border-top: 1px solid var(--border);
  }
  .dbtn.chip {
    width: 39px;
    height: 37px;
    border-radius: var(--radius-sm, 6px);
  }
  .dbtn.chip.active {
    background: color-mix(in srgb, var(--detail-accent) 13%, transparent);
    color: var(--detail-accent);
  }
  /* Live/paused capsule on the right; click toggles the pause. */
  .dpill {
    margin-left: auto;
    padding: 5px 9px;
    font-size: 12px;
    font-weight: 470;
    letter-spacing: -0.01em;
    border-radius: 7px;
    background: var(
      --veil,
      color-mix(in oklab, var(--foreground) 7%, transparent)
    );
    color: var(--muted-foreground);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  button.dpill:hover {
    color: var(--foreground);
    background: color-mix(in oklab, var(--foreground) 10%, transparent);
  }
  .dpill.frozen {
    color: var(--fob-io);
  }
  /* TauCeti: squarer shell, accent bar under the header, lime active pill. */
  :global([data-theme="TauCeti"]) .drawer {
    border-radius: 5px;
    background: linear-gradient(142deg, #1c202b 0%, #101217 35%);
  }
  :global([data-theme="TauCeti"]) .dtop {
    background: #0a0c10;
    box-shadow: inset 3px 0 var(--detail-accent);
  }
  :global([data-theme="TauCeti"]) .dbtn {
    border-radius: 4px;
  }
  :global([data-theme="TauCeti"]) .dbtn.chip.active {
    background: var(--fob-selected);
    color: #101217;
    font-weight: 730;
  }
</style>
