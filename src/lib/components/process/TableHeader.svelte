<script lang="ts">
  import { dragReorder } from "$lib/utils/drag-reorder.js";
  import type { Process, Column } from "$lib/types";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Table from "$lib/components/ui/table/index.js";
  import { ArrowDown, ArrowUp, ChevronsDownUp } from "@lucide/svelte";
  import { t } from "$lib/i18n";
  import { clampManual } from "$lib/utils/table-layout.js";
  export let columns: Column[];
  export let sortConfig: { field: keyof Process; direction: "asc" | "desc" };
  export let onToggleSort: (field: keyof Process) => void;
  export let treeView = false;
  export let expandedCount = 0;
  export let searchActive = false;
  export let onCollapseAll: () => void = () => {};
  export let widths: Record<string, number>;
  export let onMoveColumn: (id: string, target: string, after: boolean) => void;
  export let onPreviewColumn: (
    move: { id: string; target: string; after: boolean } | null,
  ) => void;
  export let onDragChange: (id: string | null) => void = () => {};
  export let filler = 0;
  export let onResizePreview: (
    resize: { id: string; width: number } | null,
  ) => void = () => {};
  export let onResizeColumn: (id: string, width: number) => void = () => {};
  export let onResetColumn: (id: string) => void = () => {};
  $: shown = columns.filter((c) => c.visible);
  let row: HTMLTableRowElement | undefined;
  let resizing = "";
  /** Sorted metric headers light up in their series colour. */
  const sortTone = (id: string) =>
    id === "cpu_usage"
      ? "var(--fob-cpu)"
      : id === "gpu_usage"
        ? "var(--fob-gpu)"
        : id === "memory_usage"
          ? "var(--fob-memory)"
          : "var(--foreground)";

  function resize(e: PointerEvent, id: string) {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const edge = e.currentTarget as HTMLElement;
    const startX = e.clientX;
    const startWidth = widths[id];
    let width = startWidth;
    resizing = id;
    document.documentElement.dataset.resizing = "";
    edge.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) => {
      width = clampManual(startWidth + m.clientX - startX);
      onResizePreview({ id, width });
    };
    const finish = (save: boolean) => {
      edge.removeEventListener("pointermove", move);
      edge.removeEventListener("pointerup", up);
      edge.removeEventListener("pointercancel", cancel);
      window.removeEventListener("keydown", escape, true);
      resizing = "";
      delete document.documentElement.dataset.resizing;
      onResizePreview(null);
      if (save && width !== startWidth) onResizeColumn(id, width);
    };
    const up = () => finish(true);
    const cancel = () => finish(false);
    const escape = (k: KeyboardEvent) => {
      if (k.key !== "Escape") return;
      k.preventDefault();
      k.stopPropagation();
      finish(false);
    };
    edge.addEventListener("pointermove", move);
    edge.addEventListener("pointerup", up);
    edge.addEventListener("pointercancel", cancel);
    window.addEventListener("keydown", escape, true);
  }
</script>

<Table.Header>
  <tr
    data-slot="table-row"
    class="border-b"
    bind:this={row}
    use:dragReorder={{
      ids: [...shown.map((c) => (c.id === "name" ? null : c.id)), null, null],
      onMove: onMoveColumn,
      onPreview: onPreviewColumn,
      onDragChange,
      handle: "button",
      cells: (id) => [
        ...(row
          ?.closest("table")
          ?.querySelectorAll<HTMLElement>(`tbody td[data-col="${id}"]`) ?? []),
      ],
    }}
    >{#each shown as column (column.id)}<Table.Head
        class={`${column.numeric ? "text-right" : ""} ${treeView && column.id === "name" ? "tree-name" : ""} ${column.id === "name" ? "pl-4" : ""}`}
        style={`width:${widths[column.id]}px`}
        aria-sort={sortConfig.field === column.id
          ? sortConfig.direction === "asc"
            ? "ascending"
            : "descending"
          : "none"}
        ><Button
          variant="ghost"
          size="sm"
          class={`-mx-1 h-8 max-w-[calc(100%+0.5rem)] px-1 text-[13px] ${sortConfig.field === column.id ? "" : "text-muted-foreground"}`}
          style={sortConfig.field === column.id
            ? `color:${sortTone(column.id)}`
            : undefined}
          onclick={() => onToggleSort(column.id)}
          ><span
            >{treeView && column.id === "cpu_usage"
              ? $t("col.familyCpu")
              : treeView && column.id === "memory_usage"
                ? $t("col.familyRam")
                : $t(`col.${column.id}`)}</span
          >{#if sortConfig.field === column.id}{#if sortConfig.direction === "asc"}<ArrowUp
                class="size-3"
              />{:else}<ArrowDown class="size-3" />{/if}{/if}</Button
        >{#if treeView && column.id === "name"}<button
            class="collapse-all"
            disabled={searchActive || expandedCount === 0}
            title={$t("toolbar.collapseAll")}
            aria-label={$t("toolbar.collapseAll")}
            onclick={(e) => {
              e.stopPropagation();
              onCollapseAll();
            }}
            ><ChevronsDownUp class="size-3" />{$t(
              "toolbar.collapseAll",
            )}</button
          >{/if}<span
          class="col-resize"
          aria-hidden="true"
          data-active={resizing === column.id ? "" : undefined}
          onpointerdown={(e) => resize(e, column.id)}
          ondblclick={(e) => {
            e.stopPropagation();
            onResetColumn(column.id);
          }}
        ></span></Table.Head
      >{/each}<Table.Head
      class="col-filler p-0"
      aria-hidden="true"
      style={`width:${filler}px`}
    ></Table.Head><Table.Head class="actions-heading w-24 pr-4 text-right"
      >{$t("col.actions")}</Table.Head
    ></tr
  ></Table.Header
>

<style>
  /* Compact inline “collapse all” inside the process-name header (tree
     view); never triggers the header sort. */
  .collapse-all {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-left: 8px;
    padding: 2px 7px;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: color-mix(in srgb, var(--foreground) 4%, transparent);
    font-size: 11px;
    font-weight: 520;
    color: var(--muted-foreground);
    vertical-align: middle;
  }
  .collapse-all:hover:not(:disabled) {
    background: color-mix(in srgb, var(--foreground) 8%, transparent);
    color: var(--foreground);
  }
  .collapse-all:disabled {
    opacity: 0.45;
    cursor: default;
  }
  /* Open header: a light rounded band over the glass, no grey slab, no hard
     bottom line (app.css paints the tint). */
  :global(thead) {
    background: transparent;
  }
  :global(thead tr) {
    border-bottom: none;
  }
</style>
