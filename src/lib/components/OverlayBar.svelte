<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { platform } from "@tauri-apps/plugin-os";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { settingsStore } from "$lib/stores/settings";
  import { themeStore, paletteTokens } from "$lib/stores/theme";
  import {
    BLOCKS,
    overlaySettings,
    cells,
    chartFor,
    overlayTheme,
    overlayColors,
    voltageLabelFor,
    partTemplate,
    PART_PREFIX_LEN,
    type Reading,
  } from "$lib/utils/overlay.js";
  import { themes } from "$lib/definitions/themes";
  import { Thermometer, Gamepad2 } from "@lucide/svelte";
  import { locale, t } from "$lib/i18n";

  let reading: Reading | null = $state(null);
  let throttle: "package" | "thermal" | null = $state(null);
  let throttleTimer: ReturnType<typeof setTimeout> | undefined;
  let interactive = $state(false);
  // Rust tracks the pointer over the bar — the bar is click-through, so the
  // page never sees the mouse itself. Ctrl held means drag, and a game in
  // front keeps the readout; then Rust reports false and the bar stays up.
  let hover = $state(false);
  // Alignment zone of the placement Rust made; the bar justifies its row
  // the same way so content never drifts from the anchored edge.
  let align = $state<"left" | "center" | "right">("center");
  let row: HTMLDivElement | undefined = $state();
  let voltageLabel = $state("");
  // Bumped after each resize: WebKitGTK (Linux) repaints only the changed
  // text of a resized transparent window; a fresh row is painted whole.
  // Windows never remounts the row — doing so would replay the entrance
  // animation on every poll and read as a flicker.
  let paint = $state(0);
  function fit(width: number) {
    void invoke("overlay_fit", { width, height: config.height })
      .then(() => {
        if (platform() === "linux") setTimeout(() => paint++, 150);
      })
      .catch(() => {});
  }
  const config = $derived(overlaySettings($settingsStore.behavior));
  const shown = $derived(
    cells(
      reading,
      config.metrics,
      config.order,
      config.fieldOrder,
      config.blocks,
      !!throttle,
    ).map((c) =>
      c.id === "cpuVoltage" && voltageLabel ? { ...c, label: voltageLabel } : c,
    ),
  );
  const theme = $derived(
    overlayTheme($settingsStore.behavior.overlayTheme, $themeStore, themes),
  );
  const colors = $derived(
    Object.entries(overlayColors(paletteTokens(theme)))
      .map(([k, v]) => `${k}:${v}`)
      .join(";"),
  );
  const history = $derived((reading as Reading | null)?.history ?? []);
  const CJK = /[\u3000-\u9fff]/;
  /** metric id → block id, for grouping dots and dividers by block. */
  const BLOCK_OF_ID: Record<string, string> = {};
  for (const block of BLOCKS) {
    for (const id of block.fields) BLOCK_OF_ID[id] = block.id;
  }
  /** Cells annotated with the block they belong to and whether they open it. */
  const meta = $derived(
    (() => {
      let prev: string | null = null;
      return shown.map((cell) => {
        const block = cell.block ?? BLOCK_OF_ID[cell.id] ?? cell.id;
        const start = block !== prev;
        prev = block;
        return { cell, block, start };
      });
    })(),
  );
  const ARROW: Record<string, string> = {
    "↓": "M4 1V9M1 6L4 9L7 6",
    "↑": "M4 9V1M1 4L4 1L7 4",
  };
  const CW = 32;
  const CH = 9;
  /** Semantic dots for the headline metrics. */
  const DOTS: Record<string, string> = {
    cpu: "var(--fob-cpu)",
    gpu: "var(--fob-gpu)",
    ram: "var(--fob-memory)",
  };
  /** Smooth (quadratic midpoint) stroke + area path for the mini charts. */
  function chartPaths(
    history: Reading["history"] | null | undefined,
    pick: (
      s: NonNullable<Reading["history"]>[number],
    ) => number | null | undefined,
    max: number,
  ) {
    const list = history ?? [];
    if (!list.length || max <= 0) return { line: "", area: "", end: null };
    type Pt = [number, number];
    const runs: Pt[][] = [];
    let run: Pt[] | null = null;
    list.forEach((sample, i) => {
      const v = pick(sample);
      const x = (i / Math.max(1, list.length - 1)) * CW;
      if (typeof v !== "number" || !Number.isFinite(v)) {
        run = null;
        return;
      }
      if (!run) {
        run = [];
        runs.push(run);
      }
      run.push([x, CH - (Math.min(max, Math.max(0, v)) / max) * CH]);
    });
    const smooth = (pts: Pt[]) => {
      let d = `M${pts[0][0].toFixed(1)},${pts[0][1].toFixed(1)}`;
      for (let i = 1; i < pts.length; i++) {
        const mid = ((pts[i - 1][0] + pts[i][0]) / 2).toFixed(1);
        d += `C${mid},${pts[i - 1][1].toFixed(1)} ${mid},${pts[i][1].toFixed(1)} ${pts[i][0].toFixed(1)},${pts[i][1].toFixed(1)}`;
      }
      return d;
    };
    const good = runs.filter((r) => r.length > 1);
    const line = good.map(smooth).join("");
    const area = good
      .map(
        (pts) =>
          `${smooth(pts)}L${pts[pts.length - 1][0].toFixed(1)},${CH}L${pts[0][0].toFixed(1)},${CH}Z`,
      )
      .join("");
    const lastRun = runs[runs.length - 1];
    const end =
      lastRun && lastRun.length > 1 ? lastRun[lastRun.length - 1] : null;
    return { line, area, end };
  }
  const stops: UnlistenFn[] = [];
  let timer: ReturnType<typeof setInterval> | undefined;
  let destroyed = false;

  async function read() {
    try {
      reading = await invoke<Reading>("overlay_reading");
    } catch {
      reading = null;
    }
    /* The voltage label ("Vcore"/"VID") follows the sensor source, which
       can blink null between polls; remember the last real label so the
       cell never flickers empty or re-widens on every poll. */
    voltageLabel =
      voltageLabelFor(reading?.cpuVoltageSource, reading?.cpuVoltage) ??
      voltageLabel;
    const t = reading?.throttle;
    if (!t?.supported) {
      throttle = null;
    } else if (t.thermal || t.package) {
      throttle = t.thermal ? "thermal" : "package";
      clearTimeout(throttleTimer);
      throttleTimer = setTimeout(() => (throttle = null), 5000);
    }
  }
  /* The window resizes only when the layout signature changes — which
     metrics are shown, their order, charts, height, density, theme, locale,
     or the THR badge toggling — never when a reading's digits change width.
     The first reading arriving (and any loss of it) counts as a layout
     change: every cell switches between dashes and real values. */
  const fitKey = $derived(
    [
      config.height,
      config.density,
      theme.name,
      $locale,
      config.metrics.join(","),
      config.blocks.join(","),
      config.order.join(","),
      JSON.stringify(config.fieldOrder),
      config.charts.join(","),
      throttle ? 1 : 0,
      reading ? 1 : 0,
      voltageLabel,
    ].join("|"),
  );
  $effect(() => {
    void fitKey;
    void (async () => {
      await tick();
      // Touch layout so web fonts the new theme needs start loading, then
      // wait for them: measuring before a font swaps in fits the wrong
      // width.
      row?.getBoundingClientRect();
      await document.fonts.ready;
      const width = Math.ceil(row?.getBoundingClientRect().width ?? 0);
      if (width) fit(width);
    })();
  });
  let bar: HTMLDivElement | undefined = $state();
  onMount(() => {
    document.documentElement.dataset.overlay = "true";
    void settingsStore.init();
    themeStore.init();
    void read();
    timer = setInterval(read, 1000);
    void listen<boolean>("overlay-interactive", (e) => {
      interactive = e.payload;
    }).then(async (stop) => {
      if (destroyed) return stop();
      stops.push(stop);
      interactive = await invoke<boolean>("overlay_interactive").catch(
        () => false,
      );
    });
    void listen<"left" | "center" | "right">("overlay-align", (e) => {
      align = e.payload;
    }).then(async (stop) => {
      if (destroyed) return stop();
      stops.push(stop);
      align = await invoke<"left" | "center" | "right">("overlay_align").catch(
        () => "center",
      );
    });
    void listen<boolean>("overlay-hover", (e) => {
      hover = e.payload;
    }).then(async (stop) => {
      if (destroyed) return stop();
      stops.push(stop);
      hover = await invoke<boolean>("overlay_hover").catch(() => false);
    });
  });
  onDestroy(() => {
    destroyed = true;
    clearInterval(timer);
    clearTimeout(throttleTimer);
    stops.forEach((stop) => stop());
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  bind:this={bar}
  class="bar"
  class:interactive
  class:compact={config.density === "compact"}
  style={colors}
  data-theme={theme.name}
  data-align={align}
  style:--ob-height={`${config.height}px`}
  style:opacity={hover ? 0 : config.opacity / 100}
  onmousedown={(e) => {
    if (interactive && e.button === 0) void getCurrentWindow().startDragging();
  }}
>
  <svg class="ob-defs" aria-hidden="true" focusable="false">
    <defs>
      <linearGradient id="ob-fade-cpu" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" style="stop-color:var(--fob-cpu)" stop-opacity="0.3" />
        <stop offset="1" style="stop-color:var(--fob-cpu)" stop-opacity="0" />
      </linearGradient>
      <linearGradient id="ob-fade-gpu" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" style="stop-color:var(--fob-gpu)" stop-opacity="0.3" />
        <stop offset="1" style="stop-color:var(--fob-gpu)" stop-opacity="0" />
      </linearGradient>
      <linearGradient id="ob-fade-ram" x1="0" y1="0" x2="0" y2="1">
        <stop
          offset="0"
          style="stop-color:var(--fob-memory)"
          stop-opacity="0.3"
        />
        <stop
          offset="1"
          style="stop-color:var(--fob-memory)"
          stop-opacity="0"
        />
      </linearGradient>
      <linearGradient id="ob-fade-disk" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" style="stop-color:var(--fob-io)" stop-opacity="0.3" />
        <stop offset="1" style="stop-color:var(--fob-io)" stop-opacity="0" />
      </linearGradient>
      <linearGradient id="ob-fade-net" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" style="stop-color:var(--fob-cpu)" stop-opacity="0.3" />
        <stop offset="1" style="stop-color:var(--fob-cpu)" stop-opacity="0" />
      </linearGradient>
    </defs>
  </svg>
  {#key platform() === "linux" ? paint : 0}<div class="row" bind:this={row}>
      {#each meta as m, mi (m.cell.key ?? m.cell.id)}
        {@const cell = m.cell}
        {@const chart =
          !cell.block && config.charts.includes(cell.id)
            ? chartFor(cell.id, history)
            : null}
        {@const paths = chart
          ? chartPaths(history, chart.pick, chart.max)
          : null}
        {@const label = cell.label ?? $t(`overlay.short.${cell.id}`)}
        {#if m.start && mi > 0}<span class="sep" aria-hidden="true"
          ></span>{/if}<span class="cell" class:blockhead={cell.block}
          >{#if DOTS[cell.id] && (cell.block || m.start)}<span
              class="cdot"
              style={`background:${DOTS[cell.id]}`}
              aria-hidden="true"

            ></span>{/if}{#if cell.id === "cpuTemp" || cell.id === "gpuTemp"}<Thermometer
              class="ticon"
              size={13}
              stroke-width={1.75}
              aria-hidden="true"
            />{/if}{#if cell.id === "gameFps"}<Gamepad2
              class="gicon"
              size={14}
              stroke-width={1.65}
              aria-hidden="true"
            />{/if}{#if label || !cell.block}<span
              class="tgroup"
              class:fps={cell.id === "gameFps"}
              >{#if label}<span class="label" class:cjk={CJK.test(label)}
                  >{label}</span
                >{/if}{#if !cell.block}<span
                  class="vc {cell.id}"
                  class:charted={chart}
                  ><span class="value {cell.id}"
                    >{#each cell.parts as part, i (i)}
                      {@const prefixLen = PART_PREFIX_LEN[cell.id] ?? 0}
                      {@const prefix = prefixLen
                        ? part.slice(0, prefixLen)
                        : ""}
                      {@const body = prefixLen ? part.slice(prefixLen) : part}
                      {@const ghost = partTemplate(cell.id, part).slice(
                        prefixLen,
                      )}
                      <span class="part"
                        >{#if ARROW[prefix]}<svg
                            class="arrow"
                            viewBox="0 0 8 10"
                            aria-label={prefix}><path d={ARROW[prefix]} /></svg
                          >{:else if prefix}<span class="pprefix">{prefix}</span
                          >{/if}<span class="pslot"
                          ><span class="ghost" aria-hidden="true">{ghost}</span
                          ><span class="live">{body}</span></span
                        ></span
                      >{/each}</span
                  ></span
                >{/if}</span
            >{/if}{#if !cell.block && chart && paths}<span
              class="chart-wrap {cell.id}"
              ><svg
                class="chart"
                viewBox={`0 0 ${CW} ${CH}`}
                preserveAspectRatio="none"
                aria-hidden="true"
                ><path
                  class="area"
                  fill={`url(#ob-fade-${cell.id})`}
                  d={paths.area}
                />
                <path class="line" d={paths.line} /></svg
              >{#if paths.end}<span
                  class="ob-end"
                  style={`left:${((paths.end[0] / CW) * 100).toFixed(3)}%;top:${((paths.end[1] / CH) * 100).toFixed(3)}%`}
                  aria-hidden="true"
                ></span>{/if}</span
            >{/if}
          {#if throttle && cell.throttleAfter}
            <span
              class="thr"
              class:thermal={throttle === "thermal"}
              title={$t(`overlay.throttle.${throttle}`)}
              aria-label={$t(`overlay.throttle.${throttle}`)}
              >{$t("overlay.throttle.badge")}</span
            >
          {/if}</span
        >
      {:else}
        <span class="label">{$t("overlay.empty")}</span>
      {/each}
    </div>{/key}
</div>

<style>
  :global(html[data-overlay]),
  :global(html[data-overlay] body) {
    background: transparent !important;
    overflow: hidden;
    margin: 0;
  }
  /* The entrance animation belongs to the bar, which mounts once per
     window; the row refits on resize and must never replay it. */
  .bar {
    animation: ob-in 190ms var(--ease-aurora);
  }
  /* Mirror the placement zone Rust anchored the window to. */
  .bar[data-align="left"] {
    justify-content: flex-start;
  }
  .bar[data-align="center"] {
    justify-content: center;
  }
  .bar[data-align="right"] {
    justify-content: flex-end;
  }
  .bar {
    --ob-height: 44px;
    --ob-box: 14px;
    --ob-label-size: 11px;
    --ob-label-size-cjk: 11px;
    --ob-value-size: 14px;
    --ob-label-weight: 400;
    --ob-value-weight: 700;
    --ob-chart-w: 48px;
    --ob-chart-h: 16px;
    --ob-gap-label: 5px;
    --ob-gap-pair: 8px;
    --ob-gap-chart: 6px;
    --ob-gap-field: 10px;
    --ob-gap-group: 14px;
    --ob-pad-x: 10px;

    height: var(--ob-height);
    max-height: 100vh;
    display: flex;
    align-items: center;
    box-sizing: border-box;
    /* Pin the bar's own text colour: child-component icons (lucide) carry
       no scoped colour of their own and would otherwise inherit the main
       window's body foreground — which inverts against a dark bar when the
       main window runs a light theme. */
    color: var(--ob-fg);
    background: var(--ob-bg);
    border: 1px solid transparent;
    border-radius: 12px;
    box-shadow: inset 0 0 0 1px
      color-mix(in oklab, var(--ob-border), var(--ob-fg) 14%);
    user-select: none;
    cursor: default;
    --ob-font-latin: "Inter", "Segoe UI", Selawik;
    --ob-font-cjk: "Microsoft YaHei UI", "Microsoft YaHei", "Noto Sans CJK SC";
    font-family: var(--ob-font-latin), var(--ob-font-cjk), sans-serif;
    line-height: 1;
    /* Fade out of the way when the pointer enters the bar and back when it
       leaves; a Ctrl-held drag and a game in front never fade (Rust keeps
       hover false). */
    transition: opacity 220ms ease;
  }
  .bar.interactive {
    cursor: move;
    background: color-mix(in oklab, var(--ob-bg), var(--ob-fg) 8%);
    border-color: color-mix(in oklab, var(--ob-border), var(--ob-fg) 15%);
  }
  .row {
    display: inline-flex;
    align-items: center;
    gap: var(--ob-gap-field);
    padding: 0 var(--ob-pad-x);
    white-space: nowrap;
  }
  @keyframes ob-in {
    from {
      transform: translateY(12px);
      opacity: 0;
    }
  }
  .ob-defs {
    position: absolute;
    width: 0;
    height: 0;
  }
  .cdot {
    display: block;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex: none;
  }
  /* Explicit 1px divider element instead of text "|" or cell border-left,
     centred by the row's flex alignment with symmetric group gaps. */
  .sep {
    display: block;
    flex: none;
    width: 1px;
    height: 14px;
    background: color-mix(in oklab, var(--ob-border), var(--ob-fg) 14%);
    margin: 0 calc(var(--ob-gap-group) - var(--ob-gap-field));
  }
  .bar.compact .sep {
    height: 12px;
  }
  /* Every inline icon SVG renders as block so it never picks up a text
     baseline descender gap. */
  .bar :global(svg) {
    display: block;
    flex: none;
  }
  /* A block head keeps label-gap to its own first reading, not the wider
     field gap. */
  .cell.blockhead + .cell {
    margin-left: calc(var(--ob-gap-label) - var(--ob-gap-field));
  }
  .chart-wrap.cpu .chart .line {
    stroke: var(--fob-cpu);
  }
  .chart-wrap.gpu .chart .line {
    stroke: var(--fob-gpu);
  }
  .chart-wrap.ram .chart .line {
    stroke: var(--fob-memory);
  }
  .vc.gameFps .value {
    color: var(--fob-ok);
    font-weight: 800;
  }
  /* Density is a settings switch now, not a guess from the content. */
  .bar.compact {
    --ob-value-size: 12px;
    --ob-chart-w: 36px;
    --ob-chart-h: 12px;
    --ob-gap-label: 4px;
    --ob-gap-field: 8px;
    --ob-gap-group: 10px;
    border-radius: 9px;
  }
  .vc.gameFps .value {
    font-size: 17px;
  }
  /* Keep the bar's optical midline straight even next to the 17px FPS
     digits by aligning the surrounding label on the shared baseline. */
  /* :global so the rules reach the <svg> roots rendered by the lucide
     child components — scoped .ticon/.gicon compile with the component
     hash and never match them. */
  .bar :global(.ticon) {
    width: 13px;
    height: 13px;
    color: var(--fob-temperature, var(--fob-io));
    flex: none;
    transform: translateY(-0.5px);
  }
  .bar :global(.gicon) {
    width: 14px;
    height: 14px;
    color: var(--fob-ok);
    flex: none;
  }
  .bar.compact :global(.ticon),
  .bar.compact :global(.gicon) {
    width: 12px;
    height: 12px;
    transform: none;
  }
  .bar.compact .vc:not(.gameFps) .pslot {
    transform: translateY(0.5px);
  }
  .bar[data-theme="TauCeti"] {
    border-radius: 4px;
    box-shadow: inset 3px 0 var(--fob-memory);
  }
  .bar[data-theme="TauCeti"] .cdot {
    border-radius: 1px;
  }
  .bar[data-theme="TauCeti"] .value {
    font-family: "JetBrains Mono", Consolas, monospace;
    letter-spacing: 0.02em;
  }
  .bar[data-theme="TauCeti"] .vc.gameFps .value {
    color: var(--fob-selected);
  }
  .cell {
    display: inline-flex;
    align-items: center;
    gap: var(--ob-gap-label);
  }
  /* Text group: labels, numbers, and units trim their cap/alphabetic font
     metrics and share the bar's optical midline alongside dots, icons,
     dividers, and mini-charts. */
  .tgroup {
    display: inline-flex;
    align-items: center;
    gap: var(--ob-gap-label);
    line-height: 1;
  }
  .label {
    color: var(--ob-accent);
    font-weight: var(--ob-label-weight);
    font-size: var(--ob-label-size);
    line-height: 1;
    text-box-trim: trim-both;
    text-box-edge: cap alphabetic;
  }
  .label.cjk {
    font-family: var(--ob-font-cjk), sans-serif;
    font-size: var(--ob-label-size-cjk);
  }
  .thr {
    display: inline-flex;
    align-items: center;
    box-sizing: border-box;
    height: var(--ob-box);
    line-height: 1;
    padding: 0 3px;
    border: 1px solid currentColor;
    border-radius: 3px;
    color: var(--ob-accent);
    font-size: 9px;
    font-weight: var(--ob-value-weight);
    letter-spacing: 0.04em;
  }
  .thr.thermal {
    color: var(--ob-fg);
  }
  .arrow {
    width: 7px;
    height: 9px;
    margin-right: 2px;
    align-self: center;
    transform: translateY(-0.5px);
  }
  .arrow path {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .value {
    display: inline-flex;
    align-items: center;
    justify-content: flex-start;
    gap: var(--ob-gap-pair);
    color: var(--ob-fg);
    font-size: var(--ob-value-size);
    font-weight: var(--ob-value-weight);
    font-family: var(--ob-font-latin), var(--ob-font-cjk), sans-serif;
    font-variant-numeric: tabular-nums;
    font-feature-settings: "tnum" 1;
    line-height: 1;
  }
  .part {
    display: inline-flex;
    align-items: center;
    justify-content: flex-start;
    line-height: 1;
  }
  /* Each reading stacks an invisible placeholder of the widest text it can
     ever render behind the live value: the cell keeps one width for good,
     and the live text — left-aligned — hugs its label/prefix while spare
     slot width stays to the right. */
  .pprefix {
    white-space: pre;
    margin-right: 2px;
    text-box-trim: trim-both;
    text-box-edge: cap alphabetic;
  }
  .pslot {
    display: inline-grid;
    align-items: center;
  }
  .pslot > span {
    grid-area: 1 / 1;
    text-box-trim: trim-both;
    text-box-edge: cap alphabetic;
  }
  .pslot .live {
    justify-self: start;
  }
  .ghost {
    visibility: hidden;
    pointer-events: none;
    user-select: none;
  }
  /* The stretched svg can never host a round <circle>; the end dot is an
     HTML node in percent of this wrapper, with a soft colour glow. */
  .chart-wrap {
    position: relative;
    display: block;
    flex: none;
    width: var(--ob-chart-w);
    height: var(--ob-chart-h);
    margin-left: calc(var(--ob-gap-chart) - var(--ob-gap-label));
  }
  .vc {
    display: inline-flex;
    align-items: center;
    gap: var(--ob-gap-label);
    line-height: 1;
  }
  .chart {
    display: block;
    width: 100%;
    height: 100%;
    overflow: visible;
  }
  .ob-end {
    position: absolute;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    transform: translate(-50%, -50%);
    background: var(--ob-end);
    box-shadow: 0 0 6px 1px color-mix(in oklab, var(--ob-end) 75%, transparent);
    pointer-events: none;
  }
  .chart-wrap.cpu {
    --ob-end: var(--fob-cpu);
  }
  .chart-wrap.gpu {
    --ob-end: var(--fob-gpu);
  }
  .chart-wrap.ram {
    --ob-end: var(--fob-memory);
  }
  .chart-wrap.disk {
    --ob-end: var(--fob-io);
  }
  .chart-wrap.net {
    --ob-end: var(--fob-cpu);
  }
  .chart .line {
    fill: none;
    stroke: var(--ob-chart);
    stroke-width: 1.25;
    vector-effect: non-scaling-stroke;
  }
  .chart .area {
    stroke: none;
  }
</style>
