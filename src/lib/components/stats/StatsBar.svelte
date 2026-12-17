<script lang="ts">
  import Spark from "$lib/components/charts/Spark.svelte";
  import ChartCursor from "$lib/components/charts/ChartCursor.svelte";
  import { percentText as pct1 } from "$lib/utils/chart-cursor.js";
  import { SERIES_COLOR } from "$lib/utils/chart-style.js";
  import {
    averageCpu,
    gpuSummary,
    formatRate,
    series,
    windowPeak,
  } from "$lib/utils/dashboard.js";
  import type { SystemStats, ResourceSample, GpuDevice } from "$lib/types";
  import type { DetailKind } from "$lib/components/dashboard/detail";
  import { t } from "$lib/i18n";

  export let systemStats: SystemStats | null = null;
  export let history: ResourceSample[] = [];
  export let gpus: GpuDevice[] = [];
  /** Aurora strip: each column opens the matching drawer kind. */
  export let onOpenDetail: (kind: DetailKind) => void = () => {};

  $: gpu = gpuSummary(gpus);
  $: gpuDev = gpus.find((g) => g.name === gpu.name) ?? null;
  $: cpuPct = averageCpu(systemStats?.cpu_usage ?? []);
  $: memPct =
    systemStats && systemStats.memory_total > 0
      ? (systemStats.memory_used / systemStats.memory_total) * 100
      : null;
  $: last = history.length ? history[history.length - 1] : null;
  $: ioRate = last ? (last.disk_read ?? 0) + (last.disk_write ?? 0) : null;
  $: io = ioRate != null && ioRate > 0 ? formatRate(ioRate) : null;
  const pickIo = (s: ResourceSample) =>
    (s.disk_read ?? 0) + (s.disk_write ?? 0);
  $: ioMax = windowPeak(history, pickIo, 1024);
  const rateText = (v: number) => {
    const r = formatRate(v);
    return `${r.value} ${r.unit}`.trim();
  };
</script>

{#if systemStats}
  <section class="stats-strip shrink-0" aria-label={$t("stats.aria")}>
    <button class="strip" onclick={() => onOpenDetail("cpu")}>
      <span class="strip-head"
        ><i class="strip-dot" style="background:var(--fob-cpu)"></i>CPU</span
      >
      <span class="strip-row">
        <span class="strip-value tabular-nums">
          {#if cpuPct == null}—{:else}{Math.round(cpuPct)}<small>%</small>{/if}
        </span>
        <span class="strip-spark">
          <ChartCursor
            {history}
            max={100}
            format={pct1}
            lines={[{ pick: (s) => s.cpu, color: SERIES_COLOR.cpu }]}
          >
            <Spark
              {history}
              width={220}
              height={34}
              max={100}
              dot="mini"
              lines={[{ key: "cpu", pick: (s) => s.cpu }]}
            />
          </ChartCursor>
        </span>
      </span>
    </button>

    <button class="strip" onclick={() => onOpenDetail("gpu")}>
      <span class="strip-head"
        ><i class="strip-dot" style="background:var(--fob-gpu)"></i>GPU</span
      >
      <span class="strip-row">
        <span class="strip-value tabular-nums">
          {#if gpu.percent == null}—{:else}{Math.round(gpu.percent)}<small
              >%</small
            >{/if}
        </span>
        <span class="strip-spark">
          <ChartCursor
            {history}
            max={100}
            format={pct1}
            lines={[
              {
                pick: (s) => (gpuDev ? (s.gpus?.[gpuDev.id] ?? null) : null),
                color: SERIES_COLOR.gpu,
              },
            ]}
          >
            <Spark
              {history}
              width={220}
              height={34}
              max={100}
              dot="mini"
              lines={[
                {
                  key: "gpu",
                  pick: (s) => (gpuDev ? (s.gpus?.[gpuDev.id] ?? null) : null),
                },
              ]}
            />
          </ChartCursor>
        </span>
      </span>
    </button>

    <button class="strip" onclick={() => onOpenDetail("memory")}>
      <span class="strip-head"
        ><i class="strip-dot" style="background:var(--fob-memory)"></i>{$t(
          "dash.memory",
        )}</span
      >
      <span class="strip-row">
        <span class="strip-value tabular-nums">
          {#if memPct == null}—{:else}{Math.round(memPct)}<small>%</small>{/if}
        </span>
        <span class="strip-spark">
          <ChartCursor
            {history}
            max={100}
            format={pct1}
            lines={[{ pick: (s) => s.memory, color: SERIES_COLOR.memory }]}
          >
            <Spark
              {history}
              width={220}
              height={34}
              max={100}
              dot="mini"
              lines={[{ key: "memory", pick: (s) => s.memory }]}
            />
          </ChartCursor>
        </span>
      </span>
    </button>

    <button class="strip" onclick={() => onOpenDetail("storage")}>
      <span class="strip-head"
        ><i class="strip-dot" style="background:var(--fob-io)"></i>{$t(
          "stats.diskIo",
        )}</span
      >
      <span class="strip-row">
        <span class="strip-value tabular-nums"
          >{#if io}{io.value}<small>{io.unit}</small>{:else}—{/if}</span
        >
        <span class="strip-spark">
          <ChartCursor
            {history}
            max={ioMax}
            format={rateText}
            lines={[{ pick: pickIo, color: SERIES_COLOR.disk_read }]}
          >
            <Spark
              {history}
              width={220}
              height={34}
              max={ioMax}
              dot="mini"
              lines={[{ key: "disk_read", pick: pickIo }]}
            />
          </ChartCursor>
        </span>
      </span>
    </button>
  </section>
{/if}

<style>
  .stats-strip {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    flex: none;
    /* Breathing room between the trend band and the table header. */
    margin-bottom: 18px;
  }
  /* Column dividers only as tall as the 61px content, centred in the band. */
  .strip + .strip::before {
    content: "";
    position: absolute;
    left: 0;
    top: 13px;
    width: 1px;
    height: 61px;
    background: var(--border);
  }
  .strip {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 6px;
    text-align: left;
    padding: 13px 28px;
    min-width: 0;
    /* Open four-column band, no card radius (Processes reference). */
    height: 87px;
    border-radius: 0;
  }
  .strip:first-child {
    padding-left: 0;
  }
  .strip:last-child {
    padding-right: 0;
  }
  .strip:hover {
    background: color-mix(in oklab, var(--foreground) 5%, transparent);
  }
  .strip-head {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    font-weight: 590;
    color: var(--muted-foreground);
  }
  .strip-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex: none;
  }
  :global([data-theme="TauCeti"]) .strip-dot {
    border-radius: 1px;
  }
  .strip-row {
    display: flex;
    align-items: flex-end;
    gap: 14px;
    min-width: 0;
  }
  .strip-value {
    font-size: 30px;
    font-weight: 610;
    letter-spacing: -0.04em;
    line-height: 1.1;
    flex: none;
  }
  .strip-value small {
    font-size: 14px;
    font-weight: 500;
    color: var(--muted-foreground);
    margin-left: 3px;
    letter-spacing: 0;
  }
  .strip-spark {
    position: relative;
    flex: 1;
    min-width: 0;
    padding-bottom: 6px;
    /* The cursor tooltip floats above the curve; never clip it. */
    overflow: visible;
  }
  .strip-spark :global(.spark-box) {
    width: 100%;
    height: 34px;
    display: block;
    overflow: visible;
  }
</style>
