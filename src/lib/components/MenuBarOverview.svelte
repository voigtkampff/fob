<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { Button } from "$lib/components/ui/button/index.js";
  import {
    Pause,
    Play,
    Maximize2,
    X,
    Pin,
    PinOff,
    Blend,
    Clock,
    ArrowUpRight,
  } from "@lucide/svelte";
  import * as Popover from "$lib/components/ui/popover/index.js";
  import OpacitySlider from "./OpacitySlider.svelte";
  import { settingsStore } from "$lib/stores/settings";
  import { miniOpacity } from "$lib/utils/mini-opacity.js";
  import { miniInk } from "$lib/utils/mini-ink.js";
  import { themeIsDark } from "$lib/utils/theme-tokens.js";
  import Dashboard from "./dashboard/Dashboard.svelte";
  import type { DetailKind } from "./dashboard/detail";
  import { themeStore, paletteTokens } from "$lib/stores/theme";
  import { t } from "$lib/i18n";
  import { miniStyle } from "$lib/utils/mini-layout.js";
  import type { OverviewSnapshot, ProcessIdentity } from "$lib/types";
  let data: OverviewSnapshot | null = null;
  let error = "";
  let visible = false;
  let destroyed = false;
  let clock = Date.now();
  let gpuId = "";
  let inFlight: Promise<void> | null = null;
  let poll: ReturnType<typeof setTimeout>;
  let ticker: ReturnType<typeof setInterval>;
  const listeners: UnlistenFn[] = [];
  let panel: HTMLDivElement;
  let detail: DetailKind | null = null;
  const toTop = (_view: DetailKind | null) => panel?.scrollTo(0, 0);
  $: toTop(detail);
  $: age = data
    ? Math.max(0, Math.floor((clock - data.captured_at) / 1000))
    : 0;
  $: stale =
    !!data && clock - data.captured_at > Math.max(10000, data.interval * 3);
  async function fetchOverview() {
    try {
      const next = await invoke<OverviewSnapshot>("get_overview");
      if (!destroyed) {
        if (!next.gpus.some((g) => g.id === gpuId))
          gpuId =
            next.gpus.find((g) => g.utilization !== null)?.id ??
            next.gpus[0]?.id ??
            "";
        data = next;
        error = next.error ?? "";
        clock = Date.now();
      }
    } catch (e) {
      if (!destroyed) error = String(e);
    }
  }
  function read() {
    if (inFlight) return inFlight;
    inFlight = fetchOverview().finally(() => {
      inFlight = null;
    });
    return inFlight;
  }
  function schedule() {
    clearTimeout(poll);
    if (!visible || destroyed) return;
    poll = setTimeout(
      async () => {
        await read();
        schedule();
      },
      Math.min(data?.interval ?? 3000, 3000),
    );
  }
  async function visibility(value: boolean) {
    visible = value;
    if (!visible) {
      detail = null;
    }
    clearTimeout(poll);
    clearInterval(ticker);
    if (visible && !destroyed) {
      ticker = setInterval(() => {
        clock = Date.now();
      }, 1000);
      await read();
      schedule();
    }
  }
  let pinned = false;
  async function togglePin() {
    try {
      pinned = await invoke<boolean>("set_companion_pinned", {
        pinned: !pinned,
      });
    } catch (e) {
      error = String(e);
    }
  }
  let press: { x: number; y: number } | null = null;
  const onBar = (event: MouseEvent) =>
    event.button === 0 &&
    !(event.target as HTMLElement).closest("button, a, input");
  function pressBar(event: MouseEvent) {
    press = onBar(event) ? { x: event.screenX, y: event.screenY } : null;
  }
  function moveBar(event: MouseEvent) {
    if (!press || (event.buttons & 1) === 0) return void (press = null);
    if (Math.hypot(event.screenX - press.x, event.screenY - press.y) < 4)
      return;
    press = null;
    void invoke("mini_drag_begin")
      .then(() => getCurrentWindow().startDragging())
      .catch((e) => (error = String(e)));
  }
  /** Deep-link the main window to the processes page, whatever tab it
   * was last on (the overview "view all" and the footer share this). */
  function openProcesses() {
    void invoke("open_main_window", {
      process: null,
      page: "processes",
    }).catch(() => {});
  }
  /** A ranking row hands over a bare pid; recover the full identity from
   * whichever pool carries it so the main window can open its details. */
  function openProcessRow(p: { pid: number }) {
    const pools = [
      data?.processes,
      data?.top_cpu,
      data?.top_gpu,
      data?.top_memory,
    ];
    const full = pools
      .map((list) => list?.find((row) => row?.pid === p.pid))
      .find(Boolean);
    if (!full) return openProcesses();
    void invoke("open_main_window", {
      process: {
        pid: full.pid,
        start_time: full.start_time,
        environment_id: full.environment_id ?? null,
      },
    }).catch(() => {});
  }
  function backToTray(event: MouseEvent) {
    if (!onBar(event)) return;
    void invoke("reset_mini_position").catch((e) => (error = String(e)));
  }
  // The mini window keeps its own glass curve (behavior.miniBlur),
  // adjustable on every theme including TauCeti; --mini-alpha stays for
  // miniInk and the .mini card backgrounds in app.css.
  $: blur = miniOpacity($settingsStore.behavior.miniBlur ?? 50);
  $: alpha = 1 - (blur / 100) * 0.48;
  $: if (typeof document !== "undefined") {
    document.documentElement.style.setProperty("--mini-alpha", String(alpha));
    document.documentElement.style.setProperty(
      "--surface-alpha",
      String(alpha),
    );
  }
  $: if (typeof document !== "undefined") {
    const theme = $themeStore;
    const ink = miniInk(
      paletteTokens(theme),
      themeIsDark(theme.colors),
      alpha * 100,
    );
    for (const [name, value] of Object.entries(ink))
      document.body.style.setProperty(`--${name}`, value);
  }
  let opacityOpen = false;
  /** The GPU the VRAM row belongs to: the one the window actually tracks. */
  $: selectedGpu = data
    ? (data.gpus.find((g) => g.id === gpuId) ?? null)
    : null;
  $: upUnits = [
    $t("uptime.unit.d"),
    $t("uptime.unit.h"),
    $t("uptime.unit.m"),
  ] as [string, string, string];
  async function pause() {
    try {
      await invoke("set_monitor_paused", { paused: !data?.paused });
      await read();
    } catch (e) {
      error = String(e);
    }
  }
  async function open(process?: ProcessIdentity) {
    try {
      await invoke("open_main_window", { process: process ?? null });
    } catch (e) {
      error = String(e);
    }
  }
  onMount(() => {
    document.documentElement.dataset.companion = "true";
    themeStore.init();
    void settingsStore.init();
    void (async () => {
      for (const [event, callback] of [
        [
          "companion-visibility",
          ({ payload }: { payload: boolean }) => {
            void visibility(payload);
          },
        ],
        [
          "monitor-control",
          () => {
            if (visible) void read();
          },
        ],
      ] as const) {
        const stop = await listen(event, callback);
        if (destroyed) stop();
        else listeners.push(stop);
      }
      pinned = await invoke<boolean>("get_companion_pinned").catch(() => false);
      const isVisible = await getCurrentWindow().isVisible();
      if (!destroyed) void visibility(isVisible);
    })();
  });
  onDestroy(() => {
    destroyed = true;
    clearTimeout(poll);
    clearInterval(ticker);
    listeners.forEach((stop) => stop());
  });
</script>

<svelte:window
  on:keydown={(event) => {
    if (event.key !== "Escape") return;
    if (detail) detail = null;
    else void invoke("hide_companion");
  }}
/>

<div class="mini-shell">
  <div class="mini" bind:this={panel} style={miniStyle()}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="mini-bar"
      class:movable={true}
      title={$t("mini.dragHint")}
      onmousedown={pressBar}
      onmousemove={moveBar}
      onmouseup={() => (press = null)}
      ondblclick={backToTray}
    >
      <!-- The title mirrors the overview: clicking it opens the system
           detail, the mini window's only entry to that drawer. -->
      <button
        type="button"
        class="mini-sys"
        aria-label={$t("mini.sysAria")}
        title={$t("mini.sysAria")}
        onmousedown={(e) => e.stopPropagation()}
        onclick={() => (detail = "system")}
      >
        <img src="/fob.svg" alt="" class="mini-logo" />
        <span class="mini-title">{$t("app.name")}</span>
      </button>
      <i
        class="mini-status-dot"
        class:paused={!!data?.paused}
        aria-hidden="true"
      ></i>
      <span class="mini-status"
        >{data?.paused
          ? $t("mini.paused")
          : stale
            ? $t("mini.lastReading", { s: age })
            : data
              ? $t("mini.live")
              : $t("mini.reading")}</span
      >
      <span class="flex-1"></span>
      <Popover.Root bind:open={opacityOpen}>
        <Popover.Trigger
          >{#snippet child({ props })}<Button
              {...props}
              variant="ghost"
              size="icon-sm"
              aria-label={$t("theme.backdropBlur")}
              title={$t("theme.backdropBlur")}><Blend /></Button
            >{/snippet}</Popover.Trigger
        >
        <Popover.Content align="end" class="w-auto p-3">
          <label for="mini-opacity-quick" class="mb-2 block text-xs font-medium"
            >{$t("theme.backdropBlur")}</label
          >
          <OpacitySlider id="mini-opacity-quick" key="miniBlur" fallback={50} />
        </Popover.Content>
      </Popover.Root>
      <Button
        variant={pinned ? "secondary" : "ghost"}
        size="icon-sm"
        class={pinned ? "pinned" : ""}
        aria-pressed={pinned}
        aria-label={pinned ? $t("mini.unpin") : $t("mini.pin")}
        title={pinned ? $t("mini.unpin") : $t("mini.pin")}
        onclick={togglePin}
        >{#if pinned}<Pin class="fill-current" />{:else}<PinOff />{/if}</Button
      >
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={data?.paused ? $t("mini.resume") : $t("mini.pause")}
        title={data?.paused ? $t("mini.resume") : $t("mini.pause")}
        onclick={pause}
        disabled={!data}
        >{#if data?.paused}<Play />{:else}<Pause />{/if}</Button
      >
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={$t("mini.openFull")}
        title={$t("mini.openFull")}
        onclick={() => open()}><Maximize2 /></Button
      >
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={$t("mini.quit")}
        title={$t("mini.quit")}
        onclick={() => invoke("quit_app")}><X /></Button
      >
    </div>
    <div class="mini-content">
      {#if error}<div role="alert" class="mini-error">
          {error}<Button variant="link" size="sm" onclick={read}
            >{$t("mini.retry")}</Button
          >
        </div>{/if}
      {#if data}
        <Dashboard
          compact
          expandable
          bind:detail
          onViewAll={openProcesses}
          onOpenProcess={openProcessRow}
          extra={data.extra}
          topCpu={data.top_cpu}
          topGpu={data.top_gpu}
          topMemory={data.top_memory}
          systemStats={data.stats}
          gpus={data.gpus}
          history={data.history}
          processes={data.processes}
          {selectedGpu}
          onSpace={() =>
            void invoke("open_main_window", {
              process: null,
              page: "space",
            }).catch(() => {})}
        />
      {:else}
        <p class="p-4 text-xs text-muted-foreground">
          {$t("mini.readingMachine")}
        </p>
      {/if}
    </div>
    {#if !detail}
      <div class="mini-foot">
        <button
          type="button"
          class="foot-up"
          title={$t("dash.system")}
          onclick={() => (detail = "system")}
        >
          <Clock class="size-3.5" aria-hidden="true" />
          {#if data}
            <span class="foot-up-time">
              <span>{Math.floor(data.stats.uptime / 86400)}{upUnits[0]}</span>
              <span
                >{Math.floor(data.stats.uptime / 3600) % 24}{upUnits[1]}</span
              >
              <span>{Math.floor(data.stats.uptime / 60) % 60}{upUnits[2]}</span>
            </span>
          {:else}
            <span class="muted">—</span>
          {/if}
        </button>
        <button type="button" class="foot-all" onclick={openProcesses}
          >{$t("mini.allProcs")}<ArrowUpRight
            class="size-3.5"
            aria-hidden="true"
          /></button
        >
      </div>
    {/if}
  </div>
</div>

<style>
  .mini-shell {
    height: 100vh;
  }
  .mini {
    height: 100vh;
    display: flex;
    flex-direction: column;
    background: var(--surface, var(--background));
    box-shadow:
      inset 0 1px 0 var(--glass-edge),
      inset 0 0 0 1px var(--glass-rim),
      inset 0 0 32px var(--glass-glow);
    box-sizing: border-box;
    overflow: hidden;
    animation: mini-in 225ms var(--ease-aurora);
  }
  @keyframes mini-in {
    from {
      transform: translateY(17px) scale(0.965);
    }
    to {
      transform: translateY(0) scale(1);
    }
  }
  .mini-bar {
    position: relative;
    display: flex;
    align-items: center;
    gap: 6px;
    height: var(--mini-header, 53px);
    padding: 0 var(--mini-gutter, 18px);
    border-bottom: 1px solid var(--border);
    flex: none;
  }
  .mini-logo {
    width: 21px;
    height: 21px;
    flex: none;
  }
  .mini-bar :global(button.mini-sys) {
    width: auto;
    height: auto;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: none;
    padding: 0;
    border-radius: 6px;
    color: inherit;
    cursor: pointer;
  }
  .mini-bar :global(button.mini-sys:hover) {
    color: var(--foreground);
  }
  .mini-bar :global(button) {
    width: 26px;
    height: 28px;
    border-radius: 7px;
  }
  .mini-bar :global(button svg) {
    width: 15px;
    height: 15px;
    stroke-width: 1.65;
  }
  :global([data-theme="TauCeti"]) .mini-bar::before {
    content: "";
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 3px;
    background: var(--fob-selected);
  }
  .mini-status-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--green);
    flex: none;
  }
  :global([data-theme="TauCeti"]) .mini-status-dot {
    border-radius: 1px;
  }
  .mini-status-dot.paused {
    background: var(--yellow);
  }
  .mini-content {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: color-mix(
        in oklab,
        var(--muted-foreground) 45%,
        transparent
      )
      transparent;
  }
  .mini-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: var(--mini-footer, 44px);
    padding: 0 var(--mini-gutter, 18px);
    border-top: 1px solid var(--border);
    background: color-mix(in srgb, var(--foreground) 3%, transparent);
    flex: none;
  }
  .foot-up {
    display: inline-flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
    border: 0;
    background: none;
    color: var(--muted-foreground);
    cursor: pointer;
    padding: 0;
    white-space: nowrap;
  }
  .foot-up-time {
    display: inline-flex;
    gap: 4px;
    font-size: 12px;
    color: var(--muted-foreground);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .foot-up:hover {
    color: var(--foreground);
  }
  .foot-up :global(.uptime) {
    color: var(--foreground);
  }
  .foot-all {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    border: 0;
    background: none;
    color: var(--fob-selected);
    font-size: 12px;
    font-weight: 560;
    cursor: pointer;
    padding: 0;
    white-space: nowrap;
  }
  .foot-all:hover {
    color: color-mix(in srgb, var(--fob-selected) 70%, var(--foreground));
  }
  .mini-bar.movable {
    cursor: move;
  }
  .mini-title {
    font-family: "Manrope", "Inter", sans-serif;
    font-size: 17px;
    font-weight: 680;
    letter-spacing: -0.04em;
  }
  .mini-status {
    font-size: 11px;
    color: var(--muted-foreground);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .mini-bar :global(.pinned) {
    color: var(--primary);
    background: color-mix(in oklab, var(--primary) 18%, transparent);
  }
  .mini-error {
    font-size: 12px;
    color: var(--destructive);
    margin-bottom: 6px;
  }
</style>
