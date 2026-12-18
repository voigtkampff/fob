<script lang="ts">
  import { settingsStore } from "$lib/stores/settings";
  import {
    miniOpacity,
    OPACITY_MIN,
    OPACITY_MAX,
    OPACITY_STEP,
  } from "$lib/utils/mini-opacity.js";
  import { t } from "$lib/i18n";

  export let id = "mini-opacity";
  export let describedby: string | undefined = undefined;
  /** Which setting it writes (all are whole percents, 0–100). */
  export let key: "mainBlur" | "miniBlur" | "miniOpacity" | "overlayOpacity" =
    "miniOpacity";
  export let fallback = 100;
  /** When set, the slider reports values here instead of writing the store
   * (the status-bar preset auto-save needs the patch, not a bare write). */
  export let onchange: ((value: number) => void) | undefined = undefined;
  /** Lowest value it offers (the status bar stops at 10 %). */
  export let min = OPACITY_MIN;
  export let disabled = false;
  export let fullWidth = false;
  $: saved = $settingsStore.behavior[key];
  $: value = saved == null ? fallback : Math.max(min, miniOpacity(saved));
  function set(next: number) {
    const v = Math.max(min, miniOpacity(next));
    if (v === value) return;
    if (onchange) {
      onchange(v);
      return;
    }
    settingsStore.updateConfig({
      behavior: { ...$settingsStore.behavior, [key]: v },
    });
  }
</script>

<div class="fob-slider" class:full={fullWidth} class:is-disabled={disabled}>
  <input
    {id}
    type="range"
    class="fob-range cursor-pointer"
    style:--fill="{((value - min) / (OPACITY_MAX - min)) * 100}%"
    {min}
    max={OPACITY_MAX}
    step={OPACITY_STEP}
    {value}
    {disabled}
    aria-describedby={describedby}
    aria-valuetext={$t("opacity.value", { v: value })}
    oninput={(e) => set(Number(e.currentTarget.value))}
  />
  <span class="fob-slider-val">{value}%</span>
</div>

<style>
  .fob-slider {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .fob-slider.full {
    width: 100%;
  }
  .fob-slider.is-disabled {
    opacity: 0.42;
  }
  .fob-range {
    appearance: none;
    width: 156px;
    height: 14px;
    background: transparent;
  }
  .fob-slider.full .fob-range {
    flex: 1;
    min-width: 0;
    width: auto;
  }
  .fob-range:disabled {
    cursor: not-allowed;
  }
  .fob-range::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 999px;
    background: linear-gradient(
      to right,
      color-mix(in srgb, var(--fob-selected, var(--primary)) 78%, transparent)
        0%,
      var(--fob-selected, var(--primary)) var(--fill),
      color-mix(in srgb, var(--foreground) 13%, transparent) var(--fill)
    );
    box-shadow: inset 0 0 0 1px
      color-mix(in srgb, var(--foreground) 6%, transparent);
  }
  :global(html.light) .fob-range::-webkit-slider-runnable-track {
    background: linear-gradient(
      to right,
      color-mix(in srgb, var(--fob-selected, var(--primary)) 78%, transparent)
        0%,
      var(--fob-selected, var(--primary)) var(--fill),
      color-mix(in srgb, var(--foreground) 17%, transparent) var(--fill)
    );
  }
  :global([data-theme="TauCeti"]) .fob-range::-webkit-slider-runnable-track {
    border-radius: 2px;
  }
  .fob-range::-webkit-slider-thumb {
    appearance: none;
    width: 14px;
    height: 14px;
    margin-top: -5px;
    border-radius: 50%;
    background: color-mix(
      in srgb,
      #ffffff 94%,
      var(--fob-selected, var(--primary))
    );
    border: 2px solid var(--fob-selected, var(--primary));
    box-shadow:
      0 1px 4px rgb(0 0 0 / 0.35),
      0 0 0 1px
        color-mix(in srgb, var(--fob-selected, var(--primary)) 22%, transparent);
    transition:
      transform 140ms var(--ease-aurora, ease),
      box-shadow 140ms var(--ease-aurora, ease);
  }
  .fob-range:not(:disabled):hover::-webkit-slider-thumb {
    transform: scale(1.12);
    box-shadow:
      0 0 0 4px
        color-mix(in srgb, var(--fob-selected, var(--primary)) 22%, transparent),
      0 2px 6px rgb(0 0 0 / 0.38);
  }
  .fob-range:not(:disabled):active::-webkit-slider-thumb {
    transform: scale(1.04);
    box-shadow:
      0 0 0 5px
        color-mix(in srgb, var(--fob-selected, var(--primary)) 32%, transparent),
      0 1px 4px rgb(0 0 0 / 0.35);
  }
  .fob-range:focus-visible {
    outline: none;
  }
  .fob-range:focus-visible::-webkit-slider-thumb {
    box-shadow:
      0 0 0 4px
        color-mix(in srgb, var(--fob-selected, var(--primary)) 36%, transparent),
      0 1px 4px rgb(0 0 0 / 0.35);
  }
  :global([data-theme="TauCeti"]) .fob-range::-webkit-slider-thumb {
    width: 12px;
    height: 12px;
    margin-top: -4px;
    border-radius: 3px;
    background: var(--fob-selected, #c9e018);
    border: 1px solid #101217;
  }
  .fob-range::-moz-range-track {
    height: 4px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--foreground) 13%, transparent);
    box-shadow: inset 0 0 0 1px
      color-mix(in srgb, var(--foreground) 6%, transparent);
  }
  :global(html.light) .fob-range::-moz-range-track {
    background: color-mix(in srgb, var(--foreground) 17%, transparent);
  }
  :global([data-theme="TauCeti"]) .fob-range::-moz-range-track {
    border-radius: 2px;
  }
  .fob-range::-moz-range-progress {
    height: 4px;
    border-radius: 999px;
    background: var(--fob-selected, var(--primary));
  }
  .fob-range::-moz-range-thumb {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: color-mix(
      in srgb,
      #ffffff 94%,
      var(--fob-selected, var(--primary))
    );
    border: 2px solid var(--fob-selected, var(--primary));
    box-shadow: 0 1px 4px rgb(0 0 0 / 0.35);
  }
  :global([data-theme="TauCeti"]) .fob-range::-moz-range-thumb {
    width: 10px;
    height: 10px;
    border-radius: 3px;
    background: var(--fob-selected, #c9e018);
    border: 1px solid #101217;
  }
  .fob-slider-val {
    /* 50px like the status-bar height capsule so both sliders' right
       edges line up inside the settings panel. */
    width: 50px;
    padding: 2px 7px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--foreground) 6%, transparent);
    border: 1px solid var(--row-line, var(--border));
    font-size: 11.5px;
    font-weight: 550;
    font-variant-numeric: tabular-nums;
    text-align: center;
    color: var(--foreground);
    flex: none;
  }
  :global([data-theme="TauCeti"]) .fob-slider-val {
    border-radius: 3px;
    font-family: "JetBrains Mono", Consolas, monospace;
    font-size: 11px;
  }
</style>
