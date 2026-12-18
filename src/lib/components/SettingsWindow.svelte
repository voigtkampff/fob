<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { emit, listen } from "@tauri-apps/api/event";
  import { settingsStore, settingsStatus } from "$lib/stores/settings";
  import { REFRESH_RATE_OPTIONS } from "$lib/constants";
  import ThemeGallery from "./ThemeGallery.svelte";
  import HotkeyField from "./HotkeyField.svelte";
  import OpacitySlider from "./OpacitySlider.svelte";
  import SensorSetup from "./dashboard/SensorSetup.svelte";
  import { sensorSetup } from "$lib/stores/sensorSetup";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Checkbox } from "$lib/components/ui/checkbox/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as NativeSelect from "$lib/components/ui/native-select/index.js";
  import * as ToggleGroup from "$lib/components/ui/toggle-group/index.js";
  import * as Tooltip from "$lib/components/ui/tooltip/index.js";
  import {
    Settings2,
    Palette,
    GripVertical,
    ChevronDown,
    ChartSpline,
    Gauge,
    Plug,
    Thermometer,
    Zap,
    Clock,
    TrendingDown,
    Minus,
    X,
  } from "@lucide/svelte";
  import TauCetiMark from "./TauCetiMark.svelte";
  import {
    overlaySettings,
    OVERLAY_PRESET_IDS,
    overlayPresetProfile,
    overlayPresetPatch,
    saveOverlayPreset,
    applyOverlayPreset,
    FIELD_TIPS,
    settingsBlocks,
    toggleBlockVisibility,
    toggleMetric,
    chartsPatch,
    toggleChart,
    overlayThemeOptions,
    overlayTheme,
    OPACITY_FLOOR,
    DEFAULT_OPACITY,
    type MetricId,
  } from "$lib/utils/overlay.js";
  import { dragReorder } from "$lib/utils/drag-reorder.js";
  import { moveNextTo, previewOrder } from "$lib/utils/layout-order.js";
  import { themes } from "$lib/definitions/themes";
  import { themeStore } from "$lib/stores/theme";
  import ThemeDots from "./ThemeDots.svelte";
  const FIELD_ICONS = /** @type {Record<string, typeof Gauge>} */ {
    cpu: Gauge,
    gpu: Gauge,
    cpuPower: Plug,
    power: Plug,
    cpuTemp: Thermometer,
    gpuTemp: Thermometer,
    cpuVoltage: Zap,
    cpuClock: Clock,
    ram: Gauge,
    vram: Gauge,
    disk: Gauge,
    net: Gauge,
    gameFps: Gauge,
    gameLow1: TrendingDown,
    gameFrameTime: Clock,
    gameInputLatency: Zap,
  };
  import * as DropdownMenu from "$lib/components/ui/dropdown-menu/index.js";
  import { t } from "$lib/i18n";
  let pane = "general";
  let runtimeError = "";
  let dragged = false;
  const readDragged = () =>
    invoke<boolean>("get_mini_position_saved")
      .then((v) => (dragged = v))
      .catch(() => {});
  async function backToTray() {
    await invoke("reset_mini_position").catch(() => {});
    await readDragged();
  }
  $: rate = $settingsStore.behavior.refreshRate;
  $: options = REFRESH_RATE_OPTIONS.some((o) => o.value === rate)
    ? REFRESH_RATE_OPTIONS
    : [{ value: rate, label: `${rate / 1000}s` }, ...REFRESH_RATE_OPTIONS];
  function select(value: string) {
    if (!["general", "appearance"].includes(value)) return;
    pane = value;
    try {
      localStorage.setItem("settings-pane", value);
    } catch {}
  }
  function save(
    key:
      | "refreshRate"
      | "menuBarEnabled"
      | "keepRunning"
      | "startInTray"
      | "launchAtLogin"
      | "language",
    value: number | boolean | string,
  ) {
    settingsStore.updateConfig({
      behavior: { ...$settingsStore.behavior, [key]: value },
    });
  }
  $: overlay = overlaySettings($settingsStore.behavior);
  $: overlayOwn = overlayTheme(overlay.theme, null, themes);
  $: overlayShown = overlayOwn ?? $themeStore;
  let move: { id: string; target: string; after: boolean } | null = null;
  /** @type {Record<string, { id: string, target: string, after: boolean } | null>} */
  let fieldMoves = {};
  $: shownBlocks = previewOrder(overlay.order, move);
  $: blockRows = settingsBlocks(
    overlay.metrics,
    shownBlocks,
    overlay.charts,
    overlay.fieldOrder,
    fieldMoves,
    overlay.blocks,
  );
  function saveOverlay(patch: Record<string, unknown>) {
    settingsStore.updateConfig(
      {
        behavior: saveOverlayPreset(
          $settingsStore.behavior,
          overlay.preset,
          patch,
        ) as typeof $settingsStore.behavior,
      },
      { overlayEditFor: overlay.preset },
    );
  }

  /** Apply a preset: saved profile if customised, factory otherwise. */
  function applyPreset(id: string) {
    settingsStore.updateConfig(
      {
        behavior: applyOverlayPreset(
          $settingsStore.behavior,
          id,
        ) as typeof $settingsStore.behavior,
      },
      { preset: id },
    );
  }

  /** Restore the active preset to factory defaults (only that preset). */
  function resetPreset() {
    const id = overlay.preset;
    settingsStore.updateConfig(
      {
        behavior: {
          ...(saveOverlayPreset($settingsStore.behavior, id, {
            ...overlayPresetPatch(id, overlayPresetProfile(id)),
          }) as typeof $settingsStore.behavior),
        },
      },
      { overlayEditFor: id },
    );
  }
  /** Height slider fill for the range track. */
  $: heightFill = `${((overlay.height - 28) / (56 - 28)) * 100}%`;
  const setMetrics = (metrics: MetricId[]) =>
    saveOverlay({ overlayMetrics: metrics });
  function setBlockVisible(
    block: {
      id: string;
      single: boolean;
      field: MetricId | null;
      rows: { id: MetricId }[];
    },
    on: boolean,
  ) {
    const patch: Record<string, unknown> = {
      overlayBlocks: toggleBlockVisibility(overlay.blocks, block.id, on),
    };
    if (on && block.single && block.field)
      patch.overlayMetrics = toggleMetric(overlay.metrics, block.field, true);
    // A multi-field block switched on with no sub-item on shows nothing;
    // light all of its fields so the block has everything to draw. Every
    // multi-field block's rows are its default sub-items.
    if (on && !block.single && block.rows.length) {
      const ids = block.rows.map((row) => row.id);
      if (!ids.some((id) => overlay.metrics.includes(id)))
        patch.overlayMetrics = [...overlay.metrics, ...ids];
    }
    saveOverlay(patch);
  }
  function fieldTitle(row: { id: MetricId; label: string }) {
    return $t(FIELD_TIPS[row.id] ?? row.label);
  }
  function chartTitle() {
    return $t("overlay.child.chart");
  }
  onMount(() => {
    let disposed = false;
    const stops: (() => void)[] = [];
    void (async () => {
      const stopPane = await listen<string>("settings-pane", ({ payload }) =>
        select(payload),
      );
      const stopError = await listen<string>(
        "preferences-runtime-error",
        ({ payload }) => {
          runtimeError = payload;
        },
      );
      if (disposed) {
        stopPane();
        stopError();
        return;
      }
      stops.push(stopPane, stopError);
      select(
        (await invoke<string>("settings_pane")) ||
          localStorage.getItem("settings-pane") ||
          "general",
      );
      await settingsStore.init();
      await readDragged();
      await emit("preferences-runtime-status-request");
    })();
    return () => {
      disposed = true;
      stops.forEach((stop) => stop());
    };
  });
</script>

<svelte:window onfocus={readDragged} />

<div class="settings-window">
  <i class="grain" aria-hidden="true"></i>
  <header class="settings-bar" data-tauri-drag-region>
    <span class="sbar-brand">
      <img src="/fob.svg" alt="" class="sbar-logo" />
      <span class="sbar-title">{$t("settings.title")}</span>
      <TauCetiMark />
    </span>
    <nav class="sbar-tabs" aria-label={$t("settings.section")}>
      <button
        type="button"
        class="tab"
        class:active={pane === "general"}
        aria-pressed={pane === "general"}
        onclick={() => select("general")}
        ><Settings2 />{$t("settings.general")}</button
      >
      <button
        type="button"
        class="tab"
        class:active={pane === "appearance"}
        aria-pressed={pane === "appearance"}
        onclick={() => select("appearance")}
        ><Palette />{$t("settings.appearance")}</button
      >
    </nav>
    <span class="sbar-drag" data-tauri-drag-region></span>
    <span class="sbar-btns">
      <button
        type="button"
        class="winbtn"
        aria-label={$t("title.minimize")}
        title={$t("title.minimize")}
        onclick={() => void getCurrentWindow().minimize()}><Minus /></button
      >
      <button
        type="button"
        class="winbtn win-close"
        aria-label={$t("title.close")}
        title={$t("title.close")}
        onclick={() => void getCurrentWindow().close()}><X /></button
      >
    </span>
  </header>
  <div class="min-h-0 flex-1 overflow-y-auto p-6">
    {#if pane === "general"}
      <h1 class="text-lg font-semibold tracking-tight">
        {$t("settings.general")}
      </h1>
      <p class="mt-1 mb-5 text-sm text-muted-foreground">
        {$t("settings.generalLead")}
      </p>
      <fieldset disabled={!$settingsStatus.ready} class="space-y-5">
        <Card.Root size="sm"
          ><Card.Header
            ><Card.Title>{$t("settings.monitoring")}</Card.Title></Card.Header
          ><Card.Content>
            <div class="flex items-center justify-between gap-6">
              <div>
                <Label for="refresh-interval">{$t("settings.refresh")}</Label>
                <p class="mt-1 text-xs leading-relaxed text-muted-foreground">
                  {$t("settings.refreshNote")}
                </p>
              </div>
              <NativeSelect.Root
                id="refresh-interval"
                class="w-28"
                value={rate}
                onchange={(event) =>
                  save("refreshRate", Number(event.currentTarget.value))}
              >
                {#each options as option}<option value={option.value}
                    >{option.label}</option
                  >{/each}
              </NativeSelect.Root>
            </div>
            <p class="mt-1 text-xs text-muted-foreground">
              {$t("settings.refreshMore")}
            </p>
          </Card.Content></Card.Root
        >
        {#if $sensorSetup?.supported !== false}
          <Card.Root size="sm">
            <Card.Header
              ><Card.Title>{$t("helper.title")}</Card.Title></Card.Header
            >
            <Card.Content
              ><SensorSetup status={$sensorSetup} details /></Card.Content
            >
          </Card.Root>
        {/if}
        <Card.Root size="sm"
          ><Card.Header
            ><Card.Title>{$t("settings.language")}</Card.Title></Card.Header
          ><Card.Content>
            <div class="flex items-center justify-between gap-6">
              <div>
                <Label for="language">{$t("settings.languageLabel")}</Label>
                <p class="mt-1 text-xs leading-relaxed text-muted-foreground">
                  {$t("settings.languageNote")}
                </p>
              </div>
              <NativeSelect.Root
                id="language"
                class="w-44"
                value={$settingsStore.behavior.language ?? "auto"}
                onchange={(event) =>
                  save("language", event.currentTarget.value)}
              >
                {#each ["auto", "en", "zh"] as option}<option value={option}
                    >{$t(`lang.${option}`)}</option
                  >{/each}
              </NativeSelect.Root>
            </div>
          </Card.Content></Card.Root
        >
        <Card.Root size="sm"
          ><Card.Header
            ><Card.Title>{$t("settings.startup")}</Card.Title></Card.Header
          ><Card.Content>
            <div class="flex items-start gap-3">
              <Checkbox
                id="launch-at-login"
                class="mt-0.5"
                checked={$settingsStore.behavior.launchAtLogin ?? false}
                onCheckedChange={(value) => save("launchAtLogin", value)}
              />
              <div>
                <Label for="launch-at-login"
                  >{$t("settings.launchAtLogin")}</Label
                >
                <p class="mt-1 text-xs leading-relaxed text-muted-foreground">
                  {$t("settings.launchAtLoginNote")}
                </p>
              </div>
            </div>
          </Card.Content></Card.Root
        >
        <Card.Root size="sm"
          ><Card.Header
            ><Card.Title>{$t("settings.tray")}</Card.Title></Card.Header
          ><Card.Content class="gap-5">
            <div class="flex items-start gap-3">
              <Checkbox
                id="show-menu-icon"
                class="mt-0.5"
                checked={$settingsStore.behavior.menuBarEnabled}
                onCheckedChange={(value) => save("menuBarEnabled", value)}
              />
              <div>
                <Label for="show-menu-icon">{$t("settings.showTray")}</Label>
                <p class="mt-1 text-xs leading-relaxed text-muted-foreground">
                  {$t("settings.showTrayNote")}
                </p>
              </div>
            </div>
            <div class="flex items-start gap-3">
              <Checkbox
                id="start-in-tray"
                class="mt-0.5"
                disabled={!$settingsStore.behavior.menuBarEnabled}
                checked={$settingsStore.behavior.startInTray}
                onCheckedChange={(value) => save("startInTray", value)}
              />
              <div>
                <Label for="start-in-tray">{$t("settings.startInTray")}</Label>
                <p class="mt-1 text-xs leading-relaxed text-muted-foreground">
                  {$t("settings.startInTrayNote")}
                </p>
              </div>
            </div>
            <div class="flex items-start justify-between gap-6">
              <div>
                <Label for="mini-opacity">{$t("settings.miniOpacity")}</Label>
                <p
                  id="mini-opacity-note"
                  class="mt-1 text-xs leading-relaxed text-muted-foreground"
                >
                  {$t("settings.miniOpacityNote")}
                </p>
              </div>
              <div class="shrink-0 pt-1">
                <OpacitySlider
                  id="mini-opacity"
                  key="miniBlur"
                  fallback={50}
                  describedby="mini-opacity-note"
                />
              </div>
            </div>
            <div class="flex items-start justify-between gap-6">
              <div>
                <p class="text-sm leading-none font-medium">
                  {$t("settings.miniPosition")}
                </p>
                <p class="mt-1 text-xs leading-relaxed text-muted-foreground">
                  {$t("settings.miniPositionNote")}
                </p>
              </div>
              <Button
                variant="outline"
                size="sm"
                class="shrink-0"
                disabled={!dragged}
                onclick={backToTray}>{$t("settings.resetPosition")}</Button
              >
            </div>
            <p class="text-xs leading-relaxed text-muted-foreground">
              {$t("settings.closeNote")}
            </p>
          </Card.Content></Card.Root
        >
        <Card.Root size="sm"
          ><Card.Header
            ><Card.Title>{$t("settings.overlay")}</Card.Title></Card.Header
          ><Card.Content class="gap-5">
            <div
              class="flex items-center justify-between gap-4 rounded-[10px] border border-border/80 bg-foreground/[0.03] px-3.5 py-3"
            >
              <div class="flex items-start gap-2.5">
                <Checkbox
                  id="overlay-enabled"
                  class="mt-0.5"
                  checked={overlay.enabled}
                  onCheckedChange={(value) =>
                    saveOverlay({ overlayEnabled: value })}
                />
                <div>
                  <Label for="overlay-enabled"
                    >{$t("settings.overlayEnable")}</Label
                  >
                  <p
                    class="mt-0.5 text-xs leading-relaxed text-muted-foreground"
                  >
                    {$t("settings.overlayEnableNote")}
                  </p>
                </div>
              </div>
              <span
                class="flex shrink-0 items-center gap-2 rounded-[8px] border border-border/70 px-2.5 py-1.5"
                title={$t("settings.overlayLockNote")}
              >
                <Checkbox
                  id="overlay-locked"
                  checked={overlay.locked}
                  onCheckedChange={(value) =>
                    saveOverlay({ overlayLocked: value })}
                />
                <Label for="overlay-locked" class="text-xs font-medium"
                  >{$t("settings.overlayLock")}</Label
                >
              </span>
            </div>
            <div class="flex items-start gap-2.5 px-3.5 py-1">
              <Checkbox
                id="overlay-auto-gaming"
                class="mt-0.5"
                aria-describedby="overlay-auto-gaming-note"
                checked={$settingsStore.behavior.overlayAutoGaming === true}
                onCheckedChange={(value) =>
                  saveOverlay({ overlayAutoGaming: value })}
              />
              <div>
                <Label for="overlay-auto-gaming"
                  >{$t("settings.overlayAutoGaming")}</Label
                >
                <p
                  id="overlay-auto-gaming-note"
                  class="mt-0.5 text-xs leading-relaxed text-muted-foreground"
                >
                  {$t("settings.overlayAutoGamingNote")}
                </p>
              </div>
            </div>
            <div class="flex flex-wrap items-center gap-2">
              <span class="text-xs text-muted-foreground"
                >{$t("settings.overlayPreset")}</span
              >
              {#each OVERLAY_PRESET_IDS as id (id)}
                <Button
                  variant="outline"
                  size="sm"
                  class={overlay.preset === id ? "preset-active" : ""}
                  onclick={() => applyPreset(id)}
                  >{$t(`settings.overlayPreset.${id}`)}</Button
                >
              {/each}
              <Button
                variant="ghost"
                size="sm"
                class="ml-auto h-8 px-2 text-xs text-muted-foreground"
                onclick={resetPreset}
                >{$t("settings.overlayPresetReset")}</Button
              >
            </div>
            <div
              class="divide-y divide-border/50 overflow-hidden rounded-[10px] border border-border/70 bg-foreground/[0.02]"
            >
              <div
                class="flex items-center justify-between gap-4 px-3.5 py-2.5"
              >
                <div class="min-w-0">
                  <Label for="overlay-theme"
                    >{$t("settings.overlayTheme")}</Label
                  >
                  <p
                    id="overlay-theme-note"
                    class="mt-0.5 text-xs leading-relaxed text-muted-foreground"
                  >
                    {$t("settings.overlayThemeNote")}
                  </p>
                </div>
                <DropdownMenu.Root>
                  <DropdownMenu.Trigger>
                    {#snippet child({ props })}<button
                        {...props}
                        id="overlay-theme"
                        type="button"
                        aria-describedby="overlay-theme-note"
                        class="flex h-8 w-[216px] shrink-0 items-center gap-2 rounded-md border border-input bg-transparent px-2.5 text-sm"
                        ><ThemeDots theme={overlayShown} /><span
                          class="flex-1 truncate text-left"
                          >{overlayOwn?.label ??
                            $t("settings.overlayTheme.follow")}</span
                        ><ChevronDown
                          class="size-4 text-muted-foreground"
                        /></button
                      >{/snippet}
                  </DropdownMenu.Trigger>
                  <DropdownMenu.Content
                    align="end"
                    class="max-h-80 w-56 overflow-y-auto"
                  >
                    <DropdownMenu.RadioGroup
                      value={overlayOwn?.name ?? ""}
                      onValueChange={(value) =>
                        saveOverlay({ overlayTheme: value })}
                    >
                      <DropdownMenu.RadioItem value="" closeOnSelect
                        ><ThemeDots theme={$themeStore} />{$t(
                          "settings.overlayTheme.follow",
                        )}</DropdownMenu.RadioItem
                      >
                      <DropdownMenu.Separator />
                      {#each overlayThemeOptions(themes) as option (option.value)}<DropdownMenu.RadioItem
                          value={option.value}
                          closeOnSelect
                          ><ThemeDots
                            theme={themes[option.value]}
                          />{option.label}</DropdownMenu.RadioItem
                        >{/each}
                    </DropdownMenu.RadioGroup>
                  </DropdownMenu.Content>
                </DropdownMenu.Root>
              </div>
              <div
                class="flex items-center justify-between gap-4 px-3.5 py-2.5"
              >
                <span class="text-sm font-medium"
                  >{$t("settings.overlayDensity")}</span
                >
                <ToggleGroup.Root
                  type="single"
                  value={overlay.density}
                  variant="outline"
                  size="sm"
                  class="shrink-0"
                  aria-label={$t("settings.overlayDensity")}
                  onValueChange={(value) => {
                    if (value === "normal" || value === "compact")
                      saveOverlay({ overlayDensity: value });
                  }}
                >
                  <ToggleGroup.Item value="normal"
                    >{$t("settings.densityNormal")}</ToggleGroup.Item
                  ><ToggleGroup.Item value="compact"
                    >{$t("settings.densityCompact")}</ToggleGroup.Item
                  >
                </ToggleGroup.Root>
              </div>
              <div
                class="flex items-center justify-between gap-4 px-3.5 py-2.5"
              >
                <span class="text-sm font-medium"
                  >{$t("settings.overlayHeight")}</span
                >
                <div class="flex shrink-0 items-center gap-[10px]">
                  <input
                    type="range"
                    class="height-range cursor-pointer"
                    style:--fill={heightFill}
                    min="28"
                    max="56"
                    step="1"
                    value={overlay.height}
                    aria-label={$t("settings.overlayHeight")}
                    oninput={(e) =>
                      saveOverlay({
                        overlayHeight: Number(e.currentTarget.value),
                      })}
                  />
                  <span class="height-val"
                    >{$t("settings.overlayHeightPx", {
                      v: overlay.height,
                    })}</span
                  >
                </div>
              </div>
              <div
                class="flex items-center justify-between gap-4 px-3.5 py-2.5"
              >
                <div class="min-w-0">
                  <Label for="overlay-opacity"
                    >{$t("settings.overlayOpacity")}</Label
                  >
                  <p
                    id="overlay-opacity-note"
                    class="mt-0.5 text-xs leading-relaxed text-muted-foreground"
                  >
                    {$t("settings.overlayOpacityNote")}
                  </p>
                </div>
                <div class="shrink-0">
                  <OpacitySlider
                    id="overlay-opacity"
                    key="overlayOpacity"
                    fallback={DEFAULT_OPACITY}
                    min={OPACITY_FLOOR}
                    describedby="overlay-opacity-note"
                    onchange={(v) => saveOverlay({ overlayOpacity: v })}
                  />
                </div>
              </div>
            </div>
            <div>
              <p class="text-sm leading-none font-medium">
                {$t("settings.overlayMetrics")}
              </p>
              <p
                class="mt-1 mb-2 text-xs leading-relaxed text-muted-foreground"
              >
                {$t("settings.overlayMetricsNote")}
              </p>
              <Tooltip.Provider delayDuration={150} skipDelayDuration={500}>
                <ul
                  class="overlay-metrics"
                  use:dragReorder={{
                    ids: shownBlocks,
                    handle: ".grip",
                    vertical: true,
                    stacked: true,
                    clampToNode: true,
                    portal: true,
                    onMove: (id, target, after) =>
                      saveOverlay({
                        overlayOrder: moveNextTo(
                          overlay.order,
                          id,
                          target,
                          after,
                        ),
                      }),
                    onPreview: (next) => (move = next),
                  }}
                >
                  {#each blockRows as block (block.id)}
                    {@const name = $t(block.label)}
                    <li class="block" class:off={!block.on}>
                      <div class="block-head">
                        <span
                          class="grip"
                          title={$t("settings.overlayDrag")}
                          aria-hidden="true"
                          ><GripVertical class="size-3.5" /></span
                        >
                        <Checkbox
                          id={`overlay-b-${block.id}`}
                          checked={block.on}
                          onCheckedChange={(value) =>
                            setBlockVisible(block, value)}
                        />
                        <Label for={`overlay-b-${block.id}`} class="flex-1"
                          >{name}</Label
                        >
                        {#if block.single}
                          <Tooltip.Root>
                            <Tooltip.Trigger>
                              {#snippet child({ props })}
                                <button
                                  {...props}
                                  type="button"
                                  class="icon-toggle"
                                  class:on={block.charted}
                                  class:blocked={!block.chartable || !block.on}
                                  aria-disabled={!block.chartable || !block.on}
                                  aria-pressed={block.charted}
                                  aria-label={chartTitle()}
                                  onclick={() => {
                                    if (
                                      !block.chartable ||
                                      !block.on ||
                                      !block.field
                                    )
                                      return;
                                    saveOverlay(
                                      chartsPatch(
                                        toggleChart(
                                          overlay.charts,
                                          block.field,
                                          !block.charted,
                                        ),
                                      ),
                                    );
                                  }}><ChartSpline class="size-3.5" /></button
                                >
                              {/snippet}
                            </Tooltip.Trigger>
                            <Tooltip.Content side="top" sideOffset={4}
                              >{chartTitle()}</Tooltip.Content
                            >
                          </Tooltip.Root>
                        {/if}
                        {#if !block.single}
                          <div class="field-icons">
                            <div
                              class="field-slots"
                              use:dragReorder={{
                                ids: block.on
                                  ? block.rows.map((row) => row.id)
                                  : [],
                                handle: ".icon-toggle",
                                clampToClosest: ".overlay-metrics",
                                portal: true,
                                rejectOutside: true,
                                onMove: (id, target, after) =>
                                  saveOverlay({
                                    overlayFieldOrder: {
                                      ...overlay.fieldOrder,
                                      [block.id]: moveNextTo(
                                        overlay.fieldOrder[block.id],
                                        id,
                                        target,
                                        after,
                                      ),
                                    },
                                  }),
                                onPreview: (next) =>
                                  (fieldMoves = {
                                    ...fieldMoves,
                                    [block.id]: next,
                                  }),
                              }}
                            >
                              {#each block.rows as row (row.id)}
                                {@const Icon = FIELD_ICONS[row.id] ?? Gauge}
                                <Tooltip.Root>
                                  <Tooltip.Trigger>
                                    {#snippet child({ props })}
                                      <button
                                        {...props}
                                        type="button"
                                        class="icon-toggle"
                                        class:on={row.on}
                                        class:blocked={!block.on}
                                        aria-disabled={!block.on}
                                        aria-pressed={row.on}
                                        aria-label={fieldTitle(row)}
                                        onclick={() => {
                                          if (!block.on) return;
                                          setMetrics(
                                            toggleMetric(
                                              overlay.metrics,
                                              row.id,
                                              !row.on,
                                            ),
                                          );
                                        }}><Icon class="size-3.5" /></button
                                      >
                                    {/snippet}
                                  </Tooltip.Trigger>
                                  <Tooltip.Content side="top" sideOffset={4}
                                    >{fieldTitle(row)}</Tooltip.Content
                                  >
                                </Tooltip.Root>
                              {/each}
                            </div>
                            <Tooltip.Root>
                              <Tooltip.Trigger>
                                {#snippet child({ props })}
                                  <button
                                    {...props}
                                    type="button"
                                    class="icon-toggle"
                                    class:on={block.charted}
                                    class:blocked={!block.on ||
                                      !block.chartable}
                                    aria-disabled={!block.on ||
                                      !block.chartable}
                                    aria-pressed={block.charted}
                                    aria-label={chartTitle()}
                                    onclick={() => {
                                      if (
                                        !block.on ||
                                        !block.chartable ||
                                        !block.chartField
                                      )
                                        return;
                                      saveOverlay(
                                        chartsPatch(
                                          toggleChart(
                                            overlay.charts,
                                            block.chartField,
                                            !block.charted,
                                          ),
                                        ),
                                      );
                                    }}><ChartSpline class="size-3.5" /></button
                                  >
                                {/snippet}
                              </Tooltip.Trigger>
                              <Tooltip.Content side="top" sideOffset={4}
                                >{chartTitle()}</Tooltip.Content
                              >
                            </Tooltip.Root>
                          </div>
                        {/if}
                      </div>
                    </li>
                  {/each}
                </ul>
              </Tooltip.Provider>
            </div>
          </Card.Content></Card.Root
        >
        <Card.Root size="sm"
          ><Card.Header
            ><Card.Title>{$t("hotkey.title")}</Card.Title></Card.Header
          ><Card.Content>
            <div class="flex items-start justify-between gap-6">
              <div>
                <Label for="mini-hotkey">{$t("hotkey.label")}</Label>
                <p
                  id="mini-hotkey-note"
                  class="mt-1 text-xs leading-relaxed text-muted-foreground"
                >
                  {$t("hotkey.note")}
                </p>
              </div>
              <div class="shrink-0"><HotkeyField /></div>
            </div>
            <div class="mt-4 flex items-start justify-between gap-6">
              <div>
                <Label for="overlay-hotkey">{$t("hotkey.overlayLabel")}</Label>
                <p
                  id="overlay-hotkey-note"
                  class="mt-1 text-xs leading-relaxed text-muted-foreground"
                >
                  {$t("hotkey.overlayNote")}
                </p>
              </div>
              <div class="shrink-0">
                <HotkeyField
                  target="overlay"
                  id="overlay-hotkey"
                  describedby="overlay-hotkey-note"
                  label={$t("hotkey.overlayAria")}
                />
              </div>
            </div>
            <div class="mt-4 flex items-start justify-between gap-6">
              <div>
                <Label for="main-hotkey">{$t("hotkey.mainLabel")}</Label>
                <p
                  id="main-hotkey-note"
                  class="mt-1 text-xs leading-relaxed text-muted-foreground"
                >
                  {$t("hotkey.mainNote")}
                </p>
              </div>
              <div class="shrink-0">
                <HotkeyField
                  target="main"
                  id="main-hotkey"
                  describedby="main-hotkey-note"
                  label={$t("hotkey.mainAria")}
                />
              </div>
            </div>
          </Card.Content></Card.Root
        >
      </fieldset>
    {:else}
      <h1 class="text-lg font-semibold tracking-tight">
        {$t("settings.appearance")}
      </h1>
      <p class="mt-1 mb-5 text-sm text-muted-foreground">
        {$t("settings.appearanceLead")}
      </p>
      <ThemeGallery embedded />
    {/if}
  </div>
  <footer class="shrink-0 border-t border-border px-6 py-3">
    {#if $settingsStatus.error || runtimeError}
      <div
        role="alert"
        class="flex items-center justify-between gap-3 text-xs text-destructive"
      >
        <span>{$settingsStatus.error || runtimeError}</span><Button
          variant="outline"
          size="sm"
          onclick={() => {
            void settingsStore.retry();
            void emit("preferences-runtime-retry");
          }}>{$t("settings.retry")}</Button
        >
      </div>
    {:else}<p role="status" class="text-xs text-muted-foreground">
        {!$settingsStatus.ready
          ? $t("settings.loading")
          : $settingsStatus.saving
            ? $t("settings.saving")
            : $t("settings.saved")}
      </p>{/if}
  </footer>
</div>

<style>
  /* Frameless Aurora shell: same rounded glass surface as the main window,
     the native DWM backdrop blurs the desktop behind it. */
  .settings-window {
    position: relative;
    height: 100vh;
    display: flex;
    flex-direction: column;
    border-radius: var(--surface-radius, 8px);
    background: var(--surface, var(--background));
    box-shadow: var(--surface-shadow, none);
    overflow: hidden;
  }
  .settings-bar {
    display: flex;
    align-items: center;
    gap: 14px;
    height: 64px;
    padding: 0 16px;
    flex: none;
    border-bottom: 1px solid var(--border);
    background: transparent;
  }
  .sbar-brand {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    flex: none;
  }
  .sbar-logo {
    width: 22px;
    height: 22px;
  }
  .sbar-title {
    font-family: "Manrope", "Inter", sans-serif;
    font-size: 15px;
    font-weight: 700;
    letter-spacing: -0.02em;
    white-space: nowrap;
  }
  .sbar-tabs {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }
  .tab {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 32px;
    padding: 0 12px;
    border: 0;
    border-radius: 8px;
    font-size: 13px;
    font-weight: 560;
    color: var(--muted-foreground);
    background: none;
    cursor: pointer;
  }
  .tab:hover {
    color: var(--foreground);
    background: color-mix(in oklab, var(--foreground) 6%, transparent);
  }
  .tab.active {
    background: var(--secondary);
    color: var(--foreground);
  }
  .tab :global(svg) {
    width: 15px;
    height: 15px;
  }
  :global([data-theme="TauCeti"]) .tab {
    border-radius: 4px;
    text-transform: uppercase;
    font-size: 12px;
    letter-spacing: 0.04em;
  }
  :global([data-theme="TauCeti"]) .tab.active {
    background: var(--fob-selected);
    color: #101217;
    font-weight: 730;
    clip-path: polygon(
      0 0,
      100% 0,
      100% calc(100% - 7px),
      calc(100% - 7px) 100%,
      0 100%
    );
  }
  .sbar-drag {
    flex: 1;
    height: 100%;
    min-width: 8px;
  }
  .sbar-btns {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }
  .winbtn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 8px;
    border: 0;
    background: none;
    color: var(--muted-foreground);
    cursor: pointer;
    transition:
      background 120ms,
      color 120ms;
  }
  .winbtn:hover {
    background: color-mix(in srgb, var(--foreground) 6%, transparent);
    color: var(--foreground);
  }
  .win-close:hover {
    background: var(--destructive);
    color: var(--destructive-foreground);
  }
  /* Active preset chip: the same glass-selected tint the view switcher uses. */
  .preset-active {
    background: color-mix(
      in srgb,
      var(--fob-selected) 16%,
      transparent
    ) !important;
    border-color: color-mix(
      in srgb,
      var(--fob-selected) 45%,
      transparent
    ) !important;
  }
  :global(html[data-theme="TauCeti"]) .preset-active {
    background: var(--fob-selected) !important;
    color: #101217;
  }
  /* Same Aurora glass language as OpacitySlider: 4 px gradient track, white
     core with a theme ring, hover/active halo, terminal square on TauCeti. */
  .height-range {
    appearance: none;
    /* Same 156px track as OpacitySlider so the two sliders align. */
    width: 156px;
    height: 14px;
    background: transparent;
  }
  .height-range::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 999px;
    background: linear-gradient(
      to right,
      color-mix(in srgb, var(--fob-selected, var(--primary)) 78%, transparent)
        0%,
      var(--fob-selected, var(--primary)) var(--fill),
      color-mix(in srgb, var(--foreground) 13%, transparent) var(--fill)
    );
    box-shadow: inset 0 0 0 1px
      color-mix(in srgb, var(--foreground) 6%, transparent);
  }
  :global(html.light) .height-range::-webkit-slider-runnable-track {
    background: linear-gradient(
      to right,
      color-mix(in srgb, var(--fob-selected, var(--primary)) 78%, transparent)
        0%,
      var(--fob-selected, var(--primary)) var(--fill),
      color-mix(in srgb, var(--foreground) 17%, transparent) var(--fill)
    );
  }
  :global([data-theme="TauCeti"]) .height-range::-webkit-slider-runnable-track {
    border-radius: 2px;
  }
  .height-range::-webkit-slider-thumb {
    appearance: none;
    width: 14px;
    height: 14px;
    margin-top: -5px;
    border-radius: 50%;
    background: color-mix(
      in srgb,
      #ffffff 94%,
      var(--fob-selected, var(--primary))
    );
    border: 2px solid var(--fob-selected, var(--primary));
    box-shadow:
      0 1px 4px rgb(0 0 0 / 0.35),
      0 0 0 1px
        color-mix(in srgb, var(--fob-selected, var(--primary)) 22%, transparent);
    transition:
      transform 140ms var(--ease-aurora, ease),
      box-shadow 140ms var(--ease-aurora, ease);
  }
  .height-range:hover::-webkit-slider-thumb {
    transform: scale(1.12);
    box-shadow:
      0 0 0 4px
        color-mix(in srgb, var(--fob-selected, var(--primary)) 22%, transparent),
      0 2px 6px rgb(0 0 0 / 0.38);
  }
  .height-range:active::-webkit-slider-thumb {
    transform: scale(1.04);
    box-shadow:
      0 0 0 5px
        color-mix(in srgb, var(--fob-selected, var(--primary)) 32%, transparent),
      0 1px 4px rgb(0 0 0 / 0.35);
  }
  .height-range:focus-visible {
    outline: none;
  }
  .height-range:focus-visible::-webkit-slider-thumb {
    box-shadow:
      0 0 0 4px
        color-mix(in srgb, var(--fob-selected, var(--primary)) 36%, transparent),
      0 1px 4px rgb(0 0 0 / 0.35);
  }
  :global([data-theme="TauCeti"]) .height-range::-webkit-slider-thumb {
    width: 12px;
    height: 12px;
    margin-top: -4px;
    border-radius: 3px;
    background: var(--fob-selected, #c9e018);
    border: 1px solid #101217;
  }
  .height-range::-moz-range-track {
    height: 4px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--foreground) 13%, transparent);
    box-shadow: inset 0 0 0 1px
      color-mix(in srgb, var(--foreground) 6%, transparent);
  }
  :global(html.light) .height-range::-moz-range-track {
    background: color-mix(in srgb, var(--foreground) 17%, transparent);
  }
  :global([data-theme="TauCeti"]) .height-range::-moz-range-track {
    border-radius: 2px;
  }
  .height-range::-moz-range-progress {
    height: 4px;
    border-radius: 999px;
    background: var(--fob-selected, var(--primary));
  }
  .height-range::-moz-range-thumb {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: color-mix(
      in srgb,
      #ffffff 94%,
      var(--fob-selected, var(--primary))
    );
    border: 2px solid var(--fob-selected, var(--primary));
    box-shadow: 0 1px 4px rgb(0 0 0 / 0.35);
  }
  :global([data-theme="TauCeti"]) .height-range::-moz-range-thumb {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    background: var(--fob-selected, #c9e018);
    border: 1px solid #101217;
  }
  .height-val {
    /* Same 50px capsule as .fob-slider-val. */
    width: 50px;
    padding: 2px 7px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--foreground) 6%, transparent);
    border: 1px solid var(--row-line, var(--border));
    font-size: 11.5px;
    font-weight: 550;
    font-variant-numeric: tabular-nums;
    text-align: center;
    color: var(--foreground);
    flex: none;
  }
  :global([data-theme="TauCeti"]) .height-val {
    border-radius: 3px;
    font-family: "JetBrains Mono", Consolas, monospace;
    font-size: 11px;
  }
  /* Section cards read as light glass on the themed surface, in all six
     themes; TauCeti keeps its square corners. */
  .settings-window :global([data-slot="card"]) {
    background: color-mix(in srgb, var(--foreground) 4%, transparent);
    border: 1px solid var(--divider);
    border-radius: 12px;
  }
  :global(html[data-theme="TauCeti"])
    .settings-window
    :global([data-slot="card"]) {
    border-radius: 4px;
  }
  .overlay-metrics {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .overlay-metrics > li {
    display: block;
    border-radius: 6px;
    box-shadow: none;
  }
  .block-head {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 30px;
    border-radius: 6px;
  }
  .overlay-metrics > li.off > .block-head > .block-name {
    color: var(--muted-foreground);
  }
  .field-icons,
  .field-slots {
    display: flex;
    align-items: center;
  }
  .field-icons {
    gap: 6px;
  }
  .field-slots {
    gap: 2px;
  }
  .grip {
    cursor: grab;
    touch-action: none;
  }
  .icon-toggle {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    border-radius: 6px;
    border: 1px solid transparent;
    color: var(--muted-foreground);
    opacity: 0.6;
  }
  .icon-toggle:hover:not(:disabled) {
    background: var(--accent);
    opacity: 1;
  }
  .icon-toggle.on {
    color: var(--primary);
    border-color: color-mix(in oklab, var(--primary), transparent 60%);
    background: color-mix(in oklab, var(--primary), transparent 88%);
    opacity: 1;
  }
  .icon-toggle:disabled,
  .icon-toggle.blocked {
    opacity: 0.25;
    cursor: not-allowed;
  }
  .field-slots > [data-drag-slot] {
    opacity: 1;
    border: 1px dashed color-mix(in oklab, var(--primary), transparent 35%);
    background: transparent;
    color: transparent;
  }
  .field-slots > [data-drag-slot] > * {
    opacity: 0;
  }
  :global(html[data-reordering] [data-slot="tooltip-content"]) {
    display: none;
  }
  .grip {
    display: inline-flex;
    color: var(--muted-foreground);
  }
</style>
