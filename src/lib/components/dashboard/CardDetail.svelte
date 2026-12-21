<script lang="ts">
  // winperf: the nine-kind detail body, rebuilt to the Aurora reference:
  // hairline-split sections, three-column hero readings, smooth trend with
  // axis labels, tile/card grids and the shared ring + ranking blocks. All
  // numbers come from the real snapshot; anything unavailable stays a
  // dash or an honest note — never a fabricated reading.
  import Spark from "$lib/components/charts/Spark.svelte";
  import ChartCursor from "$lib/components/charts/ChartCursor.svelte";
  import { percentText as pct1 } from "$lib/utils/chart-cursor.js";
  import { SERIES_COLOR } from "$lib/utils/chart-style.js";
  import DonutRing from "./DonutRing.svelte";
  import ProcRank from "./ProcRank.svelte";
  import SensorSetup from "./SensorSetup.svelte";
  import TauCetiMark from "../TauCetiMark.svelte";
  import { cpuGroups } from "$lib/utils/cpu-groups.js";
  import type {
    GpuDevice,
    NetApp,
    ResourceSample,
    Sensor,
    SystemStats,
    ThrottleReport,
    PhysicalDisk,
    DiskHealthReport,
  } from "$lib/types";
  import type { DetailKind } from "./detail";
  import {
    averageCpu,
    chartMax,
    formatGB,
    formatStorage,
    splitStorage,
    STORAGE_TB_THRESHOLD,
    formatPercent,
    formatRate,
    formatSensor,
    groupByHardware,
    fanGroups,
    sensorSummary,
    setupState,
    mergeNetApps,
    sortedNetRows,
    series,
    voltageCardRows,
    windowPeak,
  } from "$lib/utils/dashboard.js";
  import {
    watchDiskHealth,
    diskAlert,
    BUS_NAMES,
  } from "$lib/utils/disk-health.js";
  import { invoke } from "@tauri-apps/api/core";
  import {
    ChevronLeft,
    ArrowUpRight,
    Wifi,
    Network,
    Check,
  } from "@lucide/svelte";
  import { sensorSetup } from "$lib/stores/sensorSetup";
  import { locale, t } from "$lib/i18n";
  import { engineLabel, engineTitle } from "$lib/utils/gpu-engines.js";

  /** Per-kind foreground accent. The global --accent is shadcn's hover
   * background, so detail text reads a dedicated variable instead; the mini
   * window has no AuroraDrawer to override it. */
  const ACCENT: Record<string, string> = {
    cpu: "var(--fob-cpu)",
    gpu: "var(--fob-gpu)",
    memory: "var(--fob-memory)",
    storage: "var(--fob-io)",
    network: "var(--fob-cpu)",
    temp: "var(--fob-temperature)",
    system: "var(--fob-neutral, var(--fob-cpu))",
    process: "var(--fob-cpu)",
  };

  type Row = {
    pid: number;
    name: string;
    cpu_usage: number | null;
    memory_usage: number;
    gpu_usage?: number | null;
    /** Carried through to ProcRank so real exe icons resolve. */
    start_time?: number;
  };
  let {
    kind,
    systemStats,
    gpus = [],
    history = [],
    sensors = [],
    throttle = null,
    sources = [],
    commit = null,
    netApps = null,
    lists,
    compact = false,
    /** Inside the Aurora drawer the shell draws its own header and footer. */
    embedded = false,
    onOpenDiskHealth = null,
    onBack,
    onSpace = null,
    /** Ranking row click / "view all": jump into the process drawer / page. */
    onOpenProcess = null,
    onShowAll = null,
  }: {
    kind: DetailKind;
    systemStats: SystemStats;
    gpus?: GpuDevice[];
    history?: ResourceSample[];
    sensors?: Sensor[];
    throttle?: ThrottleReport | null;
    sources?: string[];
    commit?: [number, number] | null;
    netApps?: NetApp[] | null;
    lists: { cpu: Row[]; gpu: Row[]; memory: Row[] };
    compact?: boolean;
    embedded?: boolean;
    onOpenDiskHealth?: (() => void) | null;
    onBack: () => void;
    onSpace?: (() => void) | null;
    onOpenProcess?: ((pid: number) => void) | null;
    onShowAll?: (() => void) | null;
  } = $props();

  const title = $derived($t(`detail.${kind}`));
  const TEMP_MAX = 100;
  const tempText = (v: number) => `${v.toFixed(0)} °C`;
  const W = 300;
  const H = $derived(compact ? 56 : 70);
  const cores = $derived(systemStats.cpu_usage);
  const coreGroups = $derived(cpuGroups(systemStats.cpu_topology, cores) ?? []);
  const pct = (part: number, total: number) =>
    total > 0 ? Math.min(100, Math.max(0, (part / total) * 100)) : 0;
  const rate = (v: number | null | undefined) => {
    const r = formatRate(v);
    return `${r.value} ${r.unit}`.trim();
  };
  /** Big storage readings follow the disk total's unit: TB past 10 000 GB. */
  const storageTB = $derived(
    systemStats.disk_total_bytes > STORAGE_TB_THRESHOLD,
  );
  /** Storage split into number + unit for the big readings. */
  const gbSplit = (bytes: number, digits = 2) =>
    splitStorage(bytes, digits, storageTB);
  const gpuPick = (id: string) => (s: ResourceSample) => s.gpus?.[id] ?? null;

  // ---- CPU ----------------------------------------------------------
  const memAvail = $derived(systemStats.memory_total - systemStats.memory_used);
  const voltageRows = $derived(
    voltageCardRows(sensors).map((row) => ({
      key: row.key,
      label: voltageLabel(row.key),
      value: row.value,
    })),
  );
  function voltText(value: number) {
    return formatSensor({ kind: "voltage", value });
  }
  function voltageLabel(key: string) {
    return key === "vcore"
      ? $t("details.voltageVcore")
      : key === "cpuCore"
        ? $t("details.voltageCpuCore")
        : key === "p"
          ? $t("details.voltageP")
          : $t("details.voltageE");
  }
  const cpuModel = $derived(systemStats.details.identity.cpu_model ?? "");
  const coresText = $derived(
    $t("detail.coresThreads", {
      c: systemStats.details.identity.physical_cores ?? "?",
      n: cores.length,
    }),
  );
  const summary = $derived(sensorSummary(sensors));
  const throttleOk = $derived(
    throttle?.supported === true &&
      !throttle.thermal &&
      !throttle.prochot &&
      !throttle.package,
  );
  const throttleBad = $derived(
    throttle?.supported === true &&
      (throttle.thermal || throttle.prochot || throttle.package),
  );

  // ---- GPU ----------------------------------------------------------
  function memoryKind(k: string) {
    return k === "shared"
      ? $t("gpu.kindShared")
      : k === "dedicated"
        ? $t("gpu.kindDedicated")
        : $t("gpu.kindUnknown");
  }
  const enginesBusy = $derived((g: GpuDevice) => {
    const list = g.engines ?? [];
    let best: [string, number] | null = null;
    for (const e of list) if (!best || e[1] > best[1]) best = e;
    return best;
  });

  // ---- storage ------------------------------------------------------
  const volumes = $derived(
    [...systemStats.details.volumes].sort((a, b) =>
      a.mount.localeCompare(b.mount),
    ),
  );
  const storMax = $derived(
    chartMax([series(history, "disk_read"), series(history, "disk_write")]),
  );
  const TONE = [
    "var(--fob-io)",
    "var(--fob-cpu)",
    "var(--fob-memory)",
    "var(--fob-gpu)",
  ];
  // Disk-health summary line: one fetch, no polling (the drawer polls).
  let dhDisk: PhysicalDisk | null = $state(null);
  let dhFailed = $state(false);
  $effect(() => {
    if (kind !== "storage") return;
    let dead = false;
    const off = watchDiskHealth(
      () => invoke<DiskHealthReport>("disk_health"),
      (next) => {
        if (dead) return;
        dhDisk = next.kind === "ok" && next.disks.length ? next.disks[0] : null;
        dhFailed = next.kind === "failed" || next.kind === "unavailable";
      },
    );
    return () => {
      dead = true;
      off();
    };
  });

  // ---- network ------------------------------------------------------
  const netMax = $derived(
    Math.max(
      1024,
      windowPeak(history, (s) => s.received ?? 0),
      windowPeak(history, (s) => s.sent ?? 0),
    ),
  );
  const interfaces = $derived(
    [...systemStats.details.interfaces]
      .filter((i) => i.received_total + i.sent_total > 0)
      .sort(
        (a, b) =>
          (b.received ?? 0) +
            (b.sent ?? 0) -
            ((a.received ?? 0) + (a.sent ?? 0)) ||
          b.received_total - a.received_total,
      ),
  );
  const primary = $derived(interfaces[0] ?? null);
  const rxTotal = $derived(
    interfaces.reduce((s, i) => s + i.received_total, 0),
  );
  const txTotal = $derived(interfaces.reduce((s, i) => s + i.sent_total, 0));
  let netRows = $state(new Map());
  // The merge reads the previous map, so the effect works on a plain copy
  // and only mirrors the result into state — reading and writing netRows
  // inside one effect would loop forever.
  let netRaw = new Map();
  $effect(() => {
    if (kind !== "network" || !netApps) return;
    netRaw = mergeNetApps(netRaw, netApps, Date.now());
    netRows = netRaw;
  });
  const appRows = $derived(sortedNetRows(netRows).slice(0, compact ? 7 : 8));
  const activeApps = $derived(appRows.filter((r) => r.rx + r.tx > 0).length);
  const isWifi = (name: string) => /wi-?fi|wireless/i.test(name);

  // ---- thermals -----------------------------------------------------
  const fans = $derived(fanGroups(sensors));
  const fanRows = $derived(fans.flatMap((g) => g.fans));
  const fanMax = $derived(Math.max(1, ...fanRows.map((f) => f.value)));
  // The sensor block lists temperatures only: power and control sensors
  // belong to other blocks, not to a 0–100 °C scale.
  const tempRows = $derived(
    groupByHardware(sensors.filter((s) => s.kind === "temperature")),
  );
  const tempFlat = $derived(
    tempRows.flatMap((g, gi) =>
      g.sensors
        .filter((s) => s.kind === "temperature")
        .map((s) => ({ s, color: TONE[gi % TONE.length] })),
    ),
  );
</script>

<section
  class="detail"
  class:compact
  class:embedded
  style={`--detail-accent:${ACCENT[kind] ?? "var(--fob-cpu)"}`}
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

  <div class="detail-scroll">
    {#if kind === "cpu"}
      <div class="block first">
        <div class="hb-top">
          <span class="model" title={cpuModel}>{cpuModel}</span>
          <span class="muted">{coresText}</span>
        </div>
        <div class="readings">
          <span class="reading first">
            <span class="rlabel">{$t("detail.usage")}</span>
            <span class="bigv"
              >{formatPercent(averageCpu(cores), $t)}<small>%</small></span
            >
          </span>
          <span class="reading">
            <span class="rlabel">{$t("detail.frequency")}</span>
            <span class="bigv"
              >{systemStats.cpu_clock != null
                ? (systemStats.cpu_clock / 1000).toFixed(2)
                : "—"}<small>{$t("detail.ghz")}</small></span
            >
          </span>
          <span class="reading">
            <span class="rlabel">{$t("details.cpuPower")}</span>
            <span class="bigv"
              >{summary.cpuPower
                ? summary.cpuPower.value.toFixed(1)
                : "—"}<small>W</small></span
            >
          </span>
        </div>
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
        <div class="axis">
          <span>{$t("detail.axisLeft")}</span>
          <span>{$t("detail.axisMid")}</span>
          <span>{$t("detail.axisRight")}</span>
        </div>
      </div>

      <div class="block">
        <div class="blockname">
          <span>{$t("detail.threads")}</span>
          <span class="muted">{$t("detail.logical", { n: cores.length })}</span>
        </div>
        {#each coreGroups as group (group.kind)}
          <div class="groupD">
            <i
              class="dot"
              style={`background:${group.kind === "efficiency" ? "var(--fob-memory)" : "var(--fob-cpu)"}`}
            ></i>
            <span
              >{group.kind === "efficiency"
                ? $t("cpu.effCores")
                : $t("cpu.perfCores")}</span
            >
            <span class="muted"
              >{$t("detail.groupThreads", {
                n: group.threads.length,
                p: group.usage == null ? "—" : group.usage.toFixed(0),
              })}</span
            >
          </div>
          <div class="tilesD" class:quad={compact}>
            {#each group.threads as i (i)}
              <div
                class="threadD"
                title={$t("cpu.threadTip", {
                  i,
                  v: Number.isFinite(cores[i]) ? cores[i].toFixed(0) : "—",
                })}
              >
                <span
                  >{Number.isFinite(cores[i])
                    ? cores[i].toFixed(0)
                    : "—"}%</span
                >
                <span class="tbar">
                  <i
                    style={`width:${Math.max(0, Math.min(100, cores[i]))}%;background:${group.kind === "efficiency" ? "var(--fob-memory)" : "var(--fob-cpu)"}`}
                  ></i>
                </span>
              </div>
            {/each}
          </div>
        {:else}
          <p class="note">{$t("cpu.noCores")}</p>
        {/each}
      </div>

      <div class="block">
        <div class="blockname">
          <span>{$t("details.powerTemp")}</span>
          {#if throttleOk}
            <span class="check"
              ><Check class="size-3.5" />{$t("throttle.ok")}</span
            >
          {:else if throttleBad}
            <span class="warn">{$t("throttle.warn")}</span>
          {:else if throttle && !throttle.supported}
            <span class="muted">{$t("throttle.unsupported")}</span>
          {/if}
        </div>
        {#each voltageRows as row (row.key)}
          <div class="datum">
            <span class="muted" title={$t(`voltage.tip.${row.key}`)}
              >{row.label}</span
            ><b>{voltText(row.value)}</b>
          </div>
        {/each}
        {#if summary.cpuTemp}
          <div class="datum">
            <span class="muted">{$t("details.cpuTemp")}</span><b
              >{summary.cpuTemp.value.toFixed(0)} °C</b
            >
          </div>
        {/if}
        {#if throttle?.supported}
          <div class="datum">
            <span class="muted">{$t("throttle.tjmaxDistance")}</span><b
              >{throttle.distanceToTjMax == null
                ? "—"
                : `${throttle.distanceToTjMax} °C`}</b
            >
          </div>
        {/if}
      </div>

      <ProcRank
        title="detail.topProcs"
        right="% CPU"
        rows={lists.cpu.slice(0, compact ? 4 : 5).map((p) => ({
          pid: p.pid,
          name: p.name,
          usage: p.cpu_usage,
          start_time: p.start_time,
        }))}
        color="var(--fob-cpu)"
        {compact}
        onOpen={(pid) => onOpenProcess?.(pid)}
        onShowAll={() => onShowAll?.()}
      />
    {:else if kind === "gpu"}
      {#each gpus as g, gi (g.id)}
        {@const busy = enginesBusy(g)}
        <div class="block" class:first={gi === 0}>
          <div class="hb-top">
            <span class="model" title={g.name}>{g.name}</span>
            <span class="muted"
              >{g.memory_total
                ? `${formatGB(g.memory_total, 0)} ${memoryKind(g.memory_kind)}`
                : memoryKind(g.memory_kind)}</span
            >
          </div>
          <div class="readings">
            <span class="reading first">
              <span class="rlabel">{$t("detail.usage")}</span>
              <span class="bigv"
                >{formatPercent(g.utilization, $t)}<small>%</small></span
              >
            </span>
            <span class="reading">
              <span class="rlabel">{$t("detail.frequency")}</span>
              <span class="bigv"
                >{g.core_clock_mhz != null
                  ? g.core_clock_mhz.toFixed(0)
                  : "—"}<small>MHz</small></span
              >
            </span>
            <span class="reading">
              <span class="rlabel">{$t("gpu.power")}</span>
              <span class="bigv"
                >{g.power_watts != null ? g.power_watts.toFixed(0) : "—"}<small
                  >W</small
                ></span
              >
            </span>
          </div>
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
          <div class="axis">
            <span>{$t("detail.axisLeft")}</span>
            <span>{$t("detail.axisMid")}</span>
            <span>{$t("detail.axisRight")}</span>
          </div>
        </div>

        {#if g.engines?.length}
          <div class="block">
            <div class="blockname">
              <span>{$t("gpu.engines")}</span>
              {#if busy}
                <span class="muted"
                  >{$t("gpu.busiest", {
                    v: engineLabel(busy[0], $locale),
                  })}</span
                >
              {/if}
            </div>
            <div class="engine">
              {#each g.engines as [engine, load] (engine)}
                <div class="ecard" title={engineTitle(engine, $t)}>
                  <span class="erow">
                    <span class="ename">{engineLabel(engine, $locale)}</span>
                    <span class="enum">{load.toFixed(0)}%</span>
                  </span>
                  <span class="meter">
                    <i
                      style={`width:${Math.min(100, load)}%;background:var(--fob-gpu)`}
                    ></i>
                  </span>
                </div>
              {/each}
            </div>
          </div>
        {/if}

        <div class="block">
          <div class="blockname">
            <span>{$t("detail.vram")}</span>
            <span class="muted"
              >{g.memory_used != null && g.memory_total != null
                ? `${formatGB(g.memory_used, 1)} / ${formatGB(g.memory_total, 0)}`
                : "—"}</span
            >
          </div>
          <span class="meter wide">
            <i
              style={`width:${pct(g.memory_used ?? 0, g.memory_total ?? 0)}%;background:var(--fob-gpu)`}
            ></i>
          </span>
          {#if g.memory_total && g.memory_kind === "shared"}
            <div class="datum">
              <span class="muted">{$t("gpu.sharedInUse")}</span><b
                >{g.memory_used != null ? formatGB(g.memory_used, 1) : "—"}</b
              >
            </div>
          {/if}
          <div class="datum">
            <span class="muted">{$t("detail.available")}</span><b
              >{g.memory_used != null && g.memory_total != null
                ? formatGB(g.memory_total - g.memory_used, 1)
                : "—"}</b
            >
          </div>
          <div class="datum">
            <span class="muted">{$t("gpu.temperature")}</span><b
              >{g.temperature != null
                ? `${g.temperature.toFixed(0)} °C`
                : "—"}</b
            >
          </div>
          <div class="datum">
            <span class="muted">{$t("detail.fan")}</span><b
              >{g.fan_percent != null
                ? $t("detail.fanPct", { v: g.fan_percent.toFixed(0) })
                : "—"}</b
            >
          </div>
        </div>
      {:else}
        <p class="note">{$t("detail.noGpu")}</p>
      {/each}

      <ProcRank
        title="detail.topProcs"
        right="% GPU"
        rows={lists.gpu.slice(0, compact ? 4 : 5).map((p) => ({
          pid: p.pid,
          name: p.name,
          usage: p.gpu_usage,
          start_time: p.start_time,
        }))}
        color="var(--fob-gpu)"
        {compact}
        onOpen={(pid) => onOpenProcess?.(pid)}
        onShowAll={() => onShowAll?.()}
      />
    {:else if kind === "memory"}
      <div class="block first">
        <div class="hb-top">
          <span class="model">{$t("detail.memTitle")}</span>
          <span class="muted"
            >{$t("detail.installed", {
              v: formatGB(systemStats.memory_total, 0),
            })}</span
          >
        </div>
        <div class="donutRow">
          <DonutRing
            percent={pct(systemStats.memory_used, systemStats.memory_total)}
            color="var(--fob-memory)"
            size={compact ? 96 : 128}
            {compact}
          />
          <div class="kvcol">
            <div class="datum">
              <span class="muted">{$t("detail.used")}</span><b
                >{formatGB(systemStats.memory_used, 1)}</b
              >
            </div>
            <div class="datum">
              <span class="muted">{$t("detail.available")}</span><b
                >{formatGB(memAvail, 1)}</b
              >
            </div>
            <div class="datum">
              <span class="muted">{$t("detail.unassigned")}</span><b
                >{formatGB(systemStats.details.memory_unallocated ?? 0, 1)}</b
              >
            </div>
          </div>
        </div>
      </div>

      <div class="block">
        <div class="blockname">
          <span>{$t("detail.memUsage")}</span>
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
        <div class="axis">
          <span>{$t("detail.axisLeft")}</span>
          <span>{$t("detail.axisMid")}</span>
          <span>{$t("detail.axisRight")}</span>
        </div>
      </div>

      {#if commit}
        <div class="block">
          <div class="blockname">
            <span>{$t("detail.committed")}</span>
            <span class="muted"
              >{((commit[0] / commit[1]) * 100).toFixed(1)}%</span
            >
          </div>
          <span class="meter wide">
            <i
              style={`width:${pct(commit[0], commit[1])}%;background:var(--fob-cpu)`}
            ></i>
          </span>
          <div class="datum split">
            <span class="muted"
              >{$t("detail.commitUsed", { v: formatGB(commit[0], 1) })}</span
            ><span class="muted"
              >{$t("detail.commitCap", { v: formatGB(commit[1], 1) })}</span
            >
          </div>
        </div>
      {/if}

      {#if systemStats.details.swap_total > 0}
        <div class="block">
          <div class="blockname">
            <span>{commit ? $t("detail.pageFile") : $t("detail.swap")}</span>
            <span class="muted"
              >{(
                (systemStats.details.swap_used /
                  systemStats.details.swap_total) *
                100
              ).toFixed(0)}%</span
            >
          </div>
          <span class="meter wide">
            <i
              style={`width:${pct(systemStats.details.swap_used, systemStats.details.swap_total)}%;background:var(--fob-gpu)`}
            ></i>
          </span>
          <div class="datum split">
            <span class="muted"
              >{$t("detail.used")}{formatGB(
                systemStats.details.swap_used,
                1,
              )}</span
            ><span class="muted"
              >{$t("detail.pageTotal", {
                v: formatGB(systemStats.details.swap_total, 0),
              })}</span
            >
          </div>
        </div>
      {/if}

      <ProcRank
        title="detail.topProcs"
        right="GB"
        rows={lists.memory.slice(0, compact ? 4 : 5).map((p) => ({
          pid: p.pid,
          name: p.name,
          usage: p.memory_usage,
          start_time: p.start_time,
        }))}
        unit="GB"
        color="var(--fob-memory)"
        {compact}
        onOpen={(pid) => onOpenProcess?.(pid)}
        onShowAll={() => onShowAll?.()}
      />
    {:else if kind === "storage"}
      <div class="block first">
        <div class="hb-top">
          <span class="model">{$t("detail.localStorage")}</span>
          <span class="muted"
            >{$t("detail.volCount", {
              n: volumes.length,
              total: formatStorage(systemStats.disk_total_bytes, 0),
            })}</span
          >
        </div>
        <div class="readings">
          <span class="reading first">
            <span class="rlabel">{$t("detail.used")}</span>
            <span class="bigv"
              >{gbSplit(systemStats.disk_used_bytes)[0]}<small
                >{gbSplit(systemStats.disk_used_bytes)[1]}</small
              ></span
            >
          </span>
          <span class="reading">
            <span class="rlabel">{$t("detail.available")}</span>
            <span class="bigv"
              >{gbSplit(systemStats.disk_free_bytes)[0]}<small
                >{gbSplit(systemStats.disk_free_bytes)[1]}</small
              ></span
            >
          </span>
          <span class="reading">
            <span class="rlabel">{$t("detail.rate")}</span>
            <span class="bigv"
              >{rate(
                (systemStats.disk_read_bytes ?? 0) +
                  (systemStats.disk_write_bytes ?? 0),
              )}</span
            >
          </span>
        </div>
        <ChartCursor
          {history}
          max={storMax}
          format={rate}
          lines={[
            { pick: (s) => s.disk_read, color: SERIES_COLOR.disk_read },
            { pick: (s) => s.disk_write, color: SERIES_COLOR.sent },
          ]}
        >
          <Spark
            class="graph"
            dot="main"
            {history}
            width={W}
            height={H}
            max={storMax}
            lines={[
              { key: "disk_write", pick: (s) => s.disk_write },
              { key: "disk_read", pick: (s) => s.disk_read },
            ]}
          />
        </ChartCursor>
        <div class="legend">
          <span
            ><i class="dot" style="background:{SERIES_COLOR.disk_read}"></i>{$t(
              "detail.readNow",
              {
                v: rate(systemStats.disk_read_bytes),
              },
            )}</span
          >
          <span
            ><i class="dot" style="background:{SERIES_COLOR.sent}"></i>{$t(
              "detail.writeNow",
              {
                v: rate(systemStats.disk_write_bytes),
              },
            )}</span
          >
        </div>
      </div>

      <div class="block">
        <div class="blockname">
          <span>{$t("detail.volumes")}</span>
          {#if onSpace}
            <button type="button" class="dlink" onclick={onSpace}>
              {$t("space.title")}<ArrowUpRight size={14} aria-hidden="true" />
            </button>
          {/if}
        </div>
        {#each volumes as v, vi (v.mount)}
          <div class="vol">
            <div class="vrow">
              <i class="dot" style="background:{TONE[vi % TONE.length]}"></i>
              <span class="vname" title={v.name || v.mount}
                >{v.name || v.mount}</span
              >
              <span class="vtotal">{formatStorage(v.total, 0)}</span>
            </div>
            <span class="meter wide">
              <i
                style={`width:${pct(v.total - v.available, v.total)}%;background:${TONE[vi % TONE.length]}`}
              ></i>
            </span>
            <div class="datum split">
              <span class="muted"
                >{$t("detail.used")}
                {formatStorage(v.total - v.available, 0)}</span
              ><span class="muted"
                >{$t("detail.available")} {formatStorage(v.available, 0)}</span
              >
            </div>
          </div>
        {:else}
          <p class="note">{$t("detail.noDrives")}</p>
        {/each}
      </div>

      <div class="block">
        <div class="blockname">
          <span>{$t("detail.diskHealth")}</span>
        </div>
        {#if dhDisk}
          <div class="datum">
            <span class="muted">{dhDisk.model ?? $t("dh.diskNoModel")}</span>
            {#if diskAlert(dhDisk)}
              <span class="warn">{$t("dh.warnTitle")}</span>
            {:else if dhDisk.windows.kind === "ok"}
              <span class="check"
                ><Check class="size-3.5" />{$t("detail.diskHealthOk")}</span
              >
            {:else}
              <span class="muted">{$t("dh.windowsNotReported")}</span>
            {/if}
          </div>
          <div class="datum">
            <span class="muted"
              >{BUS_NAMES[dhDisk.bus] ?? dhDisk.bus} ·
              {dhDisk.volumes.join(" · ") || $t("dh.noLetter")}</span
            >
            {#if onOpenDiskHealth}
              <button type="button" class="dlink" onclick={onOpenDiskHealth}>
                {$t("detail.viewSmart")}<ArrowUpRight
                  size={14}
                  aria-hidden="true"
                />
              </button>
            {/if}
          </div>
        {:else if dhFailed}
          <p class="note">{$t("dh.failedShort")}</p>
        {:else}
          <p class="note">{$t("dh.loading")}</p>
        {/if}
      </div>
    {:else if kind === "network"}
      <div class="block first">
        <div class="hb-top">
          <span class="model" title={primary?.name}
            >{primary?.name ?? $t("detail.adapter")}</span
          >
          <span class="muted"
            >{primary && (primary.received ?? 0) + (primary.sent ?? 0) > 0
              ? $t("detail.netActive")
              : $t("detail.netIdle")}</span
          >
        </div>
        <div class="readings">
          <span class="reading first">
            <span class="rlabel">↓ {$t("detail.download")}</span>
            <span class="bigv">{rate(systemStats.network_rx_bytes)}</span>
          </span>
          <span class="reading">
            <span class="rlabel">↑ {$t("detail.upload")}</span>
            <span class="bigv">{rate(systemStats.network_tx_bytes)}</span>
          </span>
        </div>
        <ChartCursor
          {history}
          max={netMax}
          format={rate}
          lines={[
            { pick: (s) => s.received, color: SERIES_COLOR.received },
            { pick: (s) => s.sent, color: SERIES_COLOR.sent },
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
        <div class="legend">
          <span
            ><i class="dot" style="background:{SERIES_COLOR.received}"></i>{$t(
              "detail.rxTotal",
              { v: formatGB(rxTotal, 1) },
            )}</span
          >
          <span
            ><i class="dot" style="background:{SERIES_COLOR.sent}"></i>{$t(
              "detail.txTotal",
              { v: formatGB(txTotal, 1) },
            )}</span
          >
        </div>
      </div>

      {#if netApps}
        <div class="block">
          <div class="blockname">
            <span>{$t("detail.app")}</span>
            <span class="muted">{$t("detail.appCount", { n: activeApps })}</span
            >
          </div>
          <div class="datum split appsHead">
            <span class="muted">{$t("detail.app")}</span>
            <span class="muted num">↓ MB/s&nbsp;&nbsp;&nbsp;↑ MB/s</span>
          </div>
          {#each appRows as app (app.name)}
            <div class="datum app" class:idle={app.rx + app.tx === 0}>
              <span class="appname">
                <span title={app.name}>{app.name}</span>
              </span>
              <b class="nums">
                <span style="color:{SERIES_COLOR.received}"
                  >{(app.rx / 1024 / 1024).toFixed(1)}</span
                >
                <span style="color:{SERIES_COLOR.sent}"
                  >{(app.tx / 1024 / 1024).toFixed(1)}</span
                >
              </b>
            </div>
          {:else}
            <p class="note">{$t("detail.noAppTraffic")}</p>
          {/each}
        </div>
      {:else}
        <div class="block">
          <p class="note">
            {$t("detail.perAppNeedsHelper")}
            {#if setupState($sensorSetup) === "ready"}{$t(
                "detail.waitingHelper",
              )}{/if}
          </p>
          <SensorSetup status={$sensorSetup} />
        </div>
      {/if}

      <div class="block">
        <div class="blockname">
          <span>{$t("detail.adapter")}</span>
        </div>
        {#each interfaces as i (i.name)}
          {@const active = (i.received ?? 0) + (i.sent ?? 0) > 0}
          <div class="datum adapter">
            <span class="appname">
              {#if isWifi(i.name)}<Wifi
                  size={16}
                  aria-hidden="true"
                />{:else}<Network size={16} aria-hidden="true" />{/if}
              <span title={i.name}>{i.name}</span>
              {#if active}
                <span class="check"
                  ><Check class="size-3.5" />{$t("detail.netActive")}</span
                >
              {:else}
                <span class="muted">{$t("detail.netIdle")}</span>
              {/if}
            </span>
          </div>
          <div class="datum split">
            <span class="muted">{$t("detail.rxTx")}</span><b
              >{rate(i.received)} ↓&nbsp;&nbsp;{rate(i.sent)} ↑</b
            >
          </div>
        {:else}
          <p class="note">{$t("detail.noAdapters")}</p>
        {/each}
      </div>

      <div class="block">
        <div class="blockname">
          <span>{$t("detail.netTotals")}</span>
          <span class="muted">{$t("detail.sinceBoot")}</span>
        </div>
        <span class="meter wide">
          <i
            style={`width:${pct(rxTotal, rxTotal + txTotal)}%;background:var(--fob-cpu)`}
          ></i>
        </span>
        <div class="datum split">
          <span class="muted">{$t("detail.rxTx")}</span><b
            >{formatGB(rxTotal, 1)} / {formatGB(txTotal, 1)}</b
          >
        </div>
      </div>
    {:else if kind === "temp"}
      <div class="sensor-setup-slot">
        <SensorSetup status={$sensorSetup} />
      </div>
      <div class="block" class:first={!sensors.length}>
        <div class="blockname">
          <span>{$t("detail.temp")}</span>
          {#if sensors.length}
            <span class="check"
              ><Check class="size-3.5" />{$t("sensors.online")}</span
            >
          {/if}
        </div>
        <div class="readings">
          <span class="reading first">
            <span class="rlabel">CPU</span>
            <span class="bigv"
              >{summary.cpuTemp ? summary.cpuTemp.value.toFixed(0) : "—"}<small
                >°C</small
              ></span
            >
          </span>
          <span class="reading">
            <span class="rlabel">GPU</span>
            <span class="bigv"
              >{summary.gpuTemp ? summary.gpuTemp.value.toFixed(0) : "—"}<small
                >°C</small
              ></span
            >
          </span>
          <span class="reading">
            <span class="rlabel">CPU {$t("detail.fan")}</span>
            <span class="bigv"
              >{fanRows.length && fanRows[0].value > 0
                ? fanRows[0].value.toFixed(0)
                : "—"}<small>rpm</small></span
            >
          </span>
        </div>
        <ChartCursor
          {history}
          max={TEMP_MAX}
          format={tempText}
          lines={[
            { pick: (s) => s.cpu_temp, color: SERIES_COLOR.cpu_temp },
            { pick: (s) => s.gpu_temp, color: SERIES_COLOR.gpu_temp },
          ]}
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
        <div class="legend">
          <span
            ><i class="dot" style="background:{SERIES_COLOR.cpu_temp}"
            ></i>{summary.cpuTemp?.name ?? "CPU"}</span
          >
          <span
            ><i class="dot" style="background:{SERIES_COLOR.gpu_temp}"
            ></i>{summary.gpuTemp?.name ?? "GPU"}</span
          >
        </div>
      </div>

      {#if tempFlat.length}
        <div class="block">
          <div class="blockname">
            <span>{$t("detail.tempSensors")}</span>
            <span class="muted"
              >{$t("detail.sensorCount", { n: tempFlat.length })}</span
            >
          </div>
          <div class="sensorList temp">
            {#each tempFlat as { s, color } (s.id || `${s.kind}:${s.name}`)}
              <div class="datum sensorRow">
                <span class="muted" title={s.name}>{s.name}</span>
                <span class="meter thin">
                  <i
                    style={`width:${Math.min(100, Math.max(0, s.value))}%;background:${color}`}
                  ></i>
                </span>
                <b>{formatSensor(s)}</b>
              </div>
            {/each}
          </div>
        </div>
      {/if}

      {#if fanRows.length}
        <div class="block">
          <div class="blockname">
            <span>{$t("detail.fans")}</span>
            <span class="muted"
              >{$t("detail.fanCount", { n: fanRows.length })}</span
            >
          </div>
          <div class="sensorList fans">
            {#each fanRows as f (f.id || f.name)}
              <div class="datum sensorRow">
                <span class="muted" title={f.name}>{f.name}</span>
                <span class="meter thin">
                  <i
                    style={`width:${Math.min(100, (f.value / fanMax) * 100)}%;background:var(--fob-io)`}
                  ></i>
                </span>
                <b
                  >{f.value > 0
                    ? `${Math.round(f.value).toLocaleString()} rpm`
                    : $t("detail.fanStopped")}</b
                >
              </div>
            {/each}
          </div>
        </div>
      {/if}

      {#if sources.length}
        <p class="note">{$t("detail.source", { v: sources.join(", ") })}</p>
      {/if}
    {/if}
  </div>
</section>

<style>
  .detail {
    display: flex;
    flex-direction: column;
    padding-top: 0;
  }
  /* The main drawer scrolls the whole section; the compact mini window
     keeps the 40px bar fixed and scrolls only the body below it. */
  .detail-scroll {
    display: contents;
  }
  .compact .detail-scroll {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 16px 16px;
    scrollbar-width: thin;
    scrollbar-color: color-mix(in oklab, var(--foreground) 22%, transparent)
      transparent;
  }
  .compact .detail-scroll::-webkit-scrollbar {
    width: 4px;
  }
  .compact .detail-scroll::-webkit-scrollbar-thumb {
    background: color-mix(in oklab, var(--foreground) 22%, transparent);
    border-radius: 2px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
    padding-bottom: 10px;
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
  /* Hairline-split sections, reference layout. */
  /* The helper card on the temp page must not hug the drawer's top bar;
     it gets breathing room and collapses when it renders nothing. */
  .sensor-setup-slot {
    margin-top: 18px;
  }
  .sensor-setup-slot:empty {
    display: none;
  }
  .detail.compact .sensor-setup-slot {
    margin: 0 0 12px;
  }
  .block {
    border-top: 1px solid var(--border);
    margin-top: 20px;
    padding-top: 18px;
  }
  .block.first {
    border-top: 0;
    margin-top: 0;
    padding-top: 22px;
  }
  .hb-top {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    min-width: 0;
  }
  .model {
    font-size: 17px;
    font-weight: 535;
    letter-spacing: -0.035em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .muted {
    color: var(--muted-foreground);
    font-size: 12.5px;
    white-space: nowrap;
  }
  .note {
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--muted-foreground);
    margin: 0;
  }
  .readings {
    display: flex;
    align-items: center;
    margin: 18px 0 14px;
    gap: 0;
  }
  .reading {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .reading:not(:first-child) {
    padding-left: 19px;
    border-left: 1px solid var(--border);
  }
  .reading:first-child .bigv {
    color: var(--detail-accent, var(--fob-cpu));
  }
  .rlabel {
    font-size: 12.5px;
    color: var(--muted-foreground);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bigv {
    font-size: 25px;
    letter-spacing: -0.044em;
    font-weight: 510;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .bigv small {
    font-size: 0.61em;
    color: var(--muted-foreground);
    margin-left: 3px;
    letter-spacing: -0.02em;
    font-weight: 425;
  }
  :global(.graph) {
    width: 100%;
    height: 70px;
    display: block;
    overflow: visible;
  }
  .compact :global(.graph) {
    height: 52px;
  }
  .compact :global(.spark-box) {
    height: 52px;
  }
  .compact .axis {
    margin-top: 6px;
  }
  .axis {
    display: flex;
    justify-content: space-between;
    margin-top: 8px;
    font-size: 11.5px;
    color: var(--muted-foreground);
    font-variant-numeric: tabular-nums;
  }
  .blockname {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 15px;
    font-weight: 555;
    letter-spacing: -0.025em;
    margin-bottom: 12px;
    min-height: 21px;
  }
  .blockname .muted {
    font-size: 12px;
    font-weight: 425;
    margin-left: auto;
  }
  .blockname .dlink {
    margin-left: auto;
  }
  .dlink {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 13px;
    font-weight: 470;
    color: var(--detail-accent, var(--fob-cpu));
    letter-spacing: -0.01em;
  }
  .check {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--fob-ok);
    font-size: 13px;
    margin-left: auto;
  }
  .warn {
    color: var(--peach, var(--fob-io));
    font-size: 13px;
    margin-left: auto;
  }
  .datum {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    min-height: 30px;
    font-size: 13.5px;
    font-variant-numeric: tabular-nums;
  }
  .datum > .muted,
  .datum .muted {
    font-size: 13.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .datum b {
    font-weight: 480;
    white-space: nowrap;
  }
  .datum.split .muted {
    font-size: 12.5px;
  }
  /* Thread tiles: % top-left, soft fill bar below. */
  .tilesD {
    display: grid;
    grid-template-columns: repeat(8, 1fr);
    gap: 6px;
    margin-top: 8px;
  }
  .tilesD.quad {
    grid-template-columns: repeat(4, 1fr);
  }
  .threadD {
    height: 42px;
    padding: 7px 6px 4px;
    background: var(
      --veil,
      color-mix(in oklab, var(--foreground) 6%, transparent)
    );
    border-radius: 6px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    font-size: 11px;
    letter-spacing: -0.03em;
    font-variant-numeric: tabular-nums;
  }
  .tbar {
    display: block;
    height: 3px;
    border-radius: 2px;
    background: color-mix(in oklab, var(--foreground) 8%, transparent);
    overflow: hidden;
  }
  .tbar i {
    display: block;
    height: 100%;
    border-radius: 2px;
  }
  .groupD {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--muted-foreground);
    margin-top: 11px;
  }
  .groupD .muted {
    margin-left: auto;
    font-size: 12px;
  }
  .dot {
    display: inline-block;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex: none;
  }
  .meter {
    display: block;
    height: 5px;
    border-radius: 7px;
    background: var(
      --veil,
      color-mix(in oklab, var(--foreground) 8%, transparent)
    );
    overflow: hidden;
    width: 100%;
  }
  .meter.wide {
    margin: 4px 0 6px;
  }
  .meter i {
    display: block;
    height: 100%;
    border-radius: 6px;
  }
  .donutRow {
    display: flex;
    align-items: center;
    gap: 28px;
    margin-top: 19px;
  }
  .kvcol {
    flex: 1;
    min-width: 0;
  }
  .engine {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px 14px;
  }
  .engine > div {
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 12px;
  }
  .ecard .erow {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 10px;
  }
  .ename {
    font-size: 12.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .enum {
    font-size: 12.5px;
    font-weight: 550;
    font-variant-numeric: tabular-nums;
  }
  .legend {
    display: flex;
    justify-content: space-between;
    margin-top: 8px;
    font-size: 12.5px;
  }
  .legend span {
    display: inline-flex;
    align-items: center;
    gap: 7px;
  }
  .appname {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .appname > span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .datum.app.idle {
    opacity: 0.55;
  }
  .nums {
    display: inline-flex;
    gap: 14px;
    font-variant-numeric: tabular-nums;
  }
  .appsHead {
    min-height: 20px;
  }
  .appsHead .num {
    text-align: right;
    font-size: 12px;
  }
  .datum.adapter {
    min-height: 26px;
  }
  /* The temp and fan lists each share one three-column grid, so every
     bar starts and ends at the same pixels whatever its reading looks
     like (8 °C vs 100 °C, 951 rpm vs 1,128 rpm vs the stopped note):
     the value column keeps a stable minimum, so digits jumping cannot
     shake the bars, and a long stopped note widens the column for the
     whole list instead of just its own row. */
  .sensorList {
    display: grid;
    grid-template-columns:
      minmax(0, 34%) 1fr
      minmax(var(--sensor-val-min, 3.8rem), max-content);
    column-gap: 12px;
    align-items: center;
  }
  .sensorList.temp {
    --sensor-val-min: 3.6rem;
  }
  .sensorList.fans {
    --sensor-val-min: 5rem;
  }
  .datum.sensorRow {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: subgrid;
    align-items: center;
  }
  .datum.sensorRow > b {
    justify-self: end;
    text-align: right;
  }
  .vol {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 5px 0;
  }
  .vrow {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .vname {
    font-size: 13.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .vtotal {
    margin-left: auto;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }
  /* ---- 360px mini window scope: a second, smaller type scale so the
     drawer breathes instead of squeezing the 554px drawer's sizes. ---- */
  .compact .head {
    height: 40px;
    padding: 0 14px;
    gap: 8px;
    border-bottom: 1px solid var(--border);
    flex: none;
  }
  .compact .head h2 {
    font-size: 14px;
    font-weight: 600;
  }
  .compact .back {
    height: 26px;
    padding: 0 8px 0 4px;
    border-radius: 6px;
  }
  .compact .model {
    font-size: 13.5px;
  }
  .compact .readings {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px 14px;
    margin: 10px 0;
  }
  .compact .reading:not(:first-child) {
    padding-left: 0;
    border-left: 0;
  }
  .compact .rlabel {
    font-size: 11px;
  }
  .compact .bigv {
    font-size: 17px;
  }
  .compact .bigv small {
    font-size: 11px;
  }
  .compact .block {
    margin-top: 14px;
    padding-top: 14px;
  }
  /* The scroll container supplies the first block's 14px top air. */
  .compact .block.first {
    border-top: 0;
    margin-top: 0;
    padding-top: 0;
  }
  .compact .blockname {
    font-size: 13px;
    margin-bottom: 8px;
    min-height: 18px;
  }
  .compact .groupD {
    margin-top: 8px;
    margin-bottom: 5px;
  }
  .compact .groupD:first-of-type {
    margin-top: 0;
  }
  .compact .datum {
    min-height: 24px;
    font-size: 12px;
    gap: 8px;
  }
  .compact .sensorList {
    column-gap: 8px;
  }
  .compact .datum .muted {
    font-size: 12px;
  }
  .compact .tilesD {
    margin-top: 0;
    grid-template-columns: repeat(4, 1fr);
    gap: 5px;
  }
  .compact .threadD {
    height: 34px;
    padding: 5px 5px 3px;
    font-size: 10.5px;
  }
  .compact .engine {
    gap: 8px;
  }
  .compact .engine > div {
    padding: 8px 10px;
    border-radius: 8px;
    font-size: 11.5px;
  }
  .compact .donutRow {
    gap: 14px;
    margin-top: 12px;
  }
  .compact .kvcol {
    font-size: 11.5px;
  }
</style>
