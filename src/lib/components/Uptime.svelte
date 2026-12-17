<script lang="ts">
  /** Aurora system detail: uptime on one line, digits and units typeset
   * separately (integration/Uptime.svelte from the handoff package). */
  let {
    seconds,
    units,
    compact = false,
  }: {
    seconds: number;
    units: [string, string, string];
    compact?: boolean;
  } = $props();
  const parts = $derived([
    Math.floor(seconds / 86400),
    Math.floor(seconds / 3600) % 24,
    Math.floor(seconds / 60) % 60,
  ]);
</script>

<div class="uptime" class:compact>
  {#each parts as value, i}
    <span>{value}<small>{units[i]}</small></span>
  {/each}
</div>

<style>
  .uptime {
    display: flex;
    gap: 16px;
    align-items: baseline;
    white-space: nowrap;
    font-size: 43px;
    font-weight: 500;
    line-height: 1.15;
    letter-spacing: -0.045em;
    font-variant-numeric: tabular-nums;
  }
  small {
    font-size: 20px;
    letter-spacing: 0;
    margin-inline-start: 4px;
    color: var(--muted-foreground);
  }
  .compact {
    font-size: clamp(21px, 8.6vw, 31px);
    gap: 10px;
  }
  .compact small {
    font-size: 14px;
    margin-inline-start: 3px;
  }
</style>
