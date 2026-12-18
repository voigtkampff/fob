<script lang="ts">
  // winperf: disk-health drawer body, rebuilt to the reference: one block
  // per physical disk with the life ring, drive info and S.M.A.R.T. rows.
  // Every number stays as reported — no data, no permission or an asleep
  // drive all keep their honest states.
  import { invoke } from "@tauri-apps/api/core";
  import type { DiskHealthReport, PhysicalDisk } from "$lib/types";
  import {
    BUS_NAMES,
    diskAlert,
    driveWarnings,
    formatCount,
    formatDecimalBytes,
    operationalBad,
    queryNote,
    watchDiskHealth,
    type DiskHealthView,
  } from "$lib/utils/disk-health.js";
  import DonutRing from "./DonutRing.svelte";
  import { Check, ArrowUpRight } from "@lucide/svelte";
  import TauCetiMark from "$lib/components/TauCetiMark.svelte";
  import { t } from "$lib/i18n";

  let { onBackStorage = null }: { onBackStorage?: (() => void) | null } =
    $props();

  let view = $state<DiskHealthView>({ kind: "loading" });
  let pending = $state(false);
  $effect(() =>
    watchDiskHealth(
      () => invoke<DiskHealthReport>("disk_health"),
      (next, refreshing) => {
        view = next;
        pending = refreshing;
      },
    ),
  );

  const bus = (d: PhysicalDisk) => BUS_NAMES[d.bus] ?? $t(`dh.bus.${d.bus}`);
  const diskName = (d: PhysicalDisk) =>
    d.number == null ? $t("dh.diskNoNumber") : $t("dh.disk", { n: d.number });
  const time = (ms: number) =>
    new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  const hex = (code: number) => (code >>> 0).toString(16).toUpperCase();
  /** Life-left percentage when the drive reports one. */
  const lifeLeft = (d: PhysicalDisk) => {
    const used =
      d.nvme.kind === "ok"
        ? d.nvme.log.percent_used
        : d.ata.kind === "ok"
          ? d.ata.stats.percent_used
          : null;
    return used == null ? null : Math.max(0, 100 - used);
  };
</script>

<div class="dh" class:multi={view.kind === "ok" && view.disks.length > 1}>
  {#if view.kind === "loading" || view.kind === "pending"}
    <p class="note">{$t("dh.loading")}</p>
  {:else if view.kind === "failed"}
    <p class="note">{$t("dh.failed", { v: view.message })}</p>
  {:else if view.kind === "unavailable"}
    <p class="note">{$t("dh.windowsOnly")}</p>
  {:else if view.kind === "ok"}
    <div class="disks">
      {#each view.disks as d (d.number ?? d.model)}
        {@const note = queryNote(d)}
        {@const life = lifeLeft(d)}
        {@const temp =
          d.nvme.kind === "ok"
            ? d.nvme.log.temperature_c
            : d.ata.kind === "ok"
              ? d.ata.stats.temperature_c
              : null}
        {@const spare =
          d.nvme.kind === "ok" ? d.nvme.log.available_spare : null}
        <div class="disk" class:alert={diskAlert(d)}>
          <div class="head">
            <span class="model" title={d.model ?? ""}
              >{d.model ?? $t("dh.diskNoModel")}</span
            >
            <span class="disk-tag"
              >{diskName(d)}{d.volumes.length
                ? ` · ${d.volumes.join(" · ")}`
                : ""}</span
            >
          </div>

          {#if life != null}
            <div class="donutRow">
              <DonutRing percent={life} color="var(--fob-io)" />
              <div class="kvcol">
                <div class="datum">
                  <span class="muted">{$t("dh.remainLife")}</span><b
                    >{life.toFixed(0)}%</b
                  >
                </div>
                <div class="datum">
                  <span class="muted">{$t("dh.temp")}</span><b
                    >{temp == null ? "—" : `${temp} °C`}</b
                  >
                </div>
                <div class="datum">
                  <span class="muted">{$t("dh.spare")}</span><b
                    >{spare == null ? "—" : `${spare}%`}</b
                  >
                </div>
              </div>
            </div>
          {/if}

          <div class="block">
            <div class="blockname">
              <TauCetiMark /><span>{$t("dh.info")}</span>
              {#if diskAlert(d)}
                <span class="warn">{$t("dh.warnTitle")}</span>
              {:else if d.windows.kind === "ok"}
                <span class="check"><Check size={14} />{$t("dh.noWarn")}</span>
              {/if}
            </div>
            <div class="datum">
              <span class="muted">{$t("dh.windows")}</span>
              {#if d.windows.kind === "ok"}
                <b
                  class:bad={d.windows.health === "warning" ||
                    d.windows.health === "unhealthy"}
                  >{$t(
                    `dh.health.${d.windows.health}`,
                  )}{#each d.windows.operational.filter((o) => o.kind !== "ok") as o}<span
                      class:bad={operationalBad(o)}
                      >{" · "}{o.kind === "other"
                        ? $t("dh.op.other", { v: o.code })
                        : $t(`dh.op.${o.kind}`)}</span
                    >{/each}</b
                >
              {:else if d.windows.kind === "not_reported"}
                <span class="muted">{$t("dh.windowsNotReported")}</span>
              {:else}
                <span class="muted">
                  {$t("dh.windowsFailed", { v: hex(d.windows.code) })}
                </span>
              {/if}
            </div>
            <div class="datum">
              <span class="muted">{$t("dh.iface")}</span><b>{bus(d)}</b>
            </div>
            {#if d.nvme.kind === "ok" && d.nvme.log.spare_threshold != null}
              <div class="datum">
                <span class="muted">{$t("dh.spareThreshold")}</span><b
                  >{d.nvme.log.spare_threshold}%</b
                >
              </div>
            {/if}
          </div>

          {#if d.nvme.kind === "ok" || d.ata.kind === "ok"}
            {@const log = d.nvme.kind === "ok" ? d.nvme.log : null}
            {@const ata = d.ata.kind === "ok" ? d.ata.stats : null}
            <div class="block">
              <div class="blockname">
                <TauCetiMark /><span>{$t("dh.smart")}</span>
              </div>
              {#if (log?.percent_used ?? ata?.percent_used) != null}
                <div class="datum">
                  <span class="muted" title={$t("dh.usedNote")}
                    >{$t("dh.used")}</span
                  ><b title={$t("dh.usedNote")}
                    >{log?.percent_used ?? ata?.percent_used}%</b
                  >
                </div>
              {/if}
              {#if (log?.data_read_bytes ?? ata?.data_read_bytes) != null}
                <div class="datum">
                  <span class="muted">{$t("dh.read")}</span><b
                    >{formatDecimalBytes(
                      log?.data_read_bytes ?? ata?.data_read_bytes ?? 0,
                    )}</b
                  >
                </div>
              {/if}
              {#if (log?.data_written_bytes ?? ata?.data_written_bytes) != null}
                <div class="datum">
                  <span class="muted">{$t("dh.written")}</span><b
                    >{formatDecimalBytes(
                      log?.data_written_bytes ?? ata?.data_written_bytes ?? 0,
                    )}</b
                  >
                </div>
              {/if}
              {#if (log?.power_on_hours ?? ata?.power_on_hours) != null}
                <div class="datum">
                  <span class="muted">{$t("dh.powerOn")}</span><b
                    >{$t("dh.hours", {
                      n: formatCount(
                        log?.power_on_hours ?? ata?.power_on_hours ?? 0,
                      ),
                    })}</b
                  >
                </div>
              {/if}
              {#if (log?.power_cycles ?? ata?.power_cycles) != null}
                <div class="datum">
                  <span class="muted">{$t("dh.cycles")}</span><b
                    >{formatCount(
                      log?.power_cycles ?? ata?.power_cycles ?? 0,
                    )}</b
                  >
                </div>
              {/if}
              {#if log?.unsafe_shutdowns != null}
                <div class="datum">
                  <span class="muted">{$t("dh.unsafe")}</span><b
                    >{formatCount(log.unsafe_shutdowns)}</b
                  >
                </div>
              {/if}
              {#if log?.media_errors != null}
                <div class="datum">
                  <span class="muted">{$t("dh.mediaErrors")}</span><b
                    class:bad={log.media_errors > 0}
                    >{formatCount(log.media_errors)}</b
                  >
                </div>
              {/if}
              {#if log?.error_log_entries != null}
                <div class="datum">
                  <span class="muted">{$t("dh.errorLog")}</span><b
                    >{formatCount(log.error_log_entries)}</b
                  >
                </div>
              {/if}
              {#if log && log.warning_temp_minutes > 0}
                <div class="datum">
                  <span class="muted">{$t("dh.hotMinutes")}</span><b
                    >{$t("dh.minutes", {
                      n: formatCount(log.warning_temp_minutes),
                    })}</b
                  >
                </div>
              {/if}
            </div>
          {/if}

          {#if driveWarnings(d).length}
            <div class="warnings" role="status">
              <span class="small strong">{$t("dh.warnTitle")}</span>
              {#each driveWarnings(d) as key}<span class="small"
                  >{$t(`dh.warn.${key}`)}</span
                >{/each}
            </div>
          {/if}
          {#if note}
            <p class="note">{$t(note.key, note.vars)}</p>
          {/if}
        </div>
      {:else}
        <p class="note">{$t("dh.none")}</p>
      {/each}
    </div>
    <div class="dh-foot">
      {#if onBackStorage}
        <button type="button" class="dlink" onclick={onBackStorage}>
          {$t("detail.backToStorage")}<ArrowUpRight
            size={14}
            aria-hidden="true"
          />
        </button>
      {/if}
      <p class="note">{$t("dh.checked", { v: time(view.checked_at_ms) })}</p>
    </div>
  {/if}
</div>

<style>
  .dh {
    display: flex;
    flex-direction: column;
    padding-top: 22px;
  }
  .disk {
    display: flex;
    flex-direction: column;
  }
  /* Two or more physical drives: each gets its own glass card so the
     boundary between disks is unmistakable; a lone disk stays open. */
  .disks {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .dh.multi .disk {
    padding: 18px 20px;
    border-radius: 14px;
    background: var(
      --veil,
      color-mix(in oklab, var(--foreground) 4.5%, transparent)
    );
    border: 1px solid var(--border);
  }
  /* keep light themes layered but never a pure-white slab */
  :global(html.light .dh.multi .disk) {
    background: color-mix(in oklab, var(--foreground) 2.8%, var(--background));
  }
  :global(html[data-theme="TauCeti"]) .dh.multi .disk {
    border-radius: 4px;
    background: color-mix(in srgb, var(--foreground) 3%, transparent);
  }
  .dh.multi .disk.alert {
    border-color: color-mix(
      in oklab,
      var(--peach, var(--fob-io)) 55%,
      var(--border)
    );
  }
  .dh.multi .model {
    font-size: 16px;
    font-weight: 560;
    letter-spacing: -0.03em;
  }
  .disk-tag {
    padding: 2px 8px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--foreground) 6%, transparent);
    border: 1px solid color-mix(in srgb, var(--border) 90%, transparent);
    font-size: 11.5px;
    color: var(--muted-foreground);
    flex-shrink: 0;
    white-space: nowrap;
  }
  :global(html[data-theme="TauCeti"]) .disk-tag {
    border-radius: 3px;
  }
  .dh.multi .donutRow {
    margin-top: 16px;
    gap: 24px;
  }
  .dh.multi .block {
    margin-top: 16px;
    padding-top: 14px;
    border-top-color: color-mix(in srgb, var(--border) 75%, transparent);
  }
  .dh.multi .blockname {
    font-size: 14px;
    margin-bottom: 8px;
  }
  .dh.multi .datum {
    min-height: 28px;
    font-size: 13px;
  }
  .dh.multi .datum > .muted {
    font-size: 13px;
  }
  .dh-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 20px;
    padding-top: 14px;
    border-top: 1px solid var(--border);
  }
  .dh-foot .dlink,
  .dh-foot .note {
    margin-top: 0;
  }
  .head {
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
  .block {
    border-top: 1px solid var(--border);
    margin-top: 20px;
    padding-top: 18px;
  }
  .blockname {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 15px;
    font-weight: 555;
    letter-spacing: -0.025em;
    margin-bottom: 10px;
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
  .datum > .muted {
    font-size: 13.5px;
  }
  .datum b {
    font-weight: 480;
    text-align: right;
    overflow-wrap: anywhere;
  }
  .check {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-left: auto;
    color: var(--fob-ok);
    font-size: 13px;
  }
  .warn {
    margin-left: auto;
    color: var(--peach, var(--fob-io));
    font-size: 13px;
  }
  .bad {
    color: var(--peach, var(--fob-io));
  }
  .dlink {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    margin-top: 16px;
    font-size: 13px;
    font-weight: 470;
    color: var(--detail-accent, var(--fob-io));
  }
  .warnings {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px 8px;
    margin-top: 12px;
    border-radius: 8px;
    color: var(--peach, var(--fob-io));
    background: color-mix(in oklab, var(--peach, #e8a) 12%, transparent);
  }
  .note {
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--muted-foreground);
    margin: 8px 0 0;
  }
  .strong {
    font-weight: 600;
  }
  .small {
    font-size: 11.5px;
  }
</style>
