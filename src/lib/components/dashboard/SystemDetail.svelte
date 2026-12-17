<script lang="ts">
  // winperf: the Aurora "system" drawer body, rebuilt to the reference:
  // device identity with an online check, a soft box carrying the OS name
  // and one-line uptime, then operating-system and hardware key blocks.
  import type { SystemStats, GpuDevice } from "$lib/types";
  import Uptime from "$lib/components/Uptime.svelte";
  import TauCetiMark from "$lib/components/TauCetiMark.svelte";
  import { Monitor } from "@lucide/svelte";
  import {
    formatDuration,
    formatGB,
    uptimeInfo,
    gpuSummary,
  } from "$lib/utils/dashboard.js";
  import { shortOs } from "$lib/utils/os-name.js";
  import { t } from "$lib/i18n";

  let {
    stats,
    gpus = [],
    started = null,
    capturedAt = 0,
    compact = false,
  }: {
    stats: SystemStats;
    gpus?: GpuDevice[];
    started?: [number, string] | null;
    capturedAt?: number;
    compact?: boolean;
  } = $props();

  const since = $derived(
    uptimeInfo(stats.uptime, started?.[0], (capturedAt || Date.now()) / 1000),
  );
  const units = $derived([
    $t("uptime.unit.d"),
    $t("uptime.unit.h"),
    $t("uptime.unit.m"),
  ] as [string, string, string]);
  const identity = $derived(stats.details.identity);
  const gpu = $derived(gpuSummary(gpus));
  const osName = $derived(
    identity.os_version ? shortOs(identity.os_version) : identity.platform,
  );
  const osRows = $derived(
    [
      [$t("detail.version"), identity.os_version],
      [$t("sys.kernelVersion"), identity.kernel_version],
      [$t("sys.arch"), identity.architecture],
      [$t("sys.kernelUptime"), formatDuration(since.kernel, $t)],
    ].filter(([, value]) => value != null && value !== ""),
  );
  const hwRows = $derived(
    [
      [$t("sys.processor"), identity.cpu_model],
      [$t("sys.phyCores"), identity.physical_cores?.toString() ?? null],
      [$t("sys.logCores"), stats.cpu_usage.length.toString()],
      [$t("sys.gpus"), gpu.name || null],
      [$t("sys.phyMem"), formatGB(stats.memory_total, 0)],
      [$t("sys.storageCap"), formatGB(stats.disk_total_bytes, 0)],
    ].filter(([, value]) => value != null),
  );
</script>

<section
  class="sysdetail"
  class:compact
  aria-label={$t("detail.aria", { title: $t("detail.system") })}
>
  <div class="head">
    <span class="host">{osName || $t("detail.system")}</span>
    <span class="check">{$t("sys.online")}</span>
  </div>

  <div class="softbox">
    <div class="sb-top">
      <Monitor class="size-4" aria-hidden="true" />
      <span class="sb-name">{osName}</span>
    </div>
    {#if Number.isFinite(since.seconds)}
      <Uptime seconds={since.seconds} {units} {compact} />
    {:else}
      <span class="muted">—</span>
    {/if}
    <span class="muted sb-label">{$t("sys.bootLabel")}</span>
  </div>

  <div class="block">
    <div class="blockname">
      <TauCetiMark /><span>{$t("sys.osSection")}</span>
    </div>
    {#each osRows as [label, value]}
      <div class="row">
        <span class="muted">{label}</span>
        <span class="value">{value}</span>
      </div>
    {/each}
  </div>

  <div class="block">
    <div class="blockname">
      <TauCetiMark /><span>{$t("sys.hwSection")}</span>
    </div>
    {#each hwRows as [label, value]}
      <div class="row">
        <span class="muted">{label}</span>
        <span class="value">{value}</span>
      </div>
    {/each}
  </div>
</section>

<style>
  .sysdetail {
    display: flex;
    flex-direction: column;
    padding-top: 22px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .host {
    font-size: 17px;
    font-weight: 535;
    letter-spacing: -0.035em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .check {
    color: var(--fob-ok);
    font-size: 13px;
  }
  .softbox {
    margin-top: 18px;
    border-radius: 14px;
    background: var(
      --veil,
      color-mix(in oklab, var(--foreground) 5%, transparent)
    );
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .sb-top {
    display: flex;
    align-items: center;
    gap: 9px;
    font-size: 15px;
    font-weight: 555;
  }
  .sb-label {
    font-size: 12.5px;
  }
  .block {
    border-top: 1px solid var(--border);
    margin-top: 20px;
    padding-top: 18px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .blockname {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 15px;
    font-weight: 555;
    letter-spacing: -0.025em;
    margin-bottom: 10px;
  }
  .row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    min-height: 30px;
    font-size: 13.5px;
    min-width: 0;
  }
  .muted {
    color: var(--muted-foreground);
    flex: none;
  }
  .value {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  /* 360px mini window: same blocks, smaller type, tighter boxes. */
  .compact {
    padding-top: 8px;
  }
  .compact .host {
    font-size: 14px;
  }
  .compact .check {
    font-size: 12px;
  }
  .compact .softbox {
    margin-top: 10px;
    padding: 12px 14px;
    border-radius: 10px;
  }
  .compact .sb-top {
    font-size: 13px;
  }
  .compact .blockname {
    font-size: 13px;
    margin-bottom: 6px;
  }
  .compact .block {
    margin-top: 12px;
    padding-top: 12px;
  }
  .compact .row {
    min-height: 24px;
    font-size: 12px;
  }
</style>
