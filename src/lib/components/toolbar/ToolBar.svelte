<script lang="ts">
  import SearchBox from "./SearchBox.svelte";
  import FilterToggle from "./FilterToggle.svelte";
  import ColumnToggle from "./ColumnToggle.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Badge } from "$lib/components/ui/badge/index.js";
  import * as ToggleGroup from "$lib/components/ui/toggle-group/index.js";
  import { List, GitBranch, X } from "@lucide/svelte";
  import { t } from "$lib/i18n";
  import { statusLabel } from "$lib/utils/process-status";
  export let searchTerm: string;
  export let columns: {
    id: string;
    label: string;
    visible: boolean;
    required?: boolean;
  }[];
  export let totalProcesses = 0;
  export let matchingProcesses = 0;
  export let viewMode: "flat" | "tree" = "flat";
  export let onViewChange: (view: "flat" | "tree") => void;
  export let onClearFilters: () => void;
  export let filters: {
    cpu: { operator: string; value: number; enabled: boolean };
    gpu: { operator: string; value: number; enabled: boolean };
    ram: { operator: string; value: number; enabled: boolean };
    runtime: { operator: string; value: number; enabled: boolean };
    status: { values: string[]; enabled: boolean };
  };
  $: searchActive =
    !!searchTerm.trim() ||
    Object.values(filters).some((filter) => filter.enabled);
  $: activeFilters = [
    ...(searchTerm.trim()
      ? [$t("toolbar.chipSearch", { v: searchTerm.trim() })]
      : []),
    ...(filters.cpu.enabled
      ? [`CPU ${filters.cpu.operator} ${filters.cpu.value}%`]
      : []),
    ...(filters.gpu.enabled
      ? [`GPU ${filters.gpu.operator} ${filters.gpu.value}%`]
      : []),
    ...(filters.ram.enabled
      ? [`${$t("filter.ram")} ${filters.ram.operator} ${filters.ram.value} MB`]
      : []),
    ...(filters.runtime.enabled
      ? [
          `${$t("filter.runtime")} ${filters.runtime.operator} ${filters.runtime.value} ${$t("filter.min")}`,
        ]
      : []),
    ...(filters.status.enabled
      ? [
          $t("toolbar.chipStatus", {
            v: filters.status.values.map((s) => statusLabel(s, $t)).join(", "),
          }),
        ]
      : []),
  ];
</script>

<div class="toolbar shrink-0">
  <div class="flex items-center gap-3">
    <h2 class="page-title">
      {$t("toolbar.processes")}
      <span class="count-badge">{totalProcesses.toLocaleString()}</span>
    </h2>
    <SearchBox bind:searchTerm /><FilterToggle bind:filters />
    <div class="ml-auto flex shrink-0 items-center gap-2">
      <ToggleGroup.Root
        type="single"
        value={viewMode}
        onValueChange={(value) => {
          if (value === "flat" || value === "tree") onViewChange(value);
        }}
        variant="outline"
        size="sm"
        aria-label={$t("toolbar.view")}
      >
        <ToggleGroup.Item value="flat" aria-label={$t("toolbar.listView")}
          ><List class="size-3.5" />{$t("toolbar.list")}</ToggleGroup.Item
        >
        <ToggleGroup.Item value="tree" aria-label={$t("toolbar.treeView")}
          ><GitBranch class="size-3.5" />{$t("toolbar.tree")}</ToggleGroup.Item
        >
      </ToggleGroup.Root><ColumnToggle {columns} />
    </div>
  </div>
  {#if searchActive}
    <div
      class="mt-2 flex flex-wrap items-center gap-2 text-xs text-muted-foreground"
    >
      {#if searchActive}<span
          >{$t("toolbar.matching", {
            n: matchingProcesses.toLocaleString(),
            m: totalProcesses.toLocaleString(),
          })}</span
        >{#each activeFilters as label}<Badge
            variant="secondary"
            class="max-w-64 font-normal"
            ><span class="truncate" title={label}>{label}</span></Badge
          >{/each}<Button
          variant="ghost"
          size="sm"
          class="h-6 px-2 text-xs"
          onclick={onClearFilters}
          ><X class="size-3" />{$t("toolbar.clearAll")}</Button
        >{/if}
    </div>
  {/if}
</div>

<style>
  /* Roomy top row: ~74px tall, aligned with the page title baseline. */
  .toolbar {
    padding: 22px 0 18px;
  }
  .toolbar > div:first-child {
    height: 40px;
  }
  .page-title {
    font-size: 25px;
    font-weight: 540;
    letter-spacing: -0.045em;
    line-height: 1.2;
    display: flex;
    align-items: center;
    gap: 10px;
    margin-right: 4px;
  }
  :global(html[lang^="zh"]) .page-title {
    font-size: 23px;
  }
  .count-badge {
    padding: 2px 8px;
    border-radius: 8px;
    background: var(--muted);
    color: var(--muted-foreground);
    font-size: 12px;
    font-weight: 560;
    letter-spacing: 0;
  }
</style>
