<script lang="ts">
  // winperf: the process detail body shared by the Aurora drawer and the
  // legacy details sheet. Everything here is real process data; the
  // environment list loads on demand and stays behind the app's own privacy
  // note (pd.envNote).
  import { onDestroy, tick } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import type { Process } from "$lib/types";
  import { formatBytes, formatDate } from "$lib/utils";
  import { rate } from "$lib/definitions/columns";
  import ProcessIcon from "./ProcessIcon.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Badge } from "$lib/components/ui/badge/index.js";
  import { Progress } from "$lib/components/ui/progress/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as Table from "$lib/components/ui/table/index.js";
  import * as Collapsible from "$lib/components/ui/collapsible/index.js";
  import {
    Cpu,
    MemoryStick,
    Terminal,
    GitBranch,
    ChevronDown,
    ArrowUpRight,
    Copy,
    X,
  } from "@lucide/svelte";
  import { t } from "$lib/i18n";
  import { formatHms } from "$lib/utils/dashboard.js";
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
    <div class="pd-grid">
      <Card.Root size="sm" class="gap-2"
        ><Card.Header
          ><Card.Description class="flex items-center gap-2"
            ><Cpu class="size-4" />{$t("filter.cpu")}</Card.Description
          ></Card.Header
        ><Card.Content class="flex-1 justify-between gap-3"
          ><p class="text-2xl font-semibold tabular-nums">
            {process.cpu_usage == null
              ? "—"
              : `${process.cpu_usage.toFixed(1)}%`}
          </p>
          {#if process.cpu_usage != null}<Progress
              value={Math.min(100, Math.max(0, process.cpu_usage))}
              aria-label={$t("pd.cpuAria")}
              style={`--primary:var(--${process.cpu_usage > 80 ? "red" : process.cpu_usage > 50 ? "yellow" : "blue"})`}
            />{/if}</Card.Content
        ></Card.Root
      ><Card.Root size="sm" class="gap-2"
        ><Card.Header
          ><Card.Description class="flex items-center gap-2"
            ><MemoryStick class="size-4" />{$t("pd.resident")}</Card.Description
          ></Card.Header
        ><Card.Content class="flex-1 justify-between gap-3"
          ><p class="text-2xl font-semibold tabular-nums">
            {formatBytes(process.memory_usage)}
          </p>
          <p class="text-xs text-muted-foreground">
            {$t("pd.virtual", { v: formatBytes(process.virtual_memory) })}
          </p></Card.Content
        ></Card.Root
      >
    </div>
    <Card.Root size="sm"
      ><Card.Header
        ><Card.Title class="text-sm">{$t("pd.info")}</Card.Title></Card.Header
      ><Card.Content class="grid grid-cols-2 gap-x-6 gap-y-4 text-sm"
        >{#each [[$t("col.name"), process.name], [$t("col.user"), process.user], [$t("col.session_id"), process.session_id ?? $t("common.na")], [$t("pd.threads"), process.threads ?? $t("common.na")], [$t("pd.started"), formatDate(process.start_time)], [$t("col.run_time"), formatHms(process.run_time, $t)]] as [label, value]}<div
            class="min-w-0"
          >
            <p class="text-xs text-muted-foreground">{label}</p>
            <p class="mt-1 break-all" data-selectable>{value}</p>
          </div>{/each}
        <div>
          <p class="text-xs text-muted-foreground">{$t("pd.parent")}</p>
          {#if parent}<Button
              variant="link"
              size="sm"
              class="mt-1 h-auto whitespace-normal p-0 text-left text-xs"
              onclick={() => parent && onShowDetails(parent)}
              >{parent.name} · {process.ppid}<ArrowUpRight /></Button
            >{:else}<p class="mt-1 text-xs" data-selectable>
              {$t("pd.parentGone", { v: process.ppid })}
            </p>{/if}
        </div>
        <div>
          <p class="text-xs text-muted-foreground">{$t("pd.disk")}</p>
          <p class="mt-1 text-xs" data-selectable>
            {$t("pd.diskRw", {
              r: rate(process.disk_read),
              w: rate(process.disk_write),
            })}
          </p>
        </div></Card.Content
      ></Card.Root
    ><Card.Root size="sm"
      ><Card.Header
        ><Card.Title class="flex items-center gap-2 text-sm"
          ><Terminal class="size-4" />{$t("pd.commandRoot")}</Card.Title
        ></Card.Header
      ><Card.Content class="gap-4"
        ><div>
          <p class="mb-2 text-xs text-muted-foreground">
            {$t("col.command")}
          </p>
          <pre
            class="max-h-44 overflow-auto whitespace-pre-wrap break-all rounded-md border border-border bg-background p-3 font-mono text-xs"
            data-selectable>{process.command || $t("common.na")}</pre>
        </div>
        <div>
          <p class="text-xs text-muted-foreground">{$t("col.root")}</p>
          <p class="mt-1 break-all font-mono text-xs" data-selectable>
            {process.root || $t("common.na")}
          </p>
        </div></Card.Content
      ></Card.Root
    ><Card.Root size="sm"
      ><Card.Header
        ><Card.Title class="flex items-center gap-2 text-sm"
          ><GitBranch class="size-4" />{$t("pd.children")}<Badge
            variant="secondary">{children.length}</Badge
          ></Card.Title
        ></Card.Header
      ><Card.Content
        >{#if children.length}<Table.Root
            ><Table.Header
              ><Table.Row
                ><Table.Head>{$t("col.name")}</Table.Head><Table.Head
                  >PID</Table.Head
                ><Table.Head class="text-right">CPU</Table.Head><Table.Head
                  class="text-right">{$t("dash.memory")}</Table.Head
                ></Table.Row
              ></Table.Header
            ><Table.Body
              >{#each children as child}<Table.Row
                  ><Table.Cell
                    ><Button
                      variant="link"
                      size="sm"
                      class="h-auto max-w-64 justify-start whitespace-normal p-0 text-left text-xs"
                      onclick={() => onShowDetails(child)}
                      >{child.name}<ArrowUpRight class="size-3" /></Button
                    ></Table.Cell
                  ><Table.Cell class="font-mono text-xs">{child.pid}</Table.Cell
                  ><Table.Cell class="text-right font-mono text-xs"
                    >{child.cpu_usage == null
                      ? "—"
                      : `${child.cpu_usage.toFixed(1)}%`}</Table.Cell
                  ><Table.Cell class="text-right font-mono text-xs"
                    >{formatBytes(child.memory_usage)}</Table.Cell
                  ></Table.Row
                >{/each}</Table.Body
            ></Table.Root
          >{:else}<p class="text-sm text-muted-foreground">
            {$t("pd.noChildren")}
          </p>{/if}</Card.Content
      ></Card.Root
    ><Collapsible.Root
      ><Collapsible.Trigger
        class="flex w-full items-center justify-between gap-3 rounded-md border border-border bg-card p-4 text-sm font-medium focus-visible:outline-2 focus-visible:outline-ring"
        >{environment === null
          ? $t("pd.envTitle")
          : $t("pd.env", { n: environment.length })}<ChevronDown
          class="size-4"
        /></Collapsible.Trigger
      ><Collapsible.Content class="pt-3"
        ><p class="mb-3 text-xs text-muted-foreground">
          {$t("pd.envNote")}
        </p>
        <div
          class="max-h-72 overflow-auto rounded-md border border-border bg-card p-4"
          data-selectable
        >
          {#if environment === null}
            <p class="text-sm text-muted-foreground" role="status">
              {$t("pd.envLoading")}
            </p>
          {:else}
            {#each environment as env}<p
                class="mb-2 whitespace-pre-wrap break-all font-mono text-xs last:mb-0"
              >
                {env}
              </p>{:else}<p class="text-sm text-muted-foreground">
                {$t("pd.noEnv")}
              </p>{/each}
          {/if}
        </div>
      </Collapsible.Content>
    </Collapsible.Root>
    {#if onKillProcess}
      <div class="pd-actions">
        <Button
          variant="ghost"
          size="sm"
          onclick={() => copyText(process.command || process.name)}
          ><Copy class="size-3.5" />{$t("pd.copyCommand")}</Button
        >
        <Button
          variant="destructive"
          size="sm"
          aria-label={$t("proc.endAria", { v: process.name })}
          onclick={() => onKillProcess?.(process)}
          ><X class="size-3.5" />{$t("proc.end")}</Button
        >
      </div>
    {/if}
    <p class="text-xs text-muted-foreground">
      {$t("pd.foot")}
    </p>
  </div>
{/if}

<style>
  .pd-body {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .pd-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 16px;
  }
  .pd-actions {
    display: flex;
    justify-content: flex-end;
  }
</style>
