<script lang="ts">
  import Spark from "$lib/components/charts/Spark.svelte";
  import { SERIES_COLOR } from "$lib/utils/chart-style.js";
  import CardDetail from "./CardDetail.svelte";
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
    chartMax,
    formatGB,
    formatPercent,
    formatRate,
    formatDuration,
    uptimeInfo,
    gpuSummary,
    series,
    systemVolume,
    topByMemory,
    topBy,
    sensorSummary,
    formatSensor,
    fanText,
    fanGroups,
    setupState,
  } from "$lib/utils/dashboard.js";
  import ProcessIcon from "$lib/components/process/ProcessIcon.svelte";
  import SensorSetup from "./SensorSetup.svelte";
  import { MINI, fixedRows } from "$lib/utils/mini-layout.js";
  import { onMount } from "svelte";
  import { cpuGroups, groupPercent } from "$lib/utils/cpu-groups.js";
  import { t } from "$lib/i18n";
  import ChartCursor from "$lib/components/charts/ChartCursor.svelte";
  import { percentText as pct1 } from "$lib/utils/chart-cursor.js";
  import { sensorSetup, refreshSensorSetup } from "$lib/stores/sensorSetup";
  import { dragReorder } from "$lib/utils/drag-reorder.js";
  import {
    DASHBOARD_CARDS,
    moveNextTo,
    previewOrder,
  } from "$lib/utils/layout-order.js";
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
  export let order: string[] = DASHBOARD_CARDS;
  export let onReorder: ((order: string[]) => void) | null = null;
  /** Aurora overview: resource cards hand their kind to the page drawer. */
  export let onOpen: ((kind: DetailKind) => void) | null = null;
  export let onOpenProcess:
    | ((process: { pid: number; name?: string }) => void)
    | null = null;
  export let onViewAll: (() => void) | null = null;
  let move: { id: string; target: string; after: boolean } | null = null;
  $: shown = previewOrder(order, move);
  /** Trend window pills: the backend only keeps 2 minutes, so only 1/2 min. */
  let windowMs = 120_000;

  function open(kind: DetailKind) {
    if (expandable) detail = kind;
    else onOpen?.(kind);
  }
  function trendLast(pick: (s: ResourceSample) => number | null | undefined) {
    if (!history.length) return null;
    const right = history[history.length - 1].timestamp;
    for (let i = history.length - 1; i >= 0; i--) {
      const s = history[i];
      if (s.timestamp < right - windowMs) break;
      const v = pick(s);
      if (typeof v === "number" && Number.isFinite(v)) return v;
    }
    return null;
  }
  $: trendDots = [
    { color: SERIES_COLOR.cpu, value: trendLast((s) => s.cpu) },
    { color: SERIES_COLOR.gpu, value: trendLast(pickGpu) },
    { color: SERIES_COLOR.memory, value: trendLast((s) => s.memory) },
  ];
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
  onMount(() => void refreshSensorSetup());
  $: if (detail === "temp" || hasBoard || !hasBoard) void refreshSensorSetup();
  $: lists = {
    cpu: topCpu ?? topBy(processes, (p) => p.cpu_usage),
    gpu:
      topGpu ??
      topBy(processes, (p) =>
        p.gpu_usage != null && p.gpu_usage > 0 ? p.gpu_usage : null,
      ),
    memory: topMemory ?? topBy(processes, (p) => p.memory_usage),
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
  $: pickGpu = (s: ResourceSample) =>
    gpuId ? (s.gpus?.[gpuId] ?? null) : null;
  $: netMax = chartMax([series(history, "received"), series(history, "sent")]);
  $: netDownMax = chartMax([series(history, "received")]);
  $: netUpMax = chartMax([series(history, "sent")]);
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
  $: top = topByMemory(processes, MINI.procRows);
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
    {#if detail}
      <CardDetail
        kind={detail}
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
        onBack={() => (detail = null)}
        {onSpace}
      />
    {:else}
      <header class="dash-header">
        <div class="title" class:hidden={compact}>
          <Activity class="size-5 text-[var(--green)]" />{$t("dash.system")}
        </div>
        <div class="chips">
          <div class="chip-row">
            {#if identity.cpu_model}<span
                class="chip shrink"
                title={identity.cpu_model}>{identity.cpu_model}</span
              >{/if}
            {#if ram}<span class="chip">{ram}</span>{/if}
          </div>
          <div class="chip-row">
            {#if identity.os_version}<span
                class="chip shrink"
                title={identity.os_version}>{identity.os_version}</span
              >{/if}
            <span class="chip" title={upTitle}>{upText}</span>
          </div>
        </div>
      </header>

      <section
        class="grid"
        class:movable={!!onReorder}
        aria-label={$t("dash.cards")}
        use:dragReorder={{
          ids: shown.map((id) => (onReorder ? id : null)),
          handle: ".card-head",
          vertical: true,
          onMove: (id, target, after) =>
            onReorder?.(moveNextTo(order, id, target, after)),
          onPreview: (next) => (move = next),
        }}
      >
        {#each shown as id (id)}
          {#if id === "cpu"}
            <div
              class="card"
              class:clickable={expandable}
              role="button"
              tabindex={expandable ? 0 : -1}
              onclick={() => open("cpu")}
              onkeydown={(e) => openKey(e, "cpu")}
            >
              <div class="card-head">
                <span class="label"
                  >{#if onReorder}<span class="drag-grip" aria-hidden="true"
                    ></span>{/if}<Cpu class="size-3.5" />CPU</span
                >
                <span class="chip"
                  >{$t("dash.threads", { n: cores.length })}</span
                >
              </div>
              <div class="big">{formatPercent(cpu, $t)}<small>%</small></div>
              {#if coreGroups}
                <div class="bars" aria-label={$t("dash.perCore")}>
                  {#each coreGroups as g (g.kind)}
                    <div class="bar-group" style={`flex:${g.threads.length}`}>
                      {#each g.threads as i (i)}
                        <span
                          class="bar"
                          style={`height:${Math.max(6, Math.min(100, cores[i]))}%`}
                          title={`${$t(g.label)} · ${$t("cpu.threadTip", { i, v: cores[i].toFixed(0) })}`}
                        ></span>
                      {/each}
                    </div>
                  {/each}
                </div>
                <div class="foot">
                  {#each coreGroups as g, k (g.kind)}{k ? " · " : ""}{$t(
                      g.label,
                    )}
                    <span class="tabular-nums" class:muted={g.usage == null}
                      >{groupPercent(g.usage)}{g.usage == null ? "" : "%"}</span
                    >{/each}
                </div>
              {:else}
                <div class="bars" aria-label={$t("dash.perCore")}>
                  {#each cores as core}
                    <span
                      class="bar"
                      style={`height:${Math.max(6, Math.min(100, core))}%`}
                      title={`${core.toFixed(0)}%`}
                    ></span>
                  {/each}
                </div>
                <div class="foot">
                  {level(cpu)} · {$t("dash.cores", {
                    n: identity.physical_cores ?? "?",
                  })}
                </div>
              {/if}
            </div>
          {:else if id === "gpu"}
            <div
              class="card"
              class:clickable={expandable}
              role="button"
              tabindex={expandable ? 0 : -1}
              onclick={() => open("gpu")}
              onkeydown={(e) => openKey(e, "gpu")}
            >
              <div class="card-head">
                <span class="label"
                  >{#if onReorder}<span class="drag-grip" aria-hidden="true"
                    ></span>{/if}<Gauge class="size-3.5" />GPU</span
                >
                {#if gpu.name}<span class="chip ellipsis" title={gpu.name}
                    >{gpu.name}</span
                  >{/if}
              </div>
              <div class="big">
                {formatPercent(gpu.percent, $t)}{#if gpu.percent != null}<small
                    >%</small
                  >{/if}
              </div>
              <ChartCursor
                {history}
                max={100}
                format={pct1}
                lines={[{ pick: pickGpu, color: SERIES_COLOR.gpu }]}
              >
                <Spark
                  class="spark"
                  {history}
                  width={W}
                  height={H}
                  max={100}
                  lines={[{ key: "gpu", pick: pickGpu }]}
                />
              </ChartCursor>
              <div class="foot">
                {gpu.percent == null
                  ? gpus.length
                    ? $t("dash.gpuNoCounter")
                    : $t("dash.noGpu")
                  : level(gpu.percent)}
              </div>
            </div>
          {:else if id === "memory"}
            <div
              class="card"
              class:clickable={expandable}
              role="button"
              tabindex={expandable ? 0 : -1}
              onclick={() => open("memory")}
              onkeydown={(e) => openKey(e, "memory")}
            >
              <div class="card-head">
                <span class="label"
                  >{#if onReorder}<span class="drag-grip" aria-hidden="true"
                    ></span>{/if}<MemoryStick class="size-3.5" />{$t(
                    "dash.memory",
                  )}</span
                >
                <span class="chip"
                  >{memPct != null && memPct >= 85
                    ? $t("dash.memHigh")
                    : $t("dash.memNormal")}</span
                >
              </div>
              <div class="big">{formatPercent(memPct, $t)}<small>%</small></div>
              <ChartCursor
                {history}
                max={100}
                format={pct1}
                lines={[{ pick: (s) => s.memory, color: SERIES_COLOR.memory }]}
              >
                <Spark
                  class="spark"
                  {history}
                  width={W}
                  height={H}
                  max={100}
                  lines={[{ key: "memory", pick: (s) => s.memory }]}
                />
              </ChartCursor>
              <div class="foot">
                {formatGB(systemStats.memory_used, 2)} / {formatGB(
                  systemStats.memory_total,
                  0,
                )}
              </div>
            </div>
          {:else if id === "disk"}
            <div
              class="card"
              class:clickable={expandable}
              role="button"
              tabindex={expandable ? 0 : -1}
              onclick={() => open("storage")}
              onkeydown={(e) => openKey(e, "storage")}
            >
              <div class="card-head">
                <span class="label"
                  >{#if onReorder}<span class="drag-grip" aria-hidden="true"
                    ></span>{/if}<HardDrive class="size-3.5" />{$t(
                    "dash.freeSpace",
                  )}</span
                >
                {#if volume}<span class="chip"
                    >{compact ? "" : `${volume.mount} · `}{formatGB(
                      volume.total,
                      0,
                    )}</span
                  >{/if}
              </div>
              {#if volume}
                <div class="big">
                  {(volume.available / 1024 ** 3).toFixed(0)}<small>GB</small>
                </div>
                <div class="track">
                  <span class="fill" style={`width:${usedPct ?? 0}%`}></span>
                </div>
                <div class="foot">
                  {$t("dash.used", {
                    v: formatGB(volume.total - volume.available, 0),
                  })} · {formatPercent(usedPct, $t)}%
                </div>
              {:else}
                <div class="big">{$t("common.na")}</div>
                <div class="foot">{$t("dash.noVolumes")}</div>
              {/if}
            </div>
          {:else if id === "network"}
            <div
              class="card"
              class:clickable={expandable}
              role="button"
              tabindex={expandable ? 0 : -1}
              onclick={() => open("network")}
              onkeydown={(e) => openKey(e, "network")}
            >
              <div class="card-head">
                <span class="label"
                  >{#if onReorder}<span class="drag-grip" aria-hidden="true"
                    ></span>{/if}<Globe class="size-3.5" />{$t(
                    "dash.network",
                  )}</span
                >
                <span class="legend"
                  ><i class="dot blue"></i>{compact ? "↓" : $t("dash.down")}
                  <i class="dot green"></i>{compact ? "↑" : $t("dash.up")}</span
                >
              </div>
              <div class="big">{down.value}<small>{down.unit}</small></div>
              <ChartCursor
                {history}
                max={netMax}
                format={rateText}
                lines={[
                  {
                    pick: (s) => s.received,
                    color: SERIES_COLOR.received,
                    label: "↓",
                  },
                  { pick: (s) => s.sent, color: SERIES_COLOR.sent, label: "↑" },
                ]}
              >
                <Spark
                  class="spark"
                  {history}
                  width={W}
                  height={H}
                  max={netMax}
                  lines={[
                    { key: "sent", pick: (s) => s.sent },
                    { key: "received", pick: (s) => s.received },
                  ]}
                />
              </ChartCursor>
              <div class="foot">↑ {up.value} {up.unit}</div>
            </div>
          {:else if id === "temp"}
            <div
              class="card"
              class:clickable={expandable}
              role="button"
              tabindex={expandable ? 0 : -1}
              onclick={() => open("temp")}
              onkeydown={(e) => openKey(e, "temp")}
            >
              <div class="card-head">
                <span class="label"
                  >{#if onReorder}<span class="drag-grip" aria-hidden="true"
                    ></span>{/if}<Thermometer class="size-3.5" />{$t(
                    "dash.temp",
                  )}</span
                >
                <span class="chip"
                  >{summary.count ? summary.count : $t("common.na")}</span
                >
              </div>
              {#if summary.cpuTemp || summary.gpuTemp}
                <div class="big">
                  {(summary.cpuTemp ?? summary.gpuTemp)?.value.toFixed(0)}<small
                    >°C {summary.cpuTemp ? "CPU" : "GPU"}</small
                  >
                </div>
                <ChartCursor
                  {history}
                  max={TEMP_MAX}
                  format={tempText}
                  lines={TEMP_LINES}
                >
                  <Spark
                    class="spark"
                    {history}
                    width={W}
                    height={H}
                    max={TEMP_MAX}
                    lines={[
                      { key: "gpu_temp", pick: (s) => s.gpu_temp },
                      { key: "cpu_temp", pick: (s) => s.cpu_temp },
                    ]}
                  />
                </ChartCursor>
                <div class="foot">
                  {[
                    summary.cpuTemp && summary.gpuTemp
                      ? `GPU ${formatSensor(summary.gpuTemp)}`
                      : "",
                    fansLine
                      ? compact
                        ? fansLine
                        : $t("dash.fans", { v: fansLine })
                      : summary.fan
                        ? $t("dash.fan", { v: formatSensor(summary.fan) })
                        : "",
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </div>
              {:else if summary.fan}
                <div class="big">{formatSensor(summary.fan)}</div>
                <div class="foot">{fansLine || summary.fan.name}</div>
              {:else if !offerSetup}
                <div class="big muted">—</div>
                <p class="note">
                  {compact ? $t("dash.noSensorShort") : $t("dash.noSensor")}
                </p>
              {/if}
              {#if offerSetup}
                <div class="big muted">—</div>
                <span class="enable"
                  >{setup === "update"
                    ? $t("dash.updateHelper")
                    : setup === "repair"
                      ? $t("dash.repair")
                      : $t("dash.enable")} ›</span
                >
              {/if}
            </div>
          {/if}
        {/each}
      </section>

      <section class="card procs" aria-label={$t("dash.topByMemory")}>
        <div class="proc-row head">
          <span>{$t("dash.topProcs")}</span><span class="num"
            >{$t("dash.memory")}</span
          ><span class="num">{$t("dash.cpuPct")}</span>
        </div>
        {#each topRows as p, i (p?.pid ?? `empty-${i}`)}
          {#if p}
            <div class="proc-row">
              <span class="ellipsis" title={p.command || p.name}>{p.name}</span>
              <span class="num">{formatGB(p.memory_usage, 2)}</span>
              <span class="num"
                >{p.cpu_usage == null ? "—" : p.cpu_usage.toFixed(1)}</span
              >
            </div>
          {:else}
            <div class="proc-row" aria-hidden="true"></div>
          {/if}
        {/each}
      </section>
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
          onclick={() => (windowMs = 60_000)}>{$t("dash.window1")}</button
        >
        <button
          class:active={windowMs === 120_000}
          onclick={() => (windowMs = 120_000)}>{$t("dash.window2")}</button
        >
      </div>
    </header>

    <section class="ov-keys" aria-label={$t("dash.cards")}>
      <button class="ov-key" onclick={() => open("cpu")}>
        <span class="ov-klabel"
          ><i class="ov-dot" style="background:var(--fob-cpu)"></i>CPU</span
        >
        <span class="ov-krow">
          <span class="ov-kvalue">{formatPercent(cpu, $t)}<small>%</small></span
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
            >{formatPercent(memPct, $t)}<small>%</small></span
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
        {#each trendDots as d, i (i)}
          {#if d.value != null}
            <span
              class="ov-enddot"
              style={`top:calc(${100 - d.value}% - 3px);background:${d.color}`}
            ></span>
          {/if}
        {/each}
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
            <Spark
              class="ov-minispark"
              {history}
              width={120}
              height={26}
              max={netDownMax}
              lines={[{ key: "received", pick: (s) => s.received }]}
            />
          </span>
          <span class="ov-netrow">
            <span class="ov-netlabel"
              ><ArrowUp class="size-3.5" />{$t("dash.up")}</span
            >
            <span class="ov-netvalue tabular-nums"
              >{up.value}<small>{up.unit}</small></span
            >
            <Spark
              class="ov-minispark"
              {history}
              width={120}
              height={26}
              max={netUpMax}
              lines={[{ key: "sent", pick: (s) => s.sent, solid: true }]}
            />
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
              <Spark
                class="ov-minispark"
                {history}
                width={120}
                height={26}
                max={TEMP_MAX}
                lines={[{ key: "cpu_temp", pick: (s) => s.cpu_temp }]}
              />
              <span class="ov-netvalue tabular-nums"
                >{summary.cpuTemp ? formatSensor(summary.cpuTemp) : "—"}</span
              >
            </span>
            <span class="ov-netrow ov-trow">
              <span class="ov-netlabel">GPU</span>
              <Spark
                class="ov-minispark"
                {history}
                width={120}
                height={26}
                max={TEMP_MAX}
                lines={[{ key: "gpu_temp", pick: (s) => s.gpu_temp }]}
              />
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
  .dash-header {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 20px;
    font-weight: 650;
  }
  .chips {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .chip-row {
    display: flex;
    gap: 6px;
    min-width: 0;
  }
  .chip-row > .chip {
    flex: none;
  }
  .chip-row > .chip.shrink {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .chip {
    font-size: 11.5px;
    line-height: 1;
    padding: 5px 8px;
    border-radius: 6px;
    background: color-mix(in oklab, var(--foreground) 8%, transparent);
    color: var(--muted-foreground);
    white-space: nowrap;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  .enable {
    align-self: flex-start;
    max-width: 100%;
    text-align: center;
    margin-top: 6px;
    font-size: 11px;
    font-weight: 600;
    line-height: 1.3;
    padding: 3px 9px;
    border-radius: 10px;
    color: #0b0f14;
    background: var(--green, #4ade80);
  }
  .card {
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 14px;
    padding: 12px 16px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    min-height: 132px;
  }
  .movable .card-head {
    cursor: grab;
  }
  .card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }
  .label {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    color: var(--muted-foreground);
  }
  .big {
    font-size: 28px;
    font-weight: 700;
    line-height: 1.1;
    font-variant-numeric: tabular-nums;
  }
  .big small {
    font-size: 13px;
    font-weight: 500;
    margin-left: 4px;
    color: var(--muted-foreground);
  }
  .muted {
    color: var(--muted-foreground);
  }
  .foot {
    margin-top: auto;
    font-size: 12px;
    color: var(--muted-foreground);
  }
  .note {
    font-size: 12px;
    line-height: 1.45;
    color: var(--muted-foreground);
    margin: 0;
  }
  .bars {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 36px;
  }
  .bars:has(.bar-group) {
    gap: 6px;
  }
  .bar-group {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 100%;
    min-width: 0;
  }
  .bar {
    flex: 1;
    min-width: 2px;
    border-radius: 2px;
    background: var(--chart-1);
    opacity: 0.85;
  }
  :global(svg.spark) {
    width: 100%;
    height: 36px;
    overflow: visible;
  }
  .track {
    height: 10px;
    border-radius: 999px;
    background: color-mix(in oklab, var(--foreground) 10%, transparent);
    overflow: hidden;
    margin: 12px 0 6px;
  }
  .fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--blue);
  }
  .legend {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--muted-foreground);
  }
  .dot {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
  }
  .dot.blue {
    background: var(--chart-1);
  }
  .dot.green {
    background: var(--chart-4);
    margin-left: 4px;
  }
  .ellipsis {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .procs {
    min-height: 0;
    gap: 0;
    padding: 6px 16px;
  }
  .proc-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 110px 70px;
    gap: 12px;
    padding: 6px 0;
    font-size: 13.5px;
    font-weight: 550;
  }
  .proc-row.head {
    font-size: 12.5px;
    font-weight: 500;
    color: var(--muted-foreground);
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .hidden {
    display: none;
  }
  .card.clickable {
    cursor: pointer;
    transition:
      border-color 120ms,
      background 120ms;
  }
  .card.clickable:hover,
  .card.clickable:focus-visible {
    border-color: color-mix(in oklab, var(--foreground) 30%, var(--border));
    outline: none;
  }
  .dash.compact {
    flex: none;
    overflow: visible;
    padding: 0;
    gap: var(--mini-gap, 8px);
    max-width: none;
  }
  .compact .chip {
    font-size: 10.5px;
    line-height: var(--mini-chipRow, 18px);
    height: var(--mini-chipRow, 18px);
    padding: 0 6px;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    box-sizing: border-box;
  }
  .compact .chips {
    gap: 4px;
    height: var(--mini-chips, 40px);
    overflow: hidden;
  }
  .compact .chip-row {
    gap: 4px;
  }
  .compact .grid {
    gap: var(--mini-cardGap, 8px);
    grid-auto-rows: var(--mini-card, 118px);
  }
  .compact .card {
    min-height: 0;
    height: var(--mini-card, 118px);
    box-sizing: border-box;
    overflow: hidden;
    padding: 10px 11px;
    gap: 4px;
    border-radius: 12px;
  }
  .compact .grid .foot {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .compact .grid .note {
    white-space: normal;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
  .compact .label {
    font-size: 12px;
    white-space: nowrap;
  }
  .compact .big {
    font-size: 22px;
  }
  .compact .big small {
    font-size: 11px;
    margin-left: 3px;
  }
  .compact .bars,
  .compact :global(svg.spark) {
    height: 26px;
  }
  .compact .track {
    height: 8px;
    margin: 9px 0 5px;
  }
  .compact .foot,
  .compact .note {
    font-size: 11px;
  }
  .compact .card-head .chip {
    max-width: 92px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .compact .legend {
    font-size: 10.5px;
    gap: 4px;
  }
  .compact .procs {
    padding: var(--mini-procPad, 4px) 11px;
    box-sizing: border-box;
    height: var(--mini-procs, 169px);
    gap: 0;
    overflow: hidden;
  }
  .compact .proc-row {
    grid-template-columns: minmax(0, 1fr) 72px 44px;
    gap: 8px;
    padding: 0;
    height: var(--mini-procRow, 27px);
    align-items: center;
    font-size: 12.5px;
  }
  .compact .proc-row.head {
    height: var(--mini-procHead, 24px);
    font-size: 11.5px;
  }

  /* ---- Aurora overview (main window) ---- */
  .overview {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 22px;
    padding: 22px 38px 30px;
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
    flex: none;
  }
  .ov-title {
    display: inline-flex;
    align-items: center;
    white-space: nowrap;
  }
  .ov-title {
    font-size: 25px;
    font-weight: 660;
    letter-spacing: -0.04em;
    padding: 4px 8px;
    margin-left: -8px;
    border-radius: 8px;
  }
  .ov-title:hover {
    background: color-mix(in oklab, var(--foreground) 6%, transparent);
  }
  .ov-times {
    display: flex;
    gap: 8px;
  }
  .ov-times button {
    height: 34px;
    padding: 0 13px;
    border-radius: 8px;
    font-size: 13px;
    font-weight: 560;
    color: var(--muted-foreground);
  }
  .ov-times button:hover {
    color: var(--foreground);
    background: color-mix(in oklab, var(--foreground) 6%, transparent);
  }
  .ov-times button.active {
    background: var(--card);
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
    background: var(--border);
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
    font-size: 45px;
    font-weight: 590;
    letter-spacing: -0.045em;
    line-height: 1.15;
    font-variant-numeric: tabular-nums;
    margin-top: 4px;
  }
  .ov-kvalue small {
    font-size: 20px;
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
    flex: none;
    padding-right: 42px;
  }
  .ov-trend {
    position: relative;
    height: 240px;
  }
  :global(svg.ov-spark) {
    width: 100%;
    height: 240px;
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
    right: 0;
    font-size: 10px;
    color: var(--muted-foreground);
    pointer-events: none;
  }
  .ov-enddot {
    position: absolute;
    right: -3px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    pointer-events: none;
    box-shadow: 0 0 0 2px var(--background);
  }
  .ov-xaxis {
    display: flex;
    justify-content: space-between;
    font-size: 11px;
    color: var(--muted-foreground);
    margin-top: 6px;
  }
  .ov-bottom {
    display: grid;
    grid-template-columns: 1fr 1fr 1.95fr;
    flex: none;
    align-items: stretch;
    border-top: 1px solid var(--border);
    padding-top: 18px;
  }
  .ov-col {
    display: flex;
    flex-direction: column;
    gap: 0;
    min-width: 0;
  }
  .ov-col + .ov-col {
    border-left: 1px solid var(--border);
    padding-left: 22px;
    margin-left: 22px;
  }
  .ov-block {
    display: flex;
    flex-direction: column;
    gap: 10px;
    text-align: left;
    padding: 0;
    min-width: 0;
    width: 100%;
  }
  .ov-col > .ov-block + .ov-block {
    border-top: 1px solid var(--border);
    margin-top: 16px;
    padding-top: 16px;
  }
  button.ov-block:hover {
    color: var(--foreground);
  }
  .ov-h {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 13px;
    font-weight: 590;
    color: var(--muted-foreground);
    width: 100%;
  }
  .ov-mount {
    margin-left: auto;
    font-weight: 400;
  }
  .ov-netrow {
    display: flex;
    align-items: center;
    gap: 8px;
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
    font-weight: 590;
    flex: none;
    min-width: 72px;
    font-size: 20px;
    letter-spacing: -0.02em;
  }
  .ov-netvalue small {
    font-size: 12px;
    font-weight: 500;
    color: var(--muted-foreground);
    margin-left: 5px;
    letter-spacing: 0;
  }
  .ov-trow .ov-netvalue {
    margin-left: auto;
    font-size: 14px;
  }
  :global(svg.ov-minispark) {
    width: 120px;
    height: 26px;
    margin-left: auto;
    flex: none;
  }
  .ov-storagevalue {
    font-size: 22px;
    font-weight: 620;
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
    font-size: 13px;
    padding: 5px 8px;
    border-radius: 8px;
    font-variant-numeric: tabular-nums;
  }
  button.ov-proc:hover {
    background: color-mix(in oklab, var(--foreground) 6%, transparent);
  }
  .ov-proc-head {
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
