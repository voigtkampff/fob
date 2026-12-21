<script lang="ts">
  import Spark from "$lib/components/charts/Spark.svelte";
  import { SERIES_COLOR } from "$lib/utils/chart-style.js";
  import { ChevronLeft } from "@lucide/svelte";
  import CardDetail from "./CardDetail.svelte";
  import SystemDetail from "./SystemDetail.svelte";
  import VramRow from "./VramRow.svelte";
  import type { DetailKind } from "./detail";
  import type {
    FrameExtra,
    GpuDevice,
    Process,
    ResourceSample,
    SystemStats,
  } from "$lib/types";
  import {
    averageCpu,
    windowPeak,
    formatGB,
    formatPercent,
    formatRate,
    formatDuration,
    uptimeInfo,
    gpuSummary,
    series,
    systemVolume,
    topByMemory,
    sensorSummary,
    formatSensor,
    fanText,
    fanGroups,
    setupState,
  } from "$lib/utils/dashboard.js";
  import ProcessIcon from "$lib/components/process/ProcessIcon.svelte";
  import SensorSetup from "./SensorSetup.svelte";
  import { MINI, fixedRows } from "$lib/utils/mini-layout.js";
  import { cpuGroups, groupPercent } from "$lib/utils/cpu-groups.js";
  import { t } from "$lib/i18n";
  import ChartCursor from "$lib/components/charts/ChartCursor.svelte";
  import { percentText as pct1 } from "$lib/utils/chart-cursor.js";
  import { sensorSetup, refreshSensorSetup } from "$lib/stores/sensorSetup";
  import { settingsStore } from "$lib/stores/settings";
  import {
    Cpu,
    MemoryStick,
    HardDrive,
    Globe,
    Gauge,
    Thermometer,
    Activity,
    Fan,
    ArrowDown,
    ArrowUp,
    ArrowUpRight,
    ChevronRight,
  } from "@lucide/svelte";

  export let systemStats: SystemStats;
  export let gpus: GpuDevice[] = [];
  /** The GPU the mini window's VRAM row belongs to (never re-looked-up by name). */
  export let selectedGpu: GpuDevice | null = null;
  export let history: ResourceSample[] = [];
  export let processes: (Pick<
    Process,
    "pid" | "name" | "cpu_usage" | "memory_usage"
  > & {
    command?: string;
    gpu_usage?: number | null;
    start_time?: number;
  })[] = [];
  export let compact = false;
  export let extra: FrameExtra | null = null;
  export let topCpu: typeof processes | null = null;
  export let topGpu: typeof processes | null = null;
  export let topMemory: typeof processes | null = null;
  export let expandable = false;
  export let detail: DetailKind | null = null;
  export let onSpace: (() => void) | null = null;
  /** Aurora overview: resource cards hand their kind to the page drawer. */
  export let onOpen: ((kind: DetailKind) => void) | null = null;
  export let onOpenProcess:
    | ((process: { pid: number; name?: string }) => void)
    | null = null;
  export let onViewAll: (() => void) | null = null;
  /** Mini detail enter/exit with a generation counter so a fast close→open
   * can't be cancelled by the previous exit callback. */
  let shownDetail: DetailKind | null = null;
  let exiting = false;
  let detailGen = 0;
  $: {
    if (detail) {
      detailGen++;
      shownDetail = detail;
      exiting = false;
    } else if (
      shownDetail &&
      matchMedia("(prefers-reduced-motion: reduce)").matches
    ) {
      shownDetail = null;
      exiting = false;
    } else if (shownDetail) {
      const gen = ++detailGen;
      exiting = true;
      setTimeout(() => {
        if (detailGen === gen) {
          shownDetail = null;
          exiting = false;
        }
      }, 145);
    }
  }
  function closeDetail() {
    detail = null;
  }
  /** Trend window pills: the backend only keeps 2 minutes, so only 1/2 min.
   * Saved with the other behavior settings, so switching pages (which
   * unmounts this component) or restarting keeps the choice. */
  $: windowMs =
    $settingsStore.behavior.dashboardWindowMs === 120_000 ? 120_000 : 60_000;
  function setWindow(ms: number) {
    settingsStore.updateConfig({
      behavior: { ...$settingsStore.behavior, dashboardWindowMs: ms },
    });
  }

  function open(kind: DetailKind) {
    if (expandable) detail = kind;
    else onOpen?.(kind);
  }
  $: gpuDev = gpus.find((g) => g.name === gpu.name) ?? null;
  /** One fan row per device (CPU / GPU) with the fastest fan's RPM. */
  $: fanDeviceRows = fanGroups(sensors)
    .map((g) => ({
      label: /nvidia|geforce|radeon|arc/i.test(g.hardware) ? "GPU" : "CPU",
      rpm: Math.max(...g.fans.map((f) => f.value)),
    }))
    .slice(0, 2);
  function openKey(event: KeyboardEvent, kind: DetailKind) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      open(kind);
    }
  }
  $: sensors = extra?.sensors.sensors ?? [];
  $: summary = sensorSummary(sensors);
  $: fansLine = fanText(sensors);
  $: hasBoard = sensors.some((s) => s.source !== "NVML");
  $: setup = setupState($sensorSetup);
  $: offerSetup =
    !hasBoard &&
    ["enable", "repair", "update", "missing-files"].includes(setup);
  $: if (!hasBoard || detail === "temp") void refreshSensorSetup();
  $: lists = {
    cpu: topCpu ?? [],
    gpu: topGpu ?? [],
    memory: topMemory ?? [],
  };

  const TEMP_MAX = 100;
  const tempText = (v: number) => `${v.toFixed(0)} °C`;
  const TEMP_LINES = [
    {
      pick: (s: ResourceSample) => s.cpu_temp,
      color: SERIES_COLOR.cpu_temp,
      label: "CPU",
    },
    {
      pick: (s: ResourceSample) => s.gpu_temp,
      color: SERIES_COLOR.gpu_temp,
      label: "GPU",
    },
  ];
  const W = 260;
  const H = 36;

  $: identity = systemStats.details.identity;
  $: cores = systemStats.cpu_usage;
  $: cpu = averageCpu(cores);
  $: coreGroups = compact ? null : cpuGroups(systemStats.cpu_topology, cores);
  $: memPct =
    systemStats.memory_total > 0
      ? (systemStats.memory_used / systemStats.memory_total) * 100
      : null;
  $: gpu = gpuSummary(gpus);
  $: gpuId = gpus.find((g) => g.name === gpu.name)?.id;
  $: cpuTemp = summary.cpuTemp?.value ?? null;
  $: gpuTemp = summary.gpuTemp?.value ?? null;
  $: pickGpu = (s: ResourceSample) =>
    gpuId ? (s.gpus?.[gpuId] ?? null) : null;
  $: netDownMax = windowPeak(history, (s) => s.received ?? 0, 1024);
  $: netUpMax = windowPeak(history, (s) => s.sent ?? 0, 1024);
  /** Even x-axis ticks: six labels from -window to -step, then "Now". */
  $: axisSecs = Array.from(
    { length: 6 },
    (_, i) => Math.round(windowMs / 6000) * (6 - i),
  );
  const rateText = (v: number) => {
    const r = formatRate(v);
    return `${r.value} ${r.unit}`.trim();
  };
  $: down = formatRate(systemStats.network_rx_bytes);
  $: up = formatRate(systemStats.network_tx_bytes);
  $: volume = systemVolume(systemStats.details.volumes);
  $: usedPct =
    volume && volume.total > 0
      ? ((volume.total - volume.available) / volume.total) * 100
      : null;
  $: top = topByMemory(processes, compact ? MINI.procRows : 5);
  $: topRows = compact ? fixedRows(top, MINI.procRows) : top;
  $: ram = formatGB(systemStats.memory_total, 0);
  $: since = uptimeInfo(
    systemStats.uptime,
    extra?.started?.[0],
    systemStats && Date.now() / 1000,
  );
  $: upText = $t(since.sinceStart ? "uptime.on" : "uptime.up", {
    d: formatDuration(since.seconds, $t),
  });
  $: upTitle = since.sinceStart
    ? $t("uptime.titleStart", {
        d: formatDuration(since.kernel, $t),
        how: $t(`uptime.kind.${extra?.started?.[1] ?? "cold"}`),
      })
    : $t("uptime.titleKernel");

  function level(p: number | null) {
    if (p == null) return $t("level.idle");
    if (p >= 85) return $t("level.busy");
    if (p >= 50) return $t("level.active");
    return $t("level.idle");
  }
</script>

{#if compact}
  <div class="dash" class:compact>
    {#if shownDetail}
      <div class="mini-detail" class:entering={!exiting} class:exiting>
        {#if shownDetail === "system"}
          <div class="mini-sub">
            <button type="button" class="back" onclick={closeDetail}>
              <ChevronLeft size={16} aria-hidden="true" />{$t("detail.back")}
            </button>
            <h2>{$t("rd.system.title")}</h2>
          </div>
          <div class="mini-sub-body">
            <SystemDetail stats={systemStats} {gpus} {compact} />
          </div>
        {:else}
          <CardDetail
            kind={shownDetail}
            {systemStats}
            {gpus}
            {history}
            {sensors}
            throttle={extra?.sensors.throttle ?? null}
            sources={extra?.sensors.sources ?? []}
            commit={extra?.commit ?? null}
            netApps={extra?.net_apps ?? null}
            {lists}
            {compact}
            onBack={closeDetail}
            {onSpace}
            onShowAll={() => onViewAll?.()}
            onOpenProcess={(pid) => onOpenProcess?.({ pid })}
          />
        {/if}
      </div>
    {:else}
      <div class="mini-body">
        <div class="mini-duo">
          <button type="button" class="duo" onclick={() => open("cpu")}>
            <span class="duo-head">
              <i class="duo-dot" style="background:var(--fob-cpu)"></i>CPU
              {#if cpuTemp != null}
                <span class="duo-temp">{cpuTemp.toFixed(0)}°C</span>
              {/if}
            </span>
            <span class="duo-big"
              >{formatPercent(cpu, $t)}{#if Number.isFinite(cpu)}<small>%</small
                >{/if}</span
            >
            <Spark
              class="duo-spark"
              {history}
              width={150}
              height={40}
              max={100}
              dot="none"
              lines={[{ key: "cpu", pick: (s) => s.cpu }]}
            />
          </button>
          <span class="duo-div" aria-hidden="true"></span>
          <button type="button" class="duo" onclick={() => open("gpu")}>
            <span class="duo-head">
              <i class="duo-dot" style="background:var(--fob-gpu)"></i>GPU
              {#if gpuTemp != null}
                <span class="duo-temp">{gpuTemp.toFixed(0)}°C</span>
              {/if}
            </span>
            <span class="duo-big"
              >{formatPercent(
                gpu.percent,
                $t,
              )}{#if Number.isFinite(gpu.percent)}<small>%</small>{/if}</span
            >
            <Spark
              class="duo-spark"
              {history}
              width={150}
              height={40}
              max={100}
              dot="none"
              lines={[{ key: "gpu", pick: pickGpu }]}
            />
          </button>
        </div>
        <div class="mini-rows">
          <button type="button" class="mrow" onclick={() => open("memory")}>
            <span class="mrow-label"
              ><MemoryStick class="size-3.5" />{$t("dash.memory")}</span
            >
            <span class="mrow-num"
              >{formatGB(systemStats.memory_used, 1)} / {formatGB(
                systemStats.memory_total,
                0,
              )}</span
            >
            <strong class="mrow-pct"
              >{formatPercent(
                memPct,
                $t,
              )}{#if Number.isFinite(memPct)}%{/if}</strong
            >
            <span class="mrow-track" aria-hidden="true"
              ><span
                class="mrow-fill mem"
                style={`width:${Math.min(100, memPct ?? 0)}%`}
              ></span></span
            >
          </button>
          <VramRow device={selectedGpu} onOpen={() => open("gpu")} />
          <button type="button" class="mrow" onclick={() => open("storage")}>
            <span class="mrow-label"
              ><HardDrive class="size-3.5" />{volume
                ? $t("mini.storage", { m: volume.mount })
                : $t("dash.freeSpace")}</span
            >
            <span class="mrow-num"
              >{volume
                ? $t("mini.freeAvail", { v: formatGB(volume.available, 0) })
                : $t("common.na")}</span
            >
            <strong class="mrow-pct"
              >{#if usedPct != null}{formatPercent(usedPct, $t)}%{/if}</strong
            >
            <span class="mrow-track" aria-hidden="true"
              ><span
                class="mrow-fill store"
                style={`width:${Math.min(100, usedPct ?? 0)}%`}
              ></span></span
            >
          </button>
        </div>
        <button type="button" class="mini-net" onclick={() => open("network")}>
          <span class="net-l">
            <span class="net-rate net-down"
              ><ArrowDown class="size-3.5" />{down.value}<small
                >{down.unit}</small
              ></span
            >
            <span class="net-rate net-up"
              ><ArrowUp class="size-3.5" />{up.value}<small>{up.unit}</small
              ></span
            >
          </span>
          <span class="net-sparks">
            <Spark
              {history}
              width={148}
              height={20}
              max={netDownMax}
              dot="none"
              lines={[
                {
                  key: "received",
                  pick: (s) => s.received,
                  color: SERIES_COLOR.cpu,
                  solid: true,
                },
              ]}
            />
            <Spark
              {history}
              width={148}
              height={20}
              max={netUpMax}
              dot="none"
              lines={[
                {
                  key: "sent",
                  pick: (s) => s.sent,
                  color: SERIES_COLOR.memory,
                  solid: true,
                },
              ]}
            />
          </span>
        </button>
        <button
          type="button"
          class="mini-fan"
          title={$t("dash.temp")}
          onclick={() => open("temp")}
        >
          {#each fanDeviceRows as f (f.label)}
            <span class="fan"
              ><Fan class="size-3.5" /><em>{f.label}</em>
              <strong>{f.rpm.toLocaleString()} rpm</strong></span
            >
          {:else}
            <span class="fan muted">{$t("dash.noSensorShort")}</span>
          {/each}
        </button>
        <section class="mini-procs" aria-label={$t("dash.topProcs")}>
          <div class="mini-proc-head">
            <span>{$t("dash.topProcs")}</span><span>{$t("mini.colCpu")}</span
            ><span>{$t("dash.memory")}</span>
          </div>
          {#each topRows as p, i (p?.pid ?? `empty-${i}`)}
            {#if p}
              <button
                type="button"
                class="mini-proc"
                onclick={() => onOpenProcess?.({ pid: p.pid, name: p.name })}
              >
                <ProcessIcon pid={p.pid} startTime={p.start_time} size={17} />
                <span class="ellipsis">{p.name}</span>
                <span class="num"
                  >{p.cpu_usage == null
                    ? "—"
                    : `${p.cpu_usage.toFixed(1)}%`}</span
                >
                <span class="num">{formatGB(p.memory_usage, 2)}</span>
              </button>
            {:else}
              <span class="mini-proc" aria-hidden="true"></span>
            {/if}
          {/each}
        </section>
      </div>
    {/if}
  </div>
{:else}
  <div class="overview">
    <header class="ov-head">
      <button class="ov-title" onclick={() => open("system")}
        >{$t("dash.overview")}<span class="ov-chev"
          ><ChevronRight class="size-4" /></span
        ></button
      >
      <div class="ov-times" role="group" aria-label={$t("dash.windowAria")}>
        <button
          class:active={windowMs === 60_000}
          onclick={() => setWindow(60_000)}>{$t("dash.window1")}</button
        >
        <button
          class:active={windowMs === 120_000}
          onclick={() => setWindow(120_000)}>{$t("dash.window2")}</button
        >
      </div>
    </header>

    <section class="ov-keys" aria-label={$t("dash.cards")}>
      <button class="ov-key" onclick={() => open("cpu")}>
        <span class="ov-klabel"
          ><i class="ov-dot" style="background:var(--fob-cpu)"></i>CPU</span
        >
        <span class="ov-krow">
          <span class="ov-kvalue"
            >{formatPercent(cpu, $t)}{#if Number.isFinite(cpu)}<small>%</small
              >{/if}</span
          >
          <span class="ov-kside">
            <span class="ov-ksub ellipsis" title={identity.cpu_model ?? ""}
              >{identity.cpu_model || "—"}</span
            >
            {#if coreGroups}
              <span class="ov-kcore">
                {#each coreGroups as g, k (g.kind)}{k ? " · " : ""}{$t(
                    g.label,
                  )}{" "}
                  <span class:muted={g.usage == null}
                    >{groupPercent(g.usage)}{g.usage == null ? "" : "%"}</span
                  >{/each}
              </span>
            {/if}
          </span>
        </span>
      </button>
      <button class="ov-key" onclick={() => open("gpu")}>
        <span class="ov-klabel"
          ><i class="ov-dot" style="background:var(--fob-gpu)"></i>GPU</span
        >
        <span class="ov-krow">
          <span class="ov-kvalue"
            >{formatPercent(gpu.percent, $t)}{#if gpu.percent != null}<small
                >%</small
              >{/if}</span
          >
          <span class="ov-kside">
            <span class="ov-ksub ellipsis" title={gpu.name ?? ""}
              >{gpu.name || $t("dash.noGpu")}</span
            >
            {#if gpuDev?.memory_used != null && gpuDev?.memory_total != null}
              <span class="ov-kcore tabular-nums"
                >VRAM {formatGB(gpuDev.memory_used, 1)} / {formatGB(
                  gpuDev.memory_total,
                  0,
                )}</span
              >
            {/if}
          </span>
        </span>
      </button>
      <button class="ov-key" onclick={() => open("memory")}>
        <span class="ov-klabel"
          ><i class="ov-dot" style="background:var(--fob-memory)"></i>{$t(
            "dash.memory",
          )}</span
        >
        <span class="ov-krow">
          <span class="ov-kvalue"
            >{formatPercent(memPct, $t)}{#if Number.isFinite(memPct)}<small
                >%</small
              >{/if}</span
          >
          <span class="ov-kside">
            <span class="ov-ksub tabular-nums"
              >{formatGB(systemStats.memory_used, 1)} / {formatGB(
                systemStats.memory_total,
                0,
              )}</span
            >
            <span class="ov-kcore tabular-nums"
              >{$t("dash.available", {
                v: formatGB(
                  Math.max(
                    0,
                    systemStats.memory_total - systemStats.memory_used,
                  ),
                  1,
                ),
              })}</span
            >
          </span>
        </span>
      </button>
    </section>

    <section class="ov-trendwrap" aria-label={$t("dash.trendAria")}>
      <div class="ov-trend">
        <ChartCursor
          {history}
          max={100}
          format={pct1}
          {windowMs}
          lines={[
            { pick: (s) => s.cpu, color: SERIES_COLOR.cpu, label: "CPU" },
            { pick: pickGpu, color: SERIES_COLOR.gpu, label: "GPU" },
            {
              pick: (s) => s.memory,
              color: SERIES_COLOR.memory,
              label: $t("dash.memory"),
            },
          ]}
        >
          <Spark
            class="ov-spark"
            dot="main"
            {history}
            width={600}
            height={240}
            max={100}
            {windowMs}
            lines={[
              { key: "cpu", pick: (s) => s.cpu },
              { key: "gpu", pick: pickGpu },
              { key: "memory", pick: (s) => s.memory },
            ]}
          />
        </ChartCursor>
        {#each [25, 50, 75, 100] as g (g)}
          <span class="ov-gridline" style={`bottom:${g}%`}></span>
        {/each}
        <span class="ov-ylab" style="top:-5px">100%</span>
        <span class="ov-ylab" style="top:calc(25% - 5px)">75%</span>
        <span class="ov-ylab" style="top:calc(50% - 5px)">50%</span>
        <span class="ov-ylab" style="top:calc(75% - 5px)">25%</span>
        <span class="ov-ylab" style="bottom:-5px">0%</span>
      </div>
      <div class="ov-xaxis">
        {#each axisSecs as s (s)}
          <span>{$t("chart.axisSeconds", { s })}</span>
        {/each}
        <span>{$t("chart.now")}</span>
      </div>
    </section>

    <section class="ov-bottom">
      <div class="ov-col">
        <button class="ov-block" onclick={() => open("network")}>
          <span class="ov-h"><Globe class="size-4" />{$t("dash.network")}</span>
          <span class="ov-netrow">
            <span class="ov-netlabel"
              ><ArrowDown class="size-3.5" />{$t("dash.down")}</span
            >
            <span class="ov-netvalue tabular-nums"
              >{down.value}<small>{down.unit}</small></span
            >
            <span class="ov-sparkwrap">
              <ChartCursor
                {history}
                max={netDownMax}
                format={rateText}
                lines={[
                  {
                    pick: (s) => s.received,
                    color: SERIES_COLOR.received,
                  },
                ]}
              >
                <Spark
                  class="ov-minispark"
                  {history}
                  width={120}
                  height={26}
                  max={netDownMax}
                  lines={[{ key: "received", pick: (s) => s.received }]}
                />
              </ChartCursor>
            </span>
          </span>
          <span class="ov-netrow">
            <span class="ov-netlabel"
              ><ArrowUp class="size-3.5" />{$t("dash.up")}</span
            >
            <span class="ov-netvalue tabular-nums"
              >{up.value}<small>{up.unit}</small></span
            >
            <span class="ov-sparkwrap">
              <ChartCursor
                {history}
                max={netUpMax}
                format={rateText}
                lines={[{ pick: (s) => s.sent, color: SERIES_COLOR.sent }]}
              >
                <Spark
                  class="ov-minispark"
                  {history}
                  width={120}
                  height={26}
                  max={netUpMax}
                  lines={[{ key: "sent", pick: (s) => s.sent, solid: true }]}
                />
              </ChartCursor>
            </span>
          </span>
        </button>
        <button class="ov-block" onclick={() => open("storage")}>
          <span class="ov-h"
            ><HardDrive class="size-4" />{$t("dash.freeSpace")}{#if volume}<span
                class="ov-mount">{volume.mount}</span
              >{/if}</span
          >
          {#if volume}
            <span class="ov-storagevalue tabular-nums"
              >{formatGB(volume.available, 0)}<small
                >{$t("dash.ofTotal", { v: formatGB(volume.total, 0) })}</small
              ></span
            >
            <span class="ov-track"
              ><span class="ov-fill" style={`width:${usedPct ?? 0}%`}></span>
            </span>
          {:else}
            <span class="ov-storagevalue muted">{$t("dash.noVolumes")}</span>
          {/if}
        </button>
      </div>
      <div class="ov-col">
        <button class="ov-block" onclick={() => open("temp")}>
          <span class="ov-h"
            ><Thermometer class="size-4" />{$t("dash.temp")}</span
          >
          {#if summary.cpuTemp || summary.gpuTemp}
            <span class="ov-netrow ov-trow">
              <span class="ov-netlabel">CPU</span>
              <span class="ov-sparkwrap">
                <ChartCursor
                  {history}
                  max={TEMP_MAX}
                  format={tempText}
                  lines={[
                    {
                      pick: (s) => s.cpu_temp,
                      color: SERIES_COLOR.cpu_temp,
                    },
                  ]}
                >
                  <Spark
                    class="ov-minispark"
                    {history}
                    width={120}
                    height={26}
                    max={TEMP_MAX}
                    lines={[{ key: "cpu_temp", pick: (s) => s.cpu_temp }]}
                  />
                </ChartCursor>
              </span>
              <span class="ov-netvalue tabular-nums"
                >{summary.cpuTemp ? formatSensor(summary.cpuTemp) : "—"}</span
              >
            </span>
            <span class="ov-netrow ov-trow">
              <span class="ov-netlabel">GPU</span>
              <span class="ov-sparkwrap">
                <ChartCursor
                  {history}
                  max={TEMP_MAX}
                  format={tempText}
                  lines={[
                    {
                      pick: (s) => s.gpu_temp,
                      color: SERIES_COLOR.gpu_temp,
                    },
                  ]}
                >
                  <Spark
                    class="ov-minispark"
                    {history}
                    width={120}
                    height={26}
                    max={TEMP_MAX}
                    lines={[{ key: "gpu_temp", pick: (s) => s.gpu_temp }]}
                  />
                </ChartCursor>
              </span>
              <span class="ov-netvalue tabular-nums"
                >{summary.gpuTemp ? formatSensor(summary.gpuTemp) : "—"}</span
              >
            </span>
          {:else}
            <span class="ov-storagevalue muted">{$t("dash.noSensorShort")}</span
            >
          {/if}
        </button>
        <div class="ov-block">
          <span class="ov-h"><Fan class="size-4" />{$t("dash.fansOnly")}</span>
          {#if fanDeviceRows.length}
            {#each fanDeviceRows as g, i (i)}
              <span class="ov-fanrow">
                <span class="ellipsis">{g.label}</span>
                <span class="ov-fanrpm tabular-nums"
                  >{g.rpm.toLocaleString()} RPM</span
                >
              </span>
            {/each}
          {:else if summary.fan}
            <span class="ov-netrow">
              <span class="ov-netvalue tabular-nums"
                >{formatSensor(summary.fan)}</span
              >
            </span>
          {:else}
            <span class="ov-storagevalue muted">{$t("dash.noSensorShort")}</span
            >
          {/if}
          {#if offerSetup}
            <SensorSetup status={$sensorSetup} />
          {/if}
        </div>
      </div>
      <div class="ov-col procs">
        <div class="ov-h">
          <span>{$t("dash.topProcs")}</span>
          <button class="ov-link" onclick={() => onViewAll?.()}>
            {$t("dash.viewAll")}<ArrowUpRight class="size-3.5" /></button
          >
        </div>
        <div class="ov-proc ov-proc-head">
          <span>{$t("col.name")}</span><span>{$t("dash.memory")}</span><span
            >{$t("dash.cpuPct")}</span
          ><span>GPU</span>
        </div>
        {#each top.slice(0, 5) as p, i (p?.pid ?? `empty-${i}`)}
          {#if p}
            <button class="ov-proc" onclick={() => onOpenProcess?.(p)}>
              <span class="ov-pname"
                ><ProcessIcon
                  pid={p.pid}
                  startTime={p.start_time}
                  size={20}
                /><span class="ellipsis" title={p.command || p.name}
                  >{p.name}</span
                ></span
              >
              <span>{formatGB(p.memory_usage, 2)}</span>
              <span
                >{p.cpu_usage == null
                  ? "—"
                  : `${p.cpu_usage.toFixed(1)}%`}</span
              >
              <span
                >{p.gpu_usage == null
                  ? "—"
                  : `${p.gpu_usage.toFixed(1)}%`}</span
              >
            </button>
          {:else}
            <div class="ov-proc" aria-hidden="true"></div>
          {/if}
        {/each}
      </div>
    </section>
  </div>
{/if}

<style>
  .dash {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 12px 20px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-width: 980px;
    width: 100%;
    margin: 0 auto;
  }
  .dash > * {
    flex-shrink: 0;
  }
  .muted {
    color: var(--muted-foreground);
  }
  :global(svg.spark) {
    width: 100%;
    height: 36px;
    overflow: visible;
  }
  .ellipsis {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .dash.compact {
    /* .mini-content is a block scroll box, so flex:1 alone never bounds
       the dash; the explicit height hands the mini detail drawer a real
       viewport to scroll inside instead of scrolling the whole body. */
    height: 100%;
    flex: 1;
    min-height: 0;
    overflow: visible;
    padding: 0;
    max-width: none;
  }
  .mini-body {
    display: flex;
    flex-direction: column;
    /* every zone owns its own 14px air; the body adds no gap on top */
    gap: 0;
    padding: 0 var(--mini-gutter, 18px);
  }
  .mini-duo {
    display: flex;
    align-items: stretch;
    gap: 14px;
    padding: 13px 0;
    border-bottom: 1px solid var(--divider);
    flex: none;
  }
  .duo {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    text-align: left;
    border: 0;
    background: none;
    color: var(--foreground);
    cursor: pointer;
    padding: 0;
  }
  .duo:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: 2px;
  }
  .duo-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 520;
    white-space: nowrap;
  }
  .duo-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex: none;
  }
  :global([data-theme="TauCeti"]) .duo-dot {
    border-radius: 1px;
  }
  .duo-temp {
    margin-left: auto;
    color: var(--muted-foreground);
    font-size: 11.5px;
    font-weight: 400;
    font-variant-numeric: tabular-nums;
  }
  .duo-big {
    font-size: 31px;
    font-weight: 490;
    line-height: 1.1;
    letter-spacing: -0.055em;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .duo-big small {
    font-size: 17px;
    font-weight: 400;
    color: var(--muted-foreground);
    margin-left: 3px;
  }
  .duo :global(.spark-box) {
    flex: none;
    width: 100%;
    height: 36px;
    display: block;
  }
  .duo-div {
    width: 1px;
    background: var(--border);
    flex: none;
  }
  .mini-rows {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px 0;
    border-bottom: 1px solid var(--divider);
    flex: none;
  }
  .mrow {
    display: grid;
    grid-template-columns: 1fr auto auto;
    align-items: center;
    gap: 7px 8px;
    padding: 0;
    width: 100%;
    border: 0;
    background: none;
    color: var(--foreground);
    text-align: start;
    cursor: pointer;
  }
  .mrow:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: 2px;
  }
  .mrow-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 520;
    white-space: nowrap;
  }
  .mrow-label :global(svg) {
    width: 15px;
    height: 15px;
  }
  .mrow-num {
    color: var(--muted-foreground);
    font-size: 11.5px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .mrow-pct {
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .mrow-track {
    grid-column: 1 / -1;
    height: 5px;
    border-radius: 5px;
    background: var(--secondary);
    overflow: hidden;
    display: block;
  }
  .mrow-track > span {
    display: block;
    height: 100%;
    border-radius: 5px;
  }
  .mrow-fill.mem {
    background: var(--fob-memory);
  }
  .mrow-fill.store {
    background: var(--fob-temperature);
  }
  :global([data-theme="TauCeti"]) .mrow-track,
  :global([data-theme="TauCeti"]) .mrow-track > span {
    border-radius: 1px;
  }
  :global([data-theme="TauCeti"]) .mrow-track > span {
    background-image: repeating-linear-gradient(
      90deg,
      transparent 0 11px,
      var(--background) 11px 13px
    );
  }
  .mini-net {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 0 6px;
    width: 100%;
    border-left: 0;
    border-right: 0;
    border-bottom: 0;
    background: none;
    color: var(--foreground);
    text-align: start;
    cursor: pointer;
    flex: none;
  }
  .mini-net:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: 2px;
  }
  .net-l {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: none;
    min-width: 102px;
  }
  .net-rate {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 28px;
    font-size: 15px;
    font-weight: 510;
    color: var(--foreground);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .net-rate small {
    font-size: 11.5px;
    font-weight: 500;
    color: var(--muted-foreground);
  }
  .net-down :global(svg) {
    color: var(--fob-cpu);
  }
  .net-up :global(svg) {
    color: var(--fob-memory);
  }
  .net-sparks {
    flex: 1 1 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .net-sparks :global(.spark-box) {
    width: 100%;
    height: 22px;
    display: block;
  }
  .mini-fan {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 0 12px;
    /* the fan strip doubles as the tap target for the temp drawer; the
       hairline below it separates the ranking, never above (design) */
    border: 0;
    border-bottom: 1px solid var(--divider);
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
    font-size: 13px;
    flex: none;
  }
  .fan {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }
  .fan em {
    font-style: normal;
    color: var(--muted-foreground);
  }
  .fan strong {
    font-weight: 600;
  }
  .mini-procs {
    padding: 12px 0 8px;
    flex: none;
  }
  .mini-proc-head,
  .mini-proc {
    display: grid;
    grid-template-columns: 1fr 55px 67px;
    align-items: center;
    gap: 8px;
  }
  .mini-proc-head {
    color: var(--muted-foreground);
    font-size: 11.5px;
    padding: 0 4px;
    height: 20px;
    margin-bottom: 6px;
  }
  .mini-proc-head span:first-child {
    color: var(--foreground);
    font-size: 13px;
    font-weight: 580;
  }
  .mini-proc-head span:nth-child(2),
  .mini-proc-head span:nth-child(3) {
    text-align: right;
  }
  .mini-proc {
    width: 100%;
    height: 32px;
    border: 0;
    background: none;
    color: var(--foreground);
    font-size: 12.5px;
    text-align: start;
    cursor: pointer;
    padding: 0 4px;
    grid-template-columns: 17px 1fr 55px 67px;
  }
  .mini-proc:hover {
    background: color-mix(in oklab, var(--foreground) 5%, transparent);
  }
  .mini-proc:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: 2px;
  }
  .mini-proc .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .mini-detail {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    /* Zero outer padding: the 40px top bar's hairline runs edge to edge
       (design .miniDetail .dtop); the scroll body owns the gutter. */
    padding: 0;
  }
  .mini-sub {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 14px;
    border-bottom: 1px solid var(--divider);
    flex: none;
  }
  .mini-sub .back {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    height: 26px;
    padding: 0 8px 0 4px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--muted-foreground);
    font-size: 12px;
    cursor: pointer;
  }
  .mini-sub .back:hover {
    background: color-mix(in oklab, var(--foreground) 8%, transparent);
  }
  .mini-sub h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
  }
  /* The drawer section must fill the shell so its inner scroll area gets
     a bounded height; without this the content overflows and clips. */
  .mini-detail :global(.detail),
  .mini-detail :global(.sysdetail) {
    height: 100%;
    min-height: 0;
  }
  .mini-sub-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 16px 16px;
    scrollbar-width: thin;
    scrollbar-color: color-mix(in oklab, var(--foreground) 22%, transparent)
      transparent;
  }
  .mini-sub-body::-webkit-scrollbar {
    width: 4px;
  }
  .mini-sub-body::-webkit-scrollbar-thumb {
    background: color-mix(in oklab, var(--foreground) 22%, transparent);
    border-radius: 2px;
  }
  .mini-detail.entering {
    animation: mini-detail-in 235ms var(--ease-aurora);
  }
  .mini-detail.exiting {
    animation: mini-detail-out 145ms cubic-bezier(0.42, 0, 0.85, 0.56) forwards;
  }
  @keyframes mini-detail-in {
    from {
      transform: translateX(26px);
      opacity: 0.4;
    }
    to {
      transform: translateX(0);
      opacity: 1;
    }
  }
  @keyframes mini-detail-out {
    from {
      transform: translateX(0);
      opacity: 1;
    }
    to {
      transform: translateX(26px);
      opacity: 0;
    }
  }
  .overview {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: clamp(10px, 2.33vh, 21px);
    padding: clamp(12px, 2.33vh, 21px) 38px clamp(14px, 2.6vh, 26px);
    scrollbar-width: thin;
    scrollbar-color: var(--border) transparent;
  }
  .overview::-webkit-scrollbar {
    width: 5px;
  }
  .overview::-webkit-scrollbar-thumb {
    background: var(--border);
  }
  .ov-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    height: 40px;
    flex: none;
  }
  .ov-title {
    display: inline-flex;
    align-items: center;
    white-space: nowrap;
  }
  :global(html[lang^="zh"]) .ov-title {
    font-size: 23px;
  }
  .ov-title {
    font-size: 25px;
    font-weight: 540;
    letter-spacing: -0.045em;
    line-height: 1.2;
    padding: 4px 8px;
    margin-left: -8px;
    border-radius: 8px;
  }
  .ov-title:hover {
    background: color-mix(in oklab, var(--foreground) 6%, transparent);
  }
  .ov-times {
    display: flex;
    gap: 2px;
  }
  .ov-times button {
    height: 29px;
    padding: 0 13px;
    border-radius: 7px;
    font-size: 13px;
    font-weight: 450;
    letter-spacing: -0.01em;
    color: var(--muted-foreground);
  }
  .ov-times button:hover {
    color: var(--foreground);
    background: color-mix(in oklab, var(--foreground) 6%, transparent);
  }
  .ov-times button.active {
    background: color-mix(in srgb, var(--foreground) 9%, transparent);
    color: var(--foreground);
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.06);
  }
  .ov-keys {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    flex: none;
  }
  .ov-key {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    text-align: left;
    padding: 10px 20px;
    min-height: 92px;
    border-radius: 12px;
    min-width: 0;
  }
  .ov-key:first-child {
    padding-left: 2px;
  }
  /* Straight hairline divider; a border on the rounded button would bow. */
  .ov-key {
    position: relative;
  }
  .ov-key + .ov-key::before {
    content: "";
    position: absolute;
    left: 0;
    top: 6px;
    bottom: 6px;
    width: 1px;
    background: var(--divider);
  }
  .ov-krow {
    display: flex;
    align-items: flex-end;
    gap: 20px;
    width: 100%;
    min-width: 0;
  }
  .ov-kside {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
    padding-bottom: 7px;
  }
  .ov-key:hover {
    background: color-mix(in oklab, var(--foreground) 5%, transparent);
  }
  .ov-klabel {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 15px;
    font-weight: 590;
  }
  .ov-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex: none;
  }
  .ov-kvalue {
    font-size: clamp(32px, 5vh, 45px);
    font-weight: 470;
    letter-spacing: -0.066em;
    line-height: 1.04;
    font-variant-numeric: tabular-nums;
    margin-top: 4px;
  }
  .ov-kvalue small {
    font-size: 24px;
    color: var(--muted-foreground);
    margin-left: 3px;
    letter-spacing: 0;
  }
  .ov-ksub {
    font-size: 13px;
    color: var(--muted-foreground);
    max-width: 100%;
  }
  .ov-kcore {
    font-size: 13px;
    font-weight: 560;
    margin-top: 2px;
  }
  .ov-trendwrap {
    flex: 1 1 0;
    min-height: 112px;
    max-height: 256px;
    display: flex;
    flex-direction: column;
    padding-right: 42px;
  }
  .ov-trend {
    position: relative;
    flex: 1 1 0;
    min-height: 92px;
    max-height: 240px;
  }
  /* The cursor wrapper must fill the flexed trend box, otherwise the
     svg's height:100% resolves against an auto-height parent and collapses. */
  .ov-trend :global(.chart-cursor) {
    height: 100%;
  }
  :global(.ov-spark) {
    width: 100%;
    height: 100%;
    display: block;
  }
  .ov-gridline {
    position: absolute;
    left: 0;
    right: 0;
    height: 0;
    border-top: 1px dashed
      color-mix(in oklab, var(--foreground) 18%, transparent);
    pointer-events: none;
  }
  .ov-ylab {
    position: absolute;
    right: -42px;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    color: var(--subtext0);
    pointer-events: none;
  }
  .ov-xaxis {
    display: flex;
    justify-content: space-between;
    font-size: 12px;
    color: var(--muted-foreground);
    margin-top: 6px;
  }
  .ov-bottom {
    display: grid;
    grid-template-columns: 1fr 1fr 1.95fr;
    flex: 0 1 auto;
    min-height: min(33.67vh, 303px);
    align-items: stretch;
    border-top: 1px solid var(--divider);
    padding-top: clamp(12px, 3.2vh, 29px);
  }
  .ov-col {
    display: flex;
    flex-direction: column;
    gap: 0;
    min-width: 0;
    padding: 0 28px 0 0;
  }
  /* The two left columns split their height 1:1 so the hairlines in both
     land on the same pixel line; the ranking column keeps its flow. */
  .ov-col:not(.procs) {
    display: grid;
    grid-template-rows: 1fr 1fr;
  }
  .ov-col + .ov-col {
    border-left: 1px solid var(--divider);
    padding: 0 28px;
  }
  .ov-col.procs {
    padding: 0 0 0 28px;
  }
  .ov-block {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 10px;
    text-align: left;
    padding: 0;
    min-width: 0;
    width: 100%;
    height: 100%;
  }
  .ov-col > .ov-block + .ov-block {
    border-top: 1px solid var(--divider);
  }
  button.ov-block:hover {
    color: var(--foreground);
  }
  .ov-h {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 16px;
    font-weight: 530;
    color: var(--foreground);
    width: 100%;
  }
  .ov-mount {
    margin-left: auto;
    font-weight: 400;
  }
  .ov-netrow {
    display: grid;
    grid-template-columns: auto minmax(76px, auto) minmax(68px, 1fr);
    align-items: center;
    gap: 10px;
    width: 100%;
    font-size: 13px;
  }
  .ov-netlabel {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--muted-foreground);
    flex: none;
  }
  .ov-netvalue {
    font-weight: 490;
    flex: none;
    min-width: 72px;
    font-size: clamp(20px, 2vw, 26px);
    letter-spacing: -0.045em;
  }
  .ov-netvalue small {
    font-size: 12px;
    font-weight: 500;
    color: var(--muted-foreground);
    margin-left: 5px;
    letter-spacing: 0;
  }
  /* Temperature rows span the column; the reading right-aligns with the
     fan RPM below it. */
  .ov-trow {
    display: grid;
    grid-template-columns: 36px minmax(0, 1fr) 56px;
    align-items: center;
    gap: 8px;
    width: 100%;
  }
  .ov-trow .ov-netvalue {
    margin-left: 0;
    justify-self: end;
    text-align: right;
    font-size: 14px;
  }
  :global(.ov-minispark) {
    width: 100%;
    min-width: 0;
    height: 26px;
    /* The cursor tooltip floats above the curve; never clip it. */
    overflow: visible;
  }
  .ov-netrow {
    overflow: visible;
  }
  .ov-sparkwrap {
    width: 100%;
    min-width: 0;
  }
  .ov-storagevalue.muted {
    font-size: 14px;
    font-weight: 450;
    letter-spacing: normal;
  }
  .ov-storagevalue {
    font-size: 26px;
    font-weight: 490;
    letter-spacing: -0.03em;
  }
  .ov-storagevalue small {
    font-size: 12px;
    font-weight: 500;
    color: var(--muted-foreground);
    margin-left: 6px;
    letter-spacing: 0;
  }
  .ov-track {
    height: 6px;
    border-radius: 3px;
    background: color-mix(in oklab, var(--foreground) 10%, transparent);
    overflow: hidden;
    width: 100%;
  }
  .ov-fill {
    display: block;
    height: 100%;
    background: var(--fob-io, var(--chart-4));
  }
  .ov-fanrow {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 13px;
    width: 100%;
  }
  .ov-fanrpm {
    white-space: nowrap;
    font-weight: 590;
  }
  .ov-link {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    margin-left: auto;
    font-size: 12.5px;
    color: var(--muted-foreground);
  }
  .ov-link:hover {
    color: var(--foreground);
  }
  .ov-proc {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 96px 68px 68px;
    align-items: center;
    gap: 8px;
    width: 100%;
    text-align: right;
    font-size: 14px;
    font-weight: 480;
    min-height: clamp(34px, 5vh, 45px);
    border-top: 1px solid var(--row-line);
    font-variant-numeric: tabular-nums;
  }
  button.ov-proc:hover {
    background: color-mix(in oklab, var(--foreground) 6%, transparent);
  }
  .ov-proc-head {
    border-top: 0;
    min-height: 33px;
    margin-top: clamp(6px, 1.6vh, 14px);
    color: var(--muted-foreground);
    font-size: 12px;
    font-weight: 560;
  }
  .ov-proc-head > :first-child {
    text-align: left;
  }
  .ov-pname {
    display: flex;
    align-items: center;
    gap: 8px;
    text-align: left;
    min-width: 0;
  }
  :global([data-theme="TauCeti"]) .ov-trend {
    background-image: radial-gradient(
      circle,
      color-mix(in srgb, var(--fob-selected) 20%, transparent) 1px,
      transparent 1.4px
    );
    background-size: 14px 14px;
  }
  :global([data-theme="TauCeti"]) .ov-dot {
    border-radius: 1px;
  }
  :global([data-theme="TauCeti"]) .ov-times button.active {
    background: var(--fob-selected);
    color: #101217;
    font-weight: 730;
    box-shadow: none;
  }
  .ov-chev {
    opacity: 0.55;
    margin-left: 2px;
  }
  :global([data-theme="TauCeti"]) .ov-key,
  :global([data-theme="TauCeti"]) .ov-block,
  :global([data-theme="TauCeti"]) .ov-times button {
    border-radius: 5px;
  }
</style>
