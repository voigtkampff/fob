<script lang="ts">
  /** 显存行：仅专用显存且分母有效时画比例，否则保留行高显示 —。
   * 移植自交付包 integration/VramRow.svelte + vram.mjs。 */
  import { Gpu } from "@lucide/svelte";
  import { formatGB } from "$lib/utils/dashboard.js";
  import { vram } from "./vram.mjs";
  import type { GpuDevice } from "$lib/types";
  import { t } from "$lib/i18n";

  let { device, onOpen }: { device?: GpuDevice | null; onOpen: () => void } =
    $props();
  const reading = $derived(vram(device));
</script>

<button type="button" onclick={onOpen}>
  <span class="label">
    <Gpu size={15} aria-hidden="true" />
    {$t("overlay.short.vram")}
    {#if reading}
      <span class="numbers"
        >{formatGB(reading.used, 1)} / {formatGB(reading.total, 1)}</span
      >
      <strong>{Math.round(reading.percent)}%</strong>
    {:else}
      <span class="numbers">—</span>
    {/if}
  </span>
  <span class="track" aria-hidden="true">
    {#if reading}<span style:width={reading.percent + "%"}></span>{/if}
  </span>
</button>

<style>
  button {
    display: grid;
    width: 100%;
    gap: 7px;
    padding: 0;
    color: var(--foreground);
    text-align: start;
    background: none;
    border: 0;
    cursor: pointer;
  }
  .label {
    display: flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
    font-size: 12px;
    font-weight: 520;
    line-height: 16px;
    font-variant-numeric: tabular-nums;
  }
  .label :global(svg) {
    width: 15px;
    height: 15px;
  }
  .numbers {
    margin-inline-start: auto;
    color: var(--muted-foreground);
    font-size: 11.5px;
    font-weight: 400;
  }
  strong {
    font-size: 12px;
    font-weight: 600;
  }
  .track {
    height: 5px;
    display: block;
    background: var(--secondary);
    border-radius: 5px;
    overflow: hidden;
  }
  .track span {
    display: block;
    height: 100%;
    background: var(--fob-gpu, var(--chart-2));
  }
  :global([data-theme="TauCeti"]) .track {
    border-radius: 1px;
  }
  :global([data-theme="TauCeti"]) .track span {
    background-image: repeating-linear-gradient(
      90deg,
      transparent 0 11px,
      var(--background) 11px 13px
    );
  }
  button:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: 3px;
  }
</style>
