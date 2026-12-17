<script lang="ts">
  import { settingsStore } from "$lib/stores";
  import { ITEMS_PER_PAGE_OPTIONS } from "$lib/constants";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import * as NativeSelect from "$lib/components/ui/native-select/index.js";
  import { ChevronLeft, ChevronRight } from "@lucide/svelte";
  import { t } from "$lib/i18n";
  export let itemsPerPage: number;
  export let currentPage: number;
  export let totalPages: number;
  export let totalResults: number;
  export let resultLabel = "";
  $: options = ITEMS_PER_PAGE_OPTIONS.includes(itemsPerPage)
    ? ITEMS_PER_PAGE_OPTIONS
    : [itemsPerPage, ...ITEMS_PER_PAGE_OPTIONS];
  /** A five-page window around the current page, clamped to the range. */
  $: pageNums = Array.from(
    {
      length: Math.min(5, Math.max(1, totalPages)),
    },
    (_, i) =>
      Math.min(Math.max(1, currentPage - 2), Math.max(1, totalPages - 4)) + i,
  );
  function save() {
    currentPage = 1;
    settingsStore.updateConfig({
      behavior: { ...$settingsStore.behavior, itemsPerPage },
    });
  }
</script>

<footer class="pager shrink-0" aria-label={$t("page.aria")}>
  <span class="range"
    >{resultLabel ||
      $t("page.processes", { n: totalResults.toLocaleString() })}</span
  >
  <div class="right">
    <Label class="gap-2 text-xs font-normal text-muted-foreground"
      >{$t("page.rows")}<NativeSelect.Root
        bind:value={itemsPerPage}
        onchange={save}
        class="w-20"
        size="sm"
        aria-label={$t("page.rowsAria")}
        >{#each options as value}<option {value}>{value}</option
          >{/each}</NativeSelect.Root
      ></Label
    >
    <div class="pgs">
      <Button
        variant="outline"
        size="icon-sm"
        aria-label={$t("page.prev")}
        disabled={currentPage <= 1}
        onclick={() => currentPage--}><ChevronLeft /></Button
      >
      {#each pageNums as p (p)}
        <button
          class="pg"
          class:pg-active={p === currentPage}
          aria-current={p === currentPage ? "page" : undefined}
          onclick={() => (currentPage = p)}>{p}</button
        >
      {/each}
      <Button
        variant="outline"
        size="icon-sm"
        aria-label={$t("page.next")}
        disabled={currentPage >= totalPages}
        onclick={() => currentPage++}><ChevronRight /></Button
      >
    </div>
  </div>
</footer>

<style>
  .pager {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    /* 64px foot row, flush with the 38px page margins. */
    height: 64px;
    padding: 0;
  }
  .range {
    font-size: 12px;
    color: var(--muted-foreground);
  }
  .right {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .pgs {
    display: flex;
    gap: 4px;
    align-items: center;
  }
  .pg {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border-radius: var(--radius);
    border: 1px solid var(--border);
    background: var(--background);
    font-size: 12px;
    font-weight: 560;
    font-variant-numeric: tabular-nums;
  }
  .pg:hover {
    background: var(--accent);
  }
  .pg-active {
    background: var(--primary);
    border-color: var(--primary);
    color: var(--primary-foreground);
  }
  :global([data-theme="TauCeti"]) .pg-active {
    background: var(--fob-selected);
    color: #101217;
    border-color: var(--fob-selected);
  }
</style>
