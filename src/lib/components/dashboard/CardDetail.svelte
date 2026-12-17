<script lang="ts">
  import Spark from "$lib/components/charts/Spark.svelte";
  import { SERIES_COLOR } from "$lib/utils/chart-style.js";
  import CoreGrid from "$lib/components/stats/CoreGrid.svelte";
  import { cpuGroups } from "$lib/utils/cpu-groups.js";
  import type {
    GpuDevice,
    NetApp,
    ResourceSample,
    Sensor,
    SystemStats,
    ThrottleReport,
  } from "$lib/types";
  import type { DetailKind } from "./detail";
  import {
    averageCpu,
    chartMax,
    formatGB,
    formatPercent,
    formatRate,
    formatSensor,
    groupByHardware,
    fanGroups,
    byKind,
    sensorSummary,
    setupState,
    mergeNetApps,
    sortedNetRows,
    series,
    voltageCardRows,
  } from "$lib/utils/dashboard.js";
  import {
    ChevronLeft,
    ChevronRight,
    LayoutGrid,
    HeartPulse,
  } from "@lucide/svelte";
  import ChartCursor from "$lib/components/charts/ChartCursor.svelte";
  import { percentText as pct1 } from "$lib/utils/chart-cursor.js";
  import SensorSetup from "./SensorSetup.svelte";
  import TauCetiMark from "../TauCetiMark.svelte";
  import DiskHealth from "./DiskHealth.svelte";
  import { sensorSetup } from "$lib/stores/sensorSetup";
  import { locale, t } from "$lib/i18n";
  import { engineLabel, engineTitle } from "$lib/utils/gpu-engines.js";

  type Row = {
    pid: number;
    name: string;
    cpu_usage: number | null;
    memory_usage: number;
    gpu_usage?: number | null;
  };
  export let kind: DetailKind;
  export let systemStats: SystemStats;
  export let gpus: GpuDevice[] = [];
  export let history: ResourceSample[] = [];
  export let sensors: Sensor[] = [];
  export let throttle: ThrottleReport | null = null;
  export let sources: string[] = [];
  export let commit: [number, number] | null = null;
  /** Per-process network rates from the sensor helper; null without it. */
  export let netApps: NetApp[] | null = null;
  export let lists: { cpu: Row[]; gpu: Row[]; memory: Row[] };
  export let compact = false;
  /** Inside the Aurora drawer the shell draws its own header and footer. */
  export let embedded = false;
  /** Storage drawer: jump to the dedicated disk-health drawer. */
  export let onOpenDiskHealth: (() => void) | null = null;
  export let onBack: () => void;
  export let onSpace: (() => void) | null = null;

  $: title = $t(`detail.${kind}`);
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
  const W = 300;
  const H = 70;
  $: n = compact ? 8 : 10;
  $: cores = systemStats.cpu_usage;
  $: coreGroups = cpuGroups(systemStats.cpu_topology, cores);
  $: memoryKind = (kind: string) =>
    kind === "shared"
      ? $t("gpu.kindShared")
      : kind === "dedicated"
        ? $t("gpu.kindDedicated")
        : $t("gpu.kindUnknown");
  $: netMax = chartMax([series(history, "received"), series(history, "sent")]);
  $: interfaces = [...systemStats.details.interfaces]
    .filter((i) => i.received_total + i.sent_total > 0)
    .sort(
      (a, b) =>
        (b.received ?? 0) +
          (b.sent ?? 0) -
          ((a.received ?? 0) + (a.sent ?? 0)) ||
        b.received_total - a.received_total,
    );
  $: volumes = [...systemStats.details.volumes].sort((a, b) =>
    a.mount.localeCompare(b.mount),
  );
  let netRows = new Map();
  $: if (kind === "network" && netApps)
    netRows = mergeNetApps(netRows, netApps, Date.now());
  $: appSlots = compact ? 7 : 12;
  $: shownInterfaces = compact ? interfaces.slice(0, 2) : interfaces;
  $: appRows = sortedNetRows(netRows).slice(0, appSlots);
  $: appMax = Math.max(1, ...appRows.map((r) => Math.max(r.rx, r.tx)));
  $: summary = sensorSummary(sensors);
  $: fans = fanGroups(sensors);
  $: voltageRows = voltageCardRows(sensors).map((row) => ({
    key: row.key,
    label: voltageLabel(row.key),
    value: row.value,
  }));
  /** One voltage reading's text (a row only exists when its reading does). */
  function voltText(value: number) {
    return formatSensor({ kind: "voltage", value });
  }
  /** Card label for one voltage row. */
  function voltageLabel(key: string) {
    return key === "vcore"
      ? $t("details.voltageVcore")
      : key === "cpuCore"
        ? $t("details.voltageCpuCore")
        : key === "p"
          ? $t("details.voltageP")
          : $t("details.voltageE");
  }
  /** The GPU's specs line: memory, temperature, fan. */
  function gpuSpecs(g: GpuDevice) {
    const parts = [
      g.memory_total
        ? `${g.memory_used != null ? formatGB(g.memory_used, 1) + " / " : ""}${formatGB(g.memory_total, 0)} ${memoryKind(g.memory_kind)}`
        : memoryKind(g.memory_kind),
    ];
    if (g.temperature != null) parts.push(`${g.temperature.toFixed(0)} °C`);
    if (g.fan_percent != null)
      parts.push($t("detail.fanPct", { v: g.fan_percent.toFixed(0) }));
    return parts.join(" · ");
  }
  $: cpuModel = systemStats.details.identity.cpu_model ?? "";
  $: coresText = $t("detail.coresThreads", {
    c: systemStats.details.identity.physical_cores ?? "?",
    n: cores.length,
  });
  $: groups = groupByHardware(
    sensors.filter((s) => s.kind !== "fan" && s.kind !== "voltage"),
  );
  $: memAvail = systemStats.memory_total - systemStats.memory_used;
  const pct = (part: number, total: number) =>
    total > 0 ? Math.min(100, Math.max(0, (part / total) * 100)) : 0;
  const gpuPick = (id: string) => (s: ResourceSample) => s.gpus?.[id] ?? null;
  const rate = (v: number | null | undefined) => {
    const r = formatRate(v);
    return `${r.value} ${r.unit}`.trim();
  };
</script>

{#snippet detailHead(
  model: string,
  sub: string,
  cols: { label: string; value: string }[],
)}
  <div class="head-block">
    <div class="hb-top">
      <span class="model" title={model}>{model}</span>
      <span class="muted" title={sub}>{sub}</span>
    </div>
    <div class="hb-reads">
      {#each cols as c, i (i)}
        <span class="hb-read">
          <span class="hb-label">{c.label}</span>
          <span class="hb-value">{c.value}</span>
        </span>
      {/each}
    </div>
  </div>
{/snippet}

<section
  class="detail"
  class:compact
  class:embedded
  aria-label={$t("detail.aria", { title })}
>
  {#if !embedded}
    <header class="head">
      <button class="back" onclick={onBack} aria-label={$t("detail.backAria")}
        ><ChevronLeft class="size-4" />{$t("detail.back")}</button
      >
      <h2>{title}</h2>
    </header>
  {/if}

  {#if kind === "cpu"}
    <div class="panel">
      {@render detailHead(cpuModel, coresText, [
        {
          label: $t("detail.usage"),
          value: `${formatPercent(averageCpu(cores), $t)}%`,
        },
        {
          label: $t("detail.frequency"),
          value:
            systemStats.cpu_clock != null
              ? `${(systemStats.cpu_clock / 1000).toFixed(2)} GHz`
              : "—",
        },
        {
          label: $t("details.cpuPower"),
          value: summary.cpuPower
            ? `${summary.cpuPower.value.toFixed(1)} W`
            : "—",
        },
      ])}
      <ChartCursor
        {history}
        max={100}
        format={pct1}
        lines={[{ pick: (s) => s.cpu, color: SERIES_COLOR.cpu }]}
      >
        <Spark
          class="graph"
          dot="main"
          {history}
          width={W}
          height={H}
          max={100}
          lines={[{ key: "cpu", pick: (s) => s.cpu }]}
        />
      </ChartCursor>
      <CoreGrid usage={cores} where="detail" groups={coreGroups} />
    </div>
    {#if voltageRows.length}
      <div class="panel">
        <div class="list-head">
          <span class="lh"
            ><TauCetiMark /><span>{$t("details.voltages")}</span></span
          >
        </div>
        {#each voltageRows as row (row.key)}
          <div class="item">
            <span class="name" title={$t(`voltage.tip.${row.key}`)}
              >{row.label}</span
            ><span class="num">{voltText(row.value)}</span>
          </div>
        {/each}
      </div>
    {/if}
    <div class="panel">
      <div class="list-head">
        <span class="lh"
          ><TauCetiMark /><span>{$t("throttle.title")}</span></span
        >
      </div>
      {#if throttle?.supported}
        <div class="item">
          <span class="name">{$t("throttle.tjmaxDistance")}</span><span
            class="num"
            >{throttle.distanceToTjMax == null
              ? "—"
              : `${throttle.distanceToTjMax} °C`}</span
          >
        </div>
      {:else}
        <p class="note">{$t("throttle.unsupported")}</p>
      {/if}
    </div>
    <div class="panel">
      <div class="list-head">
        <span class="lh"
          ><TauCetiMark /><span>{$t("detail.topProcs")}</span></span
        ><span>% CPU</span>
      </div>
      {#each lists.cpu.slice(0, n) as p (p.pid)}
        <div class="item">
          <span class="name">{p.name}</span><span class="num"
            >{p.cpu_usage == null ? "—" : p.cpu_usage.toFixed(1)}</span
          >
        </div>
      {/each}
    </div>
  {:else if kind === "gpu"}
    {#each gpus as g (g.id)}
      <div class="panel">
        {@render detailHead(g.name, gpuSpecs(g), [
          {
            label: $t("detail.usage"),
            value: `${formatPercent(g.utilization, $t)}%`,
          },
          {
            label: $t("detail.frequency"),
            value:
              g.core_clock_mhz != null
                ? `${(g.core_clock_mhz / 1000).toFixed(2)} GHz`
                : "—",
          },
          {
            label: $t("gpu.power"),
            value:
              g.power_watts != null ? `${g.power_watts.toFixed(0)} W` : "—",
          },
          {
            label: $t("detail.vram"),
            value:
              g.memory_used != null && g.memory_total != null
                ? `${formatGB(g.memory_used, 1)} / ${formatGB(g.memory_total, 0)}`
                : "—",
          },
        ])}
        <ChartCursor
          {history}
          max={100}
          format={pct1}
          lines={[{ pick: gpuPick(g.id), color: SERIES_COLOR.gpu }]}
        >
          <Spark
            class="graph"
            dot="main"
            {history}
            width={W}
            height={H}
            max={100}
            lines={[{ key: "gpu", pick: gpuPick(g.id) }]}
          />
        </ChartCursor>
        {#each g.engines ?? [] as [engine, load]}
          <div class="meter">
            <span
              class="label"
              data-engine={engine}
              title={engineTitle(engine, $t)}
              >{engineLabel(engine, $locale)}</span
            >
            <div class="track"><span style={`width:${load}%`}></span></div>
            <span class="num">{load.toFixed(0)}%</span>
          </div>
        {/each}
      </div>
    {:else}
      <p class="note">{$t("detail.noGpu")}</p>
    {/each}
    <div class="panel">
      <div class="list-head">
        <span class="lh"
          ><TauCetiMark /><span>{$t("detail.topProcs")}</span></span
        ><span>{$t("detail.gpuPct")}</span>
      </div>
      {#each lists.gpu.slice(0, n) as p (p.pid)}
        <div class="item">
          <span class="name">{p.name}</span><span class="num"
            >{p.gpu_usage?.toFixed(1)}</span
          >
        </div>
      {:else}
        <p class="note">{$t("detail.noGpuProcs")}</p>
      {/each}
    </div>
  {:else if kind === "memory"}
    <div class="panel">
      <div class="row">
        <span class="big"
          >{formatPercent(
            pct(systemStats.memory_used, systemStats.memory_total),
          )}<small>%</small></span
        >
      </div>
      <ChartCursor
        {history}
        max={100}
        format={pct1}
        lines={[{ pick: (s) => s.memory, color: SERIES_COLOR.memory }]}
      >
        <Spark
          class="graph"
          dot="main"
          {history}
          width={W}
          height={H}
          max={100}
          lines={[{ key: "memory", pick: (s) => s.memory }]}
        />
      </ChartCursor>
      <div class="kv">
        <span>{$t("detail.used")}</span><span
          >{formatGB(systemStats.memory_used, 2)}</span
        >
      </div>
      <div class="kv">
        <span>{$t("detail.available")}</span><span>{formatGB(memAvail, 2)}</span
        >
      </div>
      <div class="kv">
        <span>{$t("detail.total")}</span><span
          >{formatGB(systemStats.memory_total, 1)}</span
        >
      </div>
      {#if commit}
        <div class="kv">
          <span>{$t("detail.committed")}</span><span
            >{formatGB(commit[0], 1)} / {formatGB(commit[1], 1)}</span
          >
        </div>
      {/if}
      {#if systemStats.details.swap_total > 0}
        <div class="kv">
          <span>{commit ? $t("detail.pageFile") : $t("detail.swap")}</span><span
            >{formatGB(systemStats.details.swap_used, 1)} / {formatGB(
              systemStats.details.swap_total,
              1,
            )}</span
          >
        </div>
      {/if}
    </div>
    <div class="panel">
      <div class="list-head">
        <span class="lh"
          ><TauCetiMark /><span>{$t("detail.topProcs")}</span></span
        ><span>{$t("detail.memory")}</span>
      </div>
      {#each lists.memory.slice(0, n) as p (p.pid)}
        <div class="item">
          <span class="name">{p.name}</span><span class="num"
            >{formatGB(p.memory_usage, 2)}</span
          >
        </div>
      {/each}
    </div>
  {:else if kind === "storage"}
    {#if onSpace}<button class="space-link" onclick={onSpace}
        ><LayoutGrid class="size-3.5" />{$t("space.title")}<ChevronRight
          class="ml-auto size-3.5"
        /></button
      >{/if}
    {#if onOpenDiskHealth}<button class="space-link" onclick={onOpenDiskHealth}
        ><HeartPulse class="size-3.5" />{$t("detail.diskHealth")}<ChevronRight
          class="ml-auto size-3.5"
        /></button
      >{/if}
    <div class="panel">
      {#each volumes as v (v.mount)}
        <div class="drive">
          <div class="row">
            <span class="name strong">{v.mount}</span>
            <span class="muted small"
              >{$t("detail.freeOf", {
                free: formatGB(v.available, 0),
                total: formatGB(v.total, 0),
              })}</span
            >
          </div>
          <div class="track wide">
            <span style={`width:${pct(v.total - v.available, v.total)}%`}
            ></span>
          </div>
          <div class="muted small">
            {v.name || v.file_system}{v.file_system && v.name
              ? ` · ${v.file_system}`
              : ""}{v.read_only ? ` · ${$t("detail.readOnly")}` : ""}
          </div>
        </div>
      {:else}
        <p class="note">{$t("detail.noDrives")}</p>
      {/each}
    </div>
    {#if !compact && !embedded}<DiskHealth />{/if}
  {:else if kind === "network"}
    <div class="panel">
      <div class="row rates">
        <div>
          <span class="muted small"
            ><i class="dot blue"></i>{$t("detail.download")}</span
          >
          <div class="big">{rate(systemStats.network_rx_bytes)}</div>
        </div>
        <div>
          <span class="muted small"
            ><i class="dot green"></i>{$t("detail.upload")}</span
          >
          <div class="big">{rate(systemStats.network_tx_bytes)}</div>
        </div>
      </div>
      <ChartCursor
        {history}
        max={netMax}
        format={rate}
        lines={[
          { pick: (s) => s.received, color: SERIES_COLOR.received, label: "↓" },
          { pick: (s) => s.sent, color: SERIES_COLOR.sent, label: "↑" },
        ]}
      >
        <Spark
          class="graph"
          dot="main"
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
    </div>
    {#if netApps}
      <div class="panel">
        <div class="list-head apps-head">
          <span class="lh"><TauCetiMark /><span>{$t("detail.app")}</span></span
          ><span><i class="dot blue"></i>↓</span><span
            ><i class="dot green"></i>↑</span
          >
        </div>
        {#each appRows as app (app.name)}
          <div class="item app" class:idle={app.rx + app.tx === 0}>
            <span class="name" title={app.name}>{app.name}</span>
            <span class="num">{rate(app.rx)}</span>
            <span class="num">{rate(app.tx)}</span>
            <div class="bars">
              <i class="bar blue" style:width={`${pct(app.rx, appMax)}%`}></i>
              <i class="bar green" style:width={`${pct(app.tx, appMax)}%`}></i>
            </div>
          </div>
        {/each}
        {#if !appRows.length}
          <p class="note">{$t("detail.noAppTraffic")}</p>
        {/if}
        {#each { length: Math.max(0, appSlots - Math.max(1, appRows.length)) } as _}
          <div class="item app slot" aria-hidden="true">
            <span class="name">&nbsp;</span>
            <div class="bars"><i class="bar"></i><i class="bar"></i></div>
          </div>
        {/each}
      </div>
    {:else}
      <div class="panel">
        <p class="note">
          {$t("detail.perAppNeedsHelper")}
          {#if setupState($sensorSetup) === "ready"}{$t(
              "detail.waitingHelper",
            )}{/if}
        </p>
      </div>
      <SensorSetup status={$sensorSetup} />
    {/if}
    <div class="panel">
      <div class="list-head">
        <span class="lh"
          ><TauCetiMark /><span>{$t("detail.adapter")}</span></span
        ><span>↓ / ↑</span>
      </div>
      {#each shownInterfaces as i (i.name)}
        <div class="item">
          <span class="name">{i.name}</span><span class="num"
            >{rate(i.received)} / {rate(i.sent)}</span
          >
        </div>
      {:else}
        <p class="note">{$t("detail.noAdapters")}</p>
      {/each}
    </div>
  {:else if kind === "temp"}
    <SensorSetup status={$sensorSetup} />
    {#if summary.cpuTemp || summary.gpuTemp}
      <div class="panel">
        <div class="temps">
          {#each [summary.cpuTemp, summary.gpuTemp] as reading, i}
            {#if reading}
              <div class="temp">
                <span class="muted"
                  >{i === 0 ? "CPU" : "GPU"} · {reading.name}</span
                >
                <span class="big"
                  >{reading.value.toFixed(0)}<small>°C</small></span
                >
              </div>
            {/if}
          {/each}
        </div>
        <ChartCursor
          {history}
          max={TEMP_MAX}
          format={tempText}
          lines={TEMP_LINES}
        >
          <Spark
            class="graph"
            dot="main"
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
      </div>
    {/if}
    {#if fans.length}
      <div class="panel">
        {#each fans as group (group.hardware)}
          <div class="list-head">
            <span class="lh"
              ><TauCetiMark /><span
                >{$t("detail.fansOf", { hw: group.hardware })}</span
              ></span
            ><span>{$t("detail.rpm")}</span>
          </div>
          {#each group.fans as f (f.id || f.name)}
            <div class="item">
              <span class="name">{f.name}</span><span
                class="num"
                class:muted={f.value <= 0}
                >{f.value > 0
                  ? Math.round(f.value)
                  : $t("detail.fanStopped")}</span
              >
            </div>
          {/each}
        {/each}
      </div>
    {/if}
    {#each groups as group (group.hardware)}
      <div class="panel">
        <div class="list-head">
          <span class="lh"><TauCetiMark /><span>{group.hardware}</span></span>
        </div>
        {#each byKind(group.sensors) as s (s.id || `${s.kind}:${s.name}`)}
          <div class="item">
            <span class="name"
              >{s.name}{s.kind === "control"
                ? ` ${$t("detail.duty")}`
                : ""}</span
            ><span class="num">{formatSensor(s)}</span>
          </div>
        {/each}
      </div>
    {/each}
    {#if !sensors.length}
      <div class="panel">
        <p class="note">
          {setupState($sensorSetup) !== "none"
            ? $t("detail.untilThen")
            : $t("detail.noReadings")}
        </p>
      </div>
    {/if}
    {#if sources.length}
      <p class="note">{$t("detail.source", { v: sources.join(", ") })}</p>
    {/if}
  {/if}
</section>

<style>
  .apps-head,
  .item.app {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 5.5rem 5.5rem;
    gap: 0 8px;
    align-items: baseline;
  }
  .apps-head span:not(:first-child) {
    text-align: right;
  }
  .app .num {
    text-align: right;
  }
  .app.idle {
    opacity: 0.55;
  }
  .app.slot {
    visibility: hidden;
  }
  .bars {
    grid-column: 1 / -1;
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin-top: 2px;
  }
  .bar {
    display: block;
    height: 2px;
    border-radius: 1px;
  }
  .bar.blue {
    background: var(--blue);
  }
  .bar.green {
    background: var(--green);
  }
  .detail {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .head h2 {
    font-size: 15px;
    font-weight: 650;
    margin: 0;
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    font-size: 12px;
    padding: 4px 8px 4px 4px;
    border-radius: 8px;
    background: color-mix(in oklab, var(--foreground) 8%, transparent);
    color: var(--foreground);
  }
  .back:hover {
    background: color-mix(in oklab, var(--foreground) 14%, transparent);
  }
  .panel {
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
    min-width: 0;
  }
  .head-block {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .head-block .model {
    font-size: 12.5px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .head-block .muted {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rates {
    justify-content: flex-start;
    gap: 28px;
  }
  .big {
    font-size: 26px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .big small {
    font-size: 12px;
    margin-left: 3px;
    color: var(--muted-foreground);
  }
  .muted {
    color: var(--muted-foreground);
  }
  .small,
  .muted {
    font-size: 11.5px;
  }
  .strong {
    font-weight: 600;
    font-size: 13px;
  }
  .temps {
    display: flex;
    gap: 16px;
  }
  .temp {
    display: flex;
    flex-direction: column;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }
  .temp .muted {
    font-size: 11.5px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  :global(svg.graph) {
    width: 100%;
    height: 70px;
    border-radius: 6px;
    background: color-mix(in oklab, var(--foreground) 4%, transparent);
  }
  .dot {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    margin-right: 5px;
  }
  .dot.blue {
    background: var(--chart-1);
  }
  .dot.green {
    background: var(--chart-4);
  }
  .space-link {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 8px 12px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: color-mix(
      in oklab,
      var(--card) calc(var(--mini-alpha, 1) * 100%),
      transparent
    );
    font-size: 12.5px;
    font-weight: 600;
  }
  .space-link:hover {
    background: color-mix(
      in oklab,
      var(--primary) 10%,
      color-mix(
        in oklab,
        var(--card) calc(var(--mini-alpha, 1) * 100%),
        transparent
      )
    );
  }
  .list-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--muted-foreground);
    --mark-width: 15px;
  }
  .lh {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  /* Embedded (drawer) mode: frameless flow sections split by hairlines. */
  .detail.embedded .panel {
    background: transparent;
    border: 0;
    border-radius: 0;
    padding: 0;
  }
  .detail.embedded .panel + .panel {
    border-top: 1px solid var(--border);
    margin-top: 16px;
    padding-top: 16px;
  }
  .hb-top {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
    min-width: 0;
  }
  .hb-reads {
    display: flex;
    margin-top: 10px;
  }
  .hb-read {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .hb-read + .hb-read {
    border-left: 1px solid var(--border);
    padding-left: 18px;
    margin-left: 18px;
  }
  .hb-label {
    font-size: 12px;
    color: var(--muted-foreground);
    white-space: nowrap;
  }
  .hb-value {
    font-size: 26px;
    font-weight: 620;
    letter-spacing: -0.03em;
    font-variant-numeric: tabular-nums;
  }
  .item {
    display: flex;
    justify-content: space-between;
    gap: 10px;
    font-size: 12.5px;
    padding: 2px 0;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .num {
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .kv {
    display: flex;
    justify-content: space-between;
    font-size: 12.5px;
  }
  .kv span:first-child {
    color: var(--muted-foreground);
  }
  .meter {
    display: grid;
    grid-template-columns: 90px 1fr 36px;
    align-items: center;
    gap: 8px;
    font-size: 11.5px;
  }
  .meter .label {
    color: var(--muted-foreground);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meter .num {
    text-align: right;
  }
  .track {
    height: 6px;
    border-radius: 999px;
    background: color-mix(in oklab, var(--foreground) 10%, transparent);
    overflow: hidden;
  }
  .track.wide {
    height: 8px;
  }
  .track span {
    display: block;
    height: 100%;
    background: var(--blue);
    border-radius: 999px;
  }
  .meter .track span {
    background: var(--peach);
  }
  .drive {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 4px 0;
  }
  .note {
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--muted-foreground);
    margin: 0;
  }
  .compact .big {
    font-size: 22px;
  }
  .compact :global(svg.graph) {
    height: 56px;
  }
</style>
