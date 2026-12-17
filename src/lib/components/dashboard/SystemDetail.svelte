<script lang="ts">
  // winperf: the Aurora "system" drawer body: OS and hardware identity,
  // uptime on one line (Uptime.svelte), kernel uptime and boot time. All
  // readings come from the real system stats; anything the OS does not
  // report stays as the app's own unavailable state.
  import type { SystemStats } from "$lib/types";
  import Uptime from "$lib/components/Uptime.svelte";
  import TauCetiMark from "$lib/components/TauCetiMark.svelte";
  import { formatDuration, uptimeInfo } from "$lib/utils/dashboard.js";
  import { shortOs } from "$lib/utils/os-name.js";
  import { t } from "$lib/i18n";
  import { gpuSummary } from "$lib/utils/dashboard.js";
  import type { GpuDevice } from "$lib/types";

  let {
    stats,
    gpus = [],
    started = null,
    capturedAt = 0,
  }: {
    stats: SystemStats;
    gpus?: GpuDevice[];
    started?: [number, string] | null;
    capturedAt?: number;
  } = $props();

  const since = $derived(
    uptimeInfo(stats.uptime, started?.[0], (capturedAt || Date.now()) / 1000),
  );
  const units = $derived([
    $t("uptime.unit.d"),
    $t("uptime.unit.h"),
    $t("uptime.unit.m"),
  ] as [string, string, string]);
  const bootedAt = $derived(
    started
      ? new Date(started[0] * 1000)
      : new Date((capturedAt || Date.now()) - stats.uptime * 1000),
  );
  const identity = $derived(stats.details.identity);
  const gpu = $derived(gpuSummary(gpus));
  const rows = $derived(
    [
      [
        $t("stats.os"),
        identity.os_version ? shortOs(identity.os_version) : null,
        identity.os_version ?? null,
      ],
      ["CPU", identity.cpu_model ?? null, identity.cpu_model ?? null],
      [
        $t("detail.coresThreads", {
          c: identity.physical_cores ?? "?",
          n: stats.cpu_usage.length,
        }),
        null,
        null,
      ],
      ["GPU", gpu.name || null, gpu.name || null],
    ].filter(([, value]) => value != null),
  );
</script>

<section
  class="sysdetail"
  aria-label={$t("detail.aria", { title: $t("detail.system") })}
>
  <div class="block">
    <div class="blockname">
      <TauCetiMark /><span>{$t("sys.identity")}</span>
    </div>
    {#each rows as [label, value, full]}
      <div class="row">
        <span class="muted">{label}</span>
        <span class="value" title={full ?? undefined}>{value}</span>
      </div>
    {/each}
  </div>
  <div class="block">
    <div class="blockname"><TauCetiMark /><span>{$t("sys.uptime")}</span></div>
    {#if Number.isFinite(since.seconds)}
      <Uptime seconds={since.seconds} {units} />
    {:else}
      <span class="muted">—</span>
    {/if}
    <div class="row">
      <span class="muted">{$t("stats.kernel")}</span>
      <span class="value tabular-nums">{formatDuration(since.kernel, $t)}</span>
    </div>
    <div class="row">
      <span class="muted">{$t("sys.booted")}</span>
      <span class="value"
        >{bootedAt.toLocaleString(undefined, {
          month: "numeric",
          day: "numeric",
          hour: "2-digit",
          minute: "2-digit",
          hourCycle: "h23",
        })}</span
      >
    </div>
  </div>
</section>

<style>
  .sysdetail {
    display: flex;
    flex-direction: column;
    gap: 22px;
    padding-top: 20px;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .blockname {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 15px;
    font-weight: 635;
  }
  .row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    font-size: 13px;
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
  }
</style>
