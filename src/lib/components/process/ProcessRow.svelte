<script lang="ts">
  import type { Process, Column, ProcessTreeRow } from "$lib/types";
  import { ProcessIcon } from "$lib/components";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Badge } from "$lib/components/ui/badge/index.js";
  import * as Table from "$lib/components/ui/table/index.js";
  import { ChevronRight, ChevronDown, Pin, Ellipsis } from "@lucide/svelte";
  import { t } from "$lib/i18n";
  import { statusLabel } from "$lib/utils/process-status";
  import { procRowOf } from "$lib/utils/process-menu.js";
  import { rowValue } from "$lib/utils/process-tree.js";
  export let process: Process;
  export let columns: Column[];
  export let isPinned: boolean;
  export let isHighUsage: boolean;
  export let tree: ProcessTreeRow | null = null;
  export let expansionLocked = false;
  export let onToggleExpand: (key: string) => void = () => {};
  export let onShowDetails: (process: Process) => void;
  export let onRowMenu: (menu: {
    process: Process;
    x: number;
    y: number;
    row: HTMLElement;
  }) => void = () => {};
  /** Physical memory total, for the memory bar normalization. */
  export let memoryTotal = 0;

  function openMenu(x: number, y: number, target: EventTarget | null) {
    const row = procRowOf(target) as HTMLElement | null;
    if (row) onRowMenu({ process, x, y, row });
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex a11y_no_noninteractive_element_interactions (The row is only a tab stop and a key handler: it is where Shift+F10 opens the row's menu. The name button, chevron and action buttons stay the interactive controls.) -->
<Table.Row
  data-pinned={isPinned}
  data-high-usage={isHighUsage}
  data-process-row={process.pid}
  class="proc-row"
  data-app-row={tree?.summary ? process.pid : undefined}
  tabindex={0}
  oncontextmenu={(event) => {
    event.preventDefault();
    event.stopPropagation();
    window.getSelection()?.removeAllRanges();
    openMenu(event.clientX, event.clientY, event.currentTarget);
  }}
  onkeydown={(event) => {
    if (event.key !== "ContextMenu" && !(event.shiftKey && event.key === "F10"))
      return;
    const row = procRowOf(event.currentTarget) as HTMLElement | null;
    if (!row) return;
    event.preventDefault();
    const rect = row.getBoundingClientRect();
    openMenu(rect.left + 12, rect.top + rect.height / 2, row);
  }}
  >{#each columns.filter((c) => c.visible) as column (column.id)}
    {@const value = tree ? rowValue(tree, column.id) : process[column.id]}
    {@const partial = tree?.summary?.partial.has(column.id)}
    {@const display =
      value == null
        ? "—"
        : column.format
          ? column.format(value, $t)
          : String(value)}
    <Table.Cell
      data-col={column.id}
      class={`${column.numeric ? "text-right font-mono text-xs" : ""} ${column.id === "name" ? "overflow-hidden pl-4" : ""} ${tree && column.id === "name" ? "tree-name" : ""}`}
      ><div
        class={column.id === "name"
          ? ""
          : `max-w-72 truncate ${column.numeric ? "ml-auto" : ""}`}
        title={column.id === "name"
          ? undefined
          : partial
            ? $t(
                column.id === "cpu_usage"
                  ? "proc.familyCpuMissing"
                  : "proc.partialReading",
              )
            : value == null
              ? $t("proc.noReading")
              : tree?.summary && column.id in tree.summary.values
                ? $t(
                    column.id === "memory_usage"
                      ? "proc.familyRam"
                      : "proc.appSum",
                    { n: tree.childCount },
                  )
                : display}
      >
        {#if column.id === "name"}<div
            class="flex min-w-0 items-center gap-2"
            style:padding-left={tree
              ? `${Math.min(tree.depth, 10) * 16}px`
              : undefined}
          >
            {#if tree}{#if tree.childCount > 0}<Button
                  variant="ghost"
                  size="icon-xs"
                  disabled={expansionLocked}
                  aria-expanded={tree.expanded}
                  aria-label={$t(
                    tree.expanded ? "proc.collapseAria" : "proc.expandAria",
                    { v: process.name },
                  )}
                  title={expansionLocked ? $t("proc.lockedBranch") : undefined}
                  onclick={() => tree && onToggleExpand(tree.key)}
                  >{#if tree.expanded}<ChevronDown />{:else}<ChevronRight
                    />{/if}</Button
                >{:else}<span class="size-6 shrink-0" aria-hidden="true"
                ></span>{/if}{/if}<ProcessIcon
              pid={process.pid}
              startTime={process.start_time}
            /><Button
              variant="link"
              class="h-auto min-w-0 shrink justify-start truncate p-0 text-left text-[13px] font-normal text-foreground"
              title={process.name}
              onclick={() => onShowDetails(process)}
              ><span class="max-w-64 truncate">{process.name}</span></Button
            >{#if tree && tree.childCount > 1}<Badge
                variant="secondary"
                class="px-1.5 text-[10px] font-normal"
                title={$t("proc.familyCount", { n: tree.childCount })}
                >{tree.childCount}</Badge
              >{/if}{#if isPinned}<Pin
                class="size-3 shrink-0 fill-primary/20 text-primary"
              />{/if}
          </div>
        {:else if value == null}<span class="text-muted-foreground">—</span>
        {:else if column.id === "cpu_usage" || column.id === "gpu_usage"}
          {@const tone =
            column.id === "cpu_usage" ? "var(--fob-cpu)" : "var(--fob-gpu)"}
          <span class="cell-metric">
            <span class="cell-track"
              ><span
                style={`width:${Math.min(100, Math.max(0, Number(value)))}%;background:${tone}`}
              ></span></span
            ><span
              class="cell-num"
              class:hot={Number(value) > 50}
              style={`color:${tone}`}>{display}</span
            >
          </span>
        {:else if column.id === "memory_usage" && memoryTotal > 0}
          <span class="cell-metric">
            <span class="cell-track"
              ><span
                style={`width:${Math.min(100, (Number(value) / memoryTotal) * 100).toFixed(1)}%;background:var(--fob-memory)`}
              ></span></span
            ><span class="cell-num" style="color:var(--fob-memory)"
              >{display}</span
            >
          </span>
        {:else if column.id === "status"}<span
            class="flex items-center gap-1.5 text-xs text-muted-foreground"
            ><span
              class="size-1.5 shrink-0 rounded-full"
              style:background={process.status === "Running"
                ? "var(--status-running)"
                : process.status === "Zombie" || process.status === "Stopped"
                  ? "var(--status-stopped)"
                  : "var(--status-idle)"}
            ></span>{statusLabel(process.status, $t)}</span
          >
        {:else if column.format}{partial ? "? " : ""}{display}
        {:else}<span
            class={["pid", "ppid", "session_id"].includes(column.id)
              ? "font-mono text-xs text-muted-foreground"
              : column.id === "user"
                ? "text-muted-foreground"
                : ""}>{value ?? "—"}</span
          >{/if}
      </div></Table.Cell
    >{/each}<Table.Cell class="col-filler p-0" aria-hidden="true"
  ></Table.Cell><button
    type="button"
    class="row-menu"
    aria-label={$t("proc.rowMenu")}
    title={$t("proc.rowMenu")}
    onclick={(event) => {
      const rect = event.currentTarget.getBoundingClientRect();
      openMenu(rect.left - 8, rect.bottom + 4, event.currentTarget);
    }}><Ellipsis class="size-4" aria-hidden="true" /></button
  ></Table.Row
>

<style>
  /* One quiet “...” trigger per row instead of three icon buttons. */
  .row-menu {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    border: 0;
    border-radius: 8px;
    background: none;
    color: var(--muted-foreground);
    cursor: pointer;
  }
  .row-menu:hover {
    background: color-mix(in srgb, var(--foreground) 6%, transparent);
    color: var(--foreground);
  }
  .proc-row {
    height: 46px;
  }
  .cell-metric {
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
    margin-left: auto;
  }
  .cell-track {
    width: 26px;
    height: 3px;
    border-radius: 2px;
    background: color-mix(in oklab, var(--foreground) 12%, transparent);
    overflow: hidden;
    flex: none;
  }
  .cell-track span {
    display: block;
    height: 100%;
    border-radius: 2px;
  }
  .cell-num {
    font-variant-numeric: tabular-nums;
    font-weight: 560;
    white-space: nowrap;
  }
  .cell-num.hot {
    font-weight: 700;
  }
</style>
