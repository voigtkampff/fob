<script lang="ts">
  // winperf: the shared "process ranking" block used by the CPU / GPU /
  // memory drawers (main window and mini window). Real rows only: icon,
  // name, horizontal meter, right-aligned value; a row click jumps to the
  // process detail, the head link to the processes page.
  import ProcessIcon from "$lib/components/process/ProcessIcon.svelte";
  import { ArrowUpRight } from "@lucide/svelte";
  import { formatGB } from "$lib/utils/dashboard.js";
  import { t } from "$lib/i18n";

  export let title: string;
  export let right = "";
  export let rows: {
    pid: number;
    name: string;
    usage: number | null | undefined;
    /** Process start time, so the real exe icon can be resolved. */
    start_time?: number;
  }[] = [];
  /** "%" for CPU/GPU drawers, "GB" for the memory drawer. */
  export let unit: "%" | "GB" = "%";
  export let color = "var(--fob-cpu)";
  export let onOpen: (pid: number) => void = () => {};
  export let onShowAll: () => void = () => {};
  export let compact = false;

  $: max = Math.max(1, ...rows.map((r) => r.usage ?? 0));
  const width = (v: number | null | undefined) =>
    v == null
      ? 0
      : unit === "%"
        ? Math.min(100, Math.max(0, v))
        : (Math.max(0, v) / max) * 100;
  const text = (v: number | null | undefined) =>
    v == null ? "—" : unit === "%" ? `${v.toFixed(1)}%` : formatGB(v, 2);
</script>

<div class="block" class:compact>
  <div class="blockname">
    <span>{$t(title)}</span>
    {#if right}<span class="muted">{right}</span>{/if}
    <button type="button" class="dlink" onclick={onShowAll}>
      {$t("dash.viewAll")}<ArrowUpRight size={14} aria-hidden="true" />
    </button>
  </div>
  {#each rows as r (r.pid)}
    <button
      type="button"
      class="prow"
      title={r.name}
      onclick={() => onOpen(r.pid)}
    >
      <ProcessIcon
        pid={r.pid}
        startTime={r.start_time}
        size={compact ? 16 : 18}
      />
      <span class="pname">{r.name}</span>
      <span class="meter" class:compact>
        <i style={`width:${width(r.usage)}%;background:${color}`}></i>
      </span>
      <span class="pval">{text(r.usage)}</span>
    </button>
  {:else}
    <p class="note">{$t("detail.noProcs")}</p>
  {/each}
</div>

<style>
  .block {
    border-top: 1px solid var(--border);
    margin-top: 20px;
    padding-top: 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .blockname {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 15px;
    font-weight: 555;
    letter-spacing: -0.025em;
    margin-bottom: 8px;
  }
  .blockname .muted {
    font-size: 12px;
    color: var(--muted-foreground);
    font-weight: 425;
  }
  .dlink {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 13px;
    font-weight: 470;
    color: var(--detail-accent, var(--fob-cpu));
  }
  .prow {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 5px 0;
    border-radius: 8px;
    text-align: left;
    min-width: 0;
  }
  .prow:hover {
    background: color-mix(in oklab, var(--foreground) 4%, transparent);
  }
  .pname {
    flex: none;
    max-width: 40%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13.5px;
    font-weight: 480;
  }
  .meter {
    margin-left: auto;
    height: 5px;
    border-radius: 7px;
    background: var(
      --veil,
      color-mix(in oklab, var(--foreground) 8%, transparent)
    );
    overflow: hidden;
    width: 145px;
    flex: none;
  }
  .meter.compact {
    width: 52px;
  }
  /* 360px mini window: tighter rows, narrower meters, smaller values. */
  /* The compact drawer owns the 14/14 hairline rhythm; ProcRank carries
     its own .block scope so it needs the override here. */
  .block.compact {
    margin-top: 14px;
    padding-top: 14px;
  }
  .block.compact .blockname {
    font-size: 13px;
  }
  .block.compact .prow {
    padding: 3px 0;
    font-size: 12px;
  }
  .block.compact .pname {
    font-size: 12px;
  }
  .block.compact .pval {
    width: 3.6rem;
    font-size: 11.5px;
  }
  .meter i {
    display: block;
    height: 100%;
    border-radius: 6px;
  }
  .pval {
    flex: none;
    width: 4.5rem;
    text-align: right;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }
  .note {
    font-size: 11.5px;
    color: var(--muted-foreground);
    margin: 0;
  }
</style>
