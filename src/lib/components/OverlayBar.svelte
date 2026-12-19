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
    "↓": "M4 0.5V8.5M1 5.5L4 8.5L7 5.5",
    "↑": "M4 9.5V1.5M1 4.5L4 1.5L7 4.5",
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
  /** How far below the container centre the layout engine puts the
   * baseline for one font/size/line-height — measured with a hidden probe
   * built from the element's own computed font, so no per-font magic
   * offset can drift in. */
  function baselineOffset(font: string) {
    const box = document.createElement("div");
    box.style.cssText =
      "position:fixed;left:-9999px;top:0;height:44px;display:inline-flex;" +
      "align-items:center;visibility:hidden;white-space:nowrap;";
    const span = document.createElement("span");
    span.style.font = font;
    span.style.lineHeight = "1";
    const marker = document.createElement("i");
    marker.style.cssText =
      "display:inline-block;width:0;height:0;vertical-align:baseline;";
    span.append(marker);
    box.append(span);
    document.body.append(box);
    const delta =
      marker.getBoundingClientRect().top -
      (box.getBoundingClientRect().top + 22);
    box.remove();
    return delta;
  }

  /** Vertical centre of the rasterised ink of `text`, in CSS px above the
   * alphabetic baseline. Drawn on a 4x offscreen canvas and scanned at the
   * 50% alpha cut — the ink the screen actually shows, not the font metrics'
   * approximation of it (metrics claim a descent for glyphs that sit on the
   * baseline). */
  function inkCentreAboveBaseline(font: string, text: string, size: number) {
    const S = 4;
    const c = document.createElement("canvas");
    const cc = c.getContext("2d", { willReadFrequently: true });
    if (!cc) return size;
    cc.font = font;
    c.width = Math.max(8, Math.ceil(cc.measureText(text).width * S) + 8 * S);
    c.height = Math.ceil(size * S * 3);
    cc.font = font; // setting width resets the context
    cc.scale(S, S);
    cc.textBaseline = "alphabetic";
    cc.fillStyle = "#fff";
    const baselineY = c.height / 2;
    cc.fillText(text, 2, baselineY / S);
    const px = cc.getImageData(0, 0, c.width, c.height).data;
    let top = -1;
    let bot = -1;
    for (let y = 0; y < c.height; y++) {
      for (let x = 0; x < c.width; x++) {
        if (px[(y * c.width + x) * 4 + 3] > 128) {
          if (top < 0) top = y;
          bot = y;
          break;
        }
      }
    }
    if (top < 0) return size;
    return (baselineY - (top + bot) / 2) / S;
  }

  function centreInk() {
    if (!bar) return;
    /* Four independent channels. The value channel samples
       .vc:not(.gameFps) so the 17px game digits of the gaming preset can
       never calibrate the 14px readings. Every channel calibrates against
       the text actually on screen — ideograph and digit ink differs per
       string, a fixed sample string mis-centres them. */
    const channels: [string, string][] = [
      ["--ob-shift-value", ".vc:not(.gameFps) .live"],
      ["--ob-shift-fps", ".vc.gameFps .live"],
      ["--ob-shift-latin", ".label:not(.cjk)"],
      ["--ob-shift-cjk", ".label.cjk"],
    ];
    for (const [name, selector] of channels) {
      const el = bar.querySelector<HTMLElement>(selector);
      if (!el) {
        bar.style.setProperty(name, "0px");
        continue;
      }
      const style = getComputedStyle(el);
      const size = parseFloat(style.fontSize);
      const font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
      const text = el.textContent?.trim();
      if (!text) {
        bar.style.setProperty(name, "0px");
        continue;
      }
      // baseline lands `base` px below the centre; ink centre sits
      // `ink` px above the baseline → move by ink - base.
      const shift =
        inkCentreAboveBaseline(font, text, size) - baselineOffset(font);
      bar.style.setProperty(name, `${shift.toFixed(2)}px`);
    }
    /* Icons: centre the real geometry bbox on the bar centre. */
    for (const sel of [".ticon", ".gicon"]) {
      const svg = bar.querySelector<SVGGraphicsElement>(sel);
      if (!svg) continue;
      const bb = svg.getBBox();
      const scale = svg.getBoundingClientRect().height / 24;
      const off = (bb.y + bb.height / 2 - 12) * scale;
      svg.style.transform = `translateY(${(-off).toFixed(2)}px)`;
    }
  }
  const inkKey = $derived(
    [fitKey, theme.name, $locale, ...shown.map((cell) => cell.id)].join(":"),
  );
  $effect(() => {
    void inkKey;
    void tick().then(() => document.fonts.ready.then(centreInk));
  });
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
  style:opacity={config.opacity / 100}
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
        <span
          class="cell"
          class:blockhead={cell.block}
          class:groupstart={m.start && mi > 0}
          >{#if DOTS[cell.id] && (cell.block || m.start)}<i
              class="cdot"
              style={`background:${DOTS[cell.id]}`}
              aria-hidden="true"

            ></i>{/if}{#if cell.id === "cpuTemp" || cell.id === "gpuTemp"}<Thermometer
              class="ticon"
              size={13}
              stroke-width={1.75}
              aria-hidden="true"
            />{/if}{#if cell.id === "gameFps"}<Gamepad2
              class="gicon"
              size={14}
              stroke-width={1.65}
              aria-hidden="true"
            />{/if}{#if label}<span class="label" class:cjk={CJK.test(label)}
              >{label}</span
            >{/if}{#if !cell.block}<span
              class="vc {cell.id}"
              class:charted={chart}
              ><span class="value {cell.id}"
                >{#each cell.parts as part, i (i)}
                  {@const prefixLen = PART_PREFIX_LEN[cell.id] ?? 0}
                  {@const prefix = prefixLen ? part.slice(0, prefixLen) : ""}
                  {@const body = prefixLen ? part.slice(prefixLen) : part}
                  {@const ghost = partTemplate(cell.id, part).slice(prefixLen)}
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
              >{#if chart && paths}<span class="chart-wrap"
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
                  >{#if paths.end}<i
                      class="ob-end"
                      style={`left:${((paths.end[0] / CW) * 100).toFixed(3)}%;top:${((paths.end[1] / CH) * 100).toFixed(3)}%`}
                      aria-hidden="true"
                    ></i>{/if}</span
                >{/if}</span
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
    --ob-shift-value: 0px;
    --ob-shift-latin: 0px;
    --ob-shift-cjk: 0px;
    --ob-shift-fps: 0px;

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
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex: none;
  }
  /* Divider whitespace is symmetric: row gap + this margin make the left
     side exactly --ob-gap-group, padding-left the right side. */
  .cell + .cell.groupstart {
    border-left: 1px solid
      color-mix(in oklab, var(--ob-border), var(--ob-fg) 14%);
    margin-left: calc(var(--ob-gap-group) - var(--ob-gap-field));
    padding-left: var(--ob-gap-group);
  }
  /* A block head keeps label-gap to its own first reading, not the wider
     field gap. */
  .cell.blockhead + .cell {
    margin-left: calc(var(--ob-gap-label) - var(--ob-gap-field));
  }
  .vc.cpu .chart .line {
    stroke: var(--fob-cpu);
  }
  .vc.gpu .chart .line {
    stroke: var(--fob-gpu);
  }
  .vc.ram .chart .line {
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
  /* :global so the rules reach the <svg> roots rendered by the lucide
     child components — scoped .ticon/.gicon compile with the component
     hash and never match them. */
  .bar :global(.ticon) {
    width: 13px;
    height: 13px;
    color: var(--fob-temperature, var(--fob-io));
    flex: none;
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
    height: var(--ob-box);
  }
  .label,
  .part {
    box-sizing: border-box;
    display: inline-flex;
    align-items: center;
    height: var(--ob-box);
    line-height: 1;
  }
  .label {
    color: var(--ob-accent);
    font-weight: var(--ob-label-weight);
    font-size: var(--ob-label-size);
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
    transform: translateY(var(--ob-shift-latin));
  }
  .thr.thermal {
    color: var(--ob-fg);
  }
  .arrow {
    width: 7px;
    height: 9px;
    margin-right: 2px;
    flex: none;
  }
  .arrow path {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .part {
    transform: translateY(var(--ob-shift-value));
  }
  .vc.gameFps .part {
    transform: translateY(var(--ob-shift-fps));
  }
  .label {
    transform: translateY(var(--ob-shift-latin));
  }
  .label.cjk {
    transform: translateY(var(--ob-shift-cjk));
  }
  .value {
    display: inline-flex;
    align-items: center;
    justify-content: flex-start;
    gap: var(--ob-gap-pair);
    height: var(--ob-box);
    color: var(--ob-fg);
    font-size: var(--ob-value-size);
    font-weight: var(--ob-value-weight);
    font-family: var(--ob-font-latin), sans-serif;
    font-variant-numeric: tabular-nums;
    font-feature-settings: "tnum" 1;
  }
  .part {
    justify-content: flex-start;
  }
  /* Each reading stacks an invisible placeholder of the widest text it can
     ever render behind the live value: the cell keeps one width for good,
     and the live text — right-aligned — never drags the units with it.
     Prefixes (net arrows, disk R/W) sit outside the slot and never move. */
  .pprefix {
    white-space: pre;
    margin-right: 2px;
  }
  .pslot,
  .lslot {
    display: inline-grid;
    align-items: center;
  }
  .pslot > span {
    grid-area: 1 / 1;
  }
  /* Live text hugs its own label/prefix; the spare slot width falls to the
     right of the reading, so the pinned total never moves. */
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
  .vc.cpu {
    --ob-end: var(--fob-cpu);
  }
  .vc.gpu {
    --ob-end: var(--fob-gpu);
  }
  .vc.ram {
    --ob-end: var(--fob-memory);
  }
  .vc.disk {
    --ob-end: var(--fob-io);
  }
  .vc.net {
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
  .vc {
    display: inline-flex;
    align-items: center;
    gap: var(--ob-gap-label);
    height: var(--ob-box);
  }
</style>
