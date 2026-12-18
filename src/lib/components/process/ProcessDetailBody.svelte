<script lang="ts">
  // winperf: the process detail body, rebuilt to the Aurora reference:
  // identity head with PID, three hero readings, process info grid, disk
  // activity, mono command line and three fold-out blocks. Everything is
  // real process data; the environment list loads on demand and stays
  // behind the privacy note (pd.envNote).
  import { onDestroy, tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import type { Process } from "$lib/types";
  import { formatBytes, formatDate } from "$lib/utils";
  import { rate } from "$lib/definitions/columns";
  import ProcessIcon from "./ProcessIcon.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Copy, X, ArrowUpRight, Check } from "@lucide/svelte";
  import { t } from "$lib/i18n";
  import { formatGB, formatHms } from "$lib/utils/dashboard.js";
  import { statusLabel } from "$lib/utils/process-status";
  export let process: Process | null = null;
  export let processes: Process[] = [];
  export let onShowDetails: (process: Process) => void;
  export let onKillProcess: ((process: Process) => void) | null = null;
  $: children = process ? processes.filter((p) => p.ppid === process.pid) : [];
  $: parent = process
    ? processes.find((p) => p.pid === process.ppid)
    : undefined;
  let environment: string[] | null = null;
  let environmentRequest: Promise<string[]> | null = null;
  let inspectedIdentity = "";

  $: inspect(process);
  onDestroy(() => (environmentRequest = null));

  async function copyText(text: string) {
    try {
      await navigator.clipboard.writeText(text);
    } catch {}
  }

  function inspect(target: Process | null) {
    const identity = target
      ? `${target.pid}:${target.start_time}:${target.environment_id ?? ""}`
      : "";
    if (identity === inspectedIdentity) return;
    inspectedIdentity = identity;
    environment = null;
    environmentRequest = null;
    if (!target) return;

    void tick().then(() => {
      if (inspectedIdentity !== identity) return;
    });

    const request = invoke<string[]>("process_environment", {
      pid: target.pid,
      startTime: target.start_time,
      environmentId: target.environment_id,
    }).catch(() => []);
    environmentRequest = request;
    void request.then((variables) => {
      if (environmentRequest === request) environment = variables;
    });
  }
</script>

{#if process}
  <div class="pd-body">
    <div class="head">
      <ProcessIcon pid={process.pid} startTime={process.start_time} size={28} />
      <span class="pname" title={process.name}>{process.name}</span>
      <span class="muted pid">{$t("pd.pid", { v: process.pid })}</span>
    </div>

    <div class="readings">
      <span class="reading first">
        <span class="rlabel">CPU</span>
        <span class="bigv"
          >{process.cpu_usage == null
            ? "—"
            : process.cpu_usage.toFixed(1)}<small>%</small></span
        >
      </span>
      <span class="reading">
        <span class="rlabel">GPU</span>
        <span class="bigv"
          >{process.gpu_usage == null
            ? "—"
            : process.gpu_usage.toFixed(1)}<small>%</small></span
        >
      </span>
      <span class="reading">
        <span class="rlabel">{$t("dash.memory")}</span>
        <span class="bigv"
          >{formatGB(process.memory_usage, 2).replace(" GB", "")}<small
            >GB</small
          ></span
        >
      </span>
    </div>

    <div class="block">
      <div class="blockname">
        <span>{$t("pd.info")}</span>
        <span class="check" class:run={process.status === "Running"}
          >{#if process.status === "Running"}<Check
              class="size-3.5"
            />{/if}{statusLabel(process.status, $t)}</span
        >
      </div>
      <div class="factD">
        <div class="datum">
          <span class="muted">{$t("pd.runTime")}</span><b
            >{formatHms(process.run_time, $t)}</b
          >
        </div>
        <div class="datum">
          <span class="muted">{$t("pd.threads")}</span><b
            >{process.threads ?? "—"}</b
          >
        </div>
        <div class="datum">
          <span class="muted">{$t("pd.user")}</span><b>{process.user}</b>
        </div>
        <div class="datum">
          <span class="muted">{$t("pd.session")}</span><b
            >{process.session_id ?? "—"}</b
          >
        </div>
      </div>
      <div class="datum">
        <span class="muted">{$t("pd.parent")}</span>
        {#if parent}
          <button
            type="button"
            class="dlink"
            onclick={() => onShowDetails(parent)}
            >{parent.name} · {process.ppid}<ArrowUpRight size={14} /></button
          >
        {:else}
          <b>{$t("pd.parentGone", { v: process.ppid })}</b>
        {/if}
      </div>
      <div class="datum">
        <span class="muted">{$t("pd.started")}</span><b
          >{formatDate(process.start_time)}</b
        >
      </div>
      <div class="datum">
        <span class="muted">{$t("pd.virtualLabel")}</span><b
          >{formatBytes(process.virtual_memory)}</b
        >
      </div>
    </div>

    <div class="block">
      <div class="blockname"><span>{$t("pd.diskActivity")}</span></div>
      <div class="datum">
        <span class="muted">↓ {$t("pd.readR")}</span><b
          >{rate(process.disk_read)}</b
        >
      </div>
      <div class="datum">
        <span class="muted">↑ {$t("pd.writeR")}</span><b
          >{rate(process.disk_write)}</b
        >
      </div>
    </div>

    <div class="block">
      <div class="blockname">
        <span>{$t("pd.command")}</span>
        {#if onKillProcess}
          <button
            type="button"
            class="dlink"
            onclick={() => copyText(process.command || process.name)}
            ><Copy size={14} />{$t("pd.copyCommand")}</button
          >
        {/if}
      </div>
      <code data-selectable>{process.command || "—"}</code>
      {#if onKillProcess}
        <div class="acts">
          <Button
            variant="destructive"
            size="sm"
            aria-label={$t("proc.endAria", { v: process.name })}
            onclick={() => onKillProcess?.(process)}
            ><X size={14} />{$t("proc.end")}</Button
          >
        </div>
      {/if}
    </div>

    <details>
      <summary>{$t("pd.cwd")}</summary>
      <p class="mono" data-selectable>{process.root || "—"}</p>
    </details>

    <details>
      <summary>{$t("pd.childrenN", { n: children.length })}</summary>
      {#if children.length}
        {#each children as child (child.pid)}
          <div class="datum">
            <button
              type="button"
              class="dlink"
              onclick={() => onShowDetails(child)}
              >{child.name}<ArrowUpRight size={14} /></button
            ><b
              >{child.cpu_usage == null
                ? "—"
                : `${child.cpu_usage.toFixed(1)}%`}&nbsp;&nbsp;{formatBytes(
                child.memory_usage,
              )}</b
            >
          </div>
        {/each}
      {:else}
        <p class="note">{$t("pd.noChildren")}</p>
      {/if}
    </details>

    <details>
      <summary
        >{environment === null
          ? $t("pd.envTitle")
          : $t("pd.env", { n: environment.length })}</summary
      >
      <p class="note">{$t("pd.envNote")}</p>
      <div class="envbox" data-selectable>
        {#if environment === null}
          <p class="note" role="status">{$t("pd.envLoading")}</p>
        {:else if environment.length}
          {#each environment as env}
            <p class="env">{env}</p>
          {/each}
        {:else}
          <p class="note">{$t("pd.noEnv")}</p>
        {/if}
      </div>
    </details>
  </div>
{/if}

<style>
  .pd-body {
    display: flex;
    flex-direction: column;
    padding-top: 22px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .pname {
    font-size: 21px;
    font-weight: 560;
    letter-spacing: -0.03em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pid {
    margin-left: auto;
    font-size: 12.5px;
  }
  .muted {
    color: var(--muted-foreground);
  }
  .readings {
    display: flex;
    align-items: center;
    margin: 18px 0 6px;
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
  }
  .bigv {
    font-size: 25px;
    letter-spacing: -0.044em;
    font-weight: 510;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .bigv small {
    font-size: 0.61em;
    color: var(--muted-foreground);
    margin-left: 3px;
    font-weight: 425;
  }
  .block {
    border-top: 1px solid var(--border);
    margin-top: 18px;
    padding-top: 16px;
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
  .check {
    margin-left: auto;
    color: var(--fob-ok);
    font-size: 13px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .factD {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px 26px;
    padding-top: 4px;
    margin-bottom: 6px;
  }
  .factD .datum {
    display: block;
  }
  .factD .datum b {
    display: block;
    margin-top: 4px;
    font-size: 16px;
    font-weight: 480;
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
  .datum b {
    font-weight: 480;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .datum .muted {
    font-size: 13.5px;
  }
  .dlink {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 13px;
    color: var(--detail-accent, var(--fob-cpu));
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .blockname .dlink {
    margin-left: auto;
    font-weight: 470;
  }
  code {
    display: block;
    font-family: "JetBrains Mono", Consolas, "Liberation Mono", monospace;
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    letter-spacing: -0.015em;
    color: var(--muted-foreground);
    padding: 12px;
    background: var(
      --veil,
      color-mix(in oklab, var(--foreground) 6%, transparent)
    );
    border-radius: 9px;
    margin-top: 8px;
  }
  .acts {
    display: flex;
    justify-content: flex-end;
    margin-top: 10px;
  }
  details {
    border-top: 1px solid var(--border);
    margin-top: 15px;
    padding: 13px 0 0;
  }
  summary {
    cursor: pointer;
    font-weight: 505;
    font-size: 13.5px;
  }
  .mono {
    font-family: "JetBrains Mono", Consolas, monospace;
    font-size: 12px;
    color: var(--muted-foreground);
    margin: 8px 0 0;
    overflow-wrap: anywhere;
  }
  .envbox {
    max-height: 18rem;
    overflow: auto;
    margin-top: 8px;
    padding: 4px 0;
  }
  .env {
    margin: 0 0 8px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-family: "JetBrains Mono", Consolas, monospace;
    font-size: 12px;
  }
  .note {
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--muted-foreground);
    margin: 6px 0 0;
  }
</style>
