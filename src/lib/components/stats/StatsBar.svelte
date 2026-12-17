<script lang="ts">
  import Spark from "$lib/components/charts/Spark.svelte";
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
  $: downMax = windowPeak(history, (s) => s.disk_read ?? 0, 1024);
  $: upMax = windowPeak(history, (s) => s.disk_write ?? 0, 1024);
  const pickIo = (s: ResourceSample) =>
    (s.disk_read ?? 0) + (s.disk_write ?? 0);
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
          <Spark
            {history}
            width={220}
            height={34}
            max={100}
            lines={[{ key: "cpu", pick: (s) => s.cpu }]}
          />
          {#if cpuPct != null}
            <i class="strip-end" style="background:var(--fob-cpu)"></i>
          {/if}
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
          <Spark
            {history}
            width={220}
            height={34}
            max={100}
            lines={[
              {
                key: "gpu",
                pick: (s) => (gpuDev ? (s.gpus?.[gpuDev.id] ?? null) : null),
              },
            ]}
          />
          {#if gpu.percent != null}<i
              class="strip-end"
              style="background:var(--fob-gpu)"
            ></i>{/if}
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
          <Spark
            {history}
            width={220}
            height={34}
            max={100}
            lines={[{ key: "memory", pick: (s) => s.memory }]}
          />
          {#if memPct != null}<i
              class="strip-end"
              style="background:var(--fob-memory)"
            ></i>{/if}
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
          <Spark
            {history}
            width={220}
            height={34}
            max={Math.max(downMax, upMax)}
            lines={[{ key: "disk_read", pick: pickIo }]}
          />
          {#if io}<i class="strip-end" style="background:var(--fob-io)"
            ></i>{/if}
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
  }
  .strip + .strip {
    border-left: 1px solid var(--border);
  }
  .strip {
    display: flex;
    flex-direction: column;
    gap: 6px;
    text-align: left;
    padding: 10px 20px;
    min-width: 0;
    /* Open four-column band, no card radius (Processes reference). */
    height: 87px;
    border-radius: 0;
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
  }
  .strip-spark :global(svg) {
    width: 100%;
    height: 34px;
    display: block;
  }
  .strip-end {
    position: absolute;
    right: -2px;
    bottom: 4px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    box-shadow: 0 0 0 2px var(--background);
  }
</style>
