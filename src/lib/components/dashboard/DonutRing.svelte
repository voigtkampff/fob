<script lang="ts">
  // winperf: shared 128px ring progress (memory + disk health). Track is the
  // veil colour, arc the caller's role colour, centred bold percentage. The
  // mini window passes a smaller size so the ring tightens proportionally.
  export let percent: number;
  export let color = "var(--fob-selected)";
  export let size = 128;
  export let stroke = 12;
  export let compact = false;
  $: p = Number.isFinite(percent) ? Math.max(0, Math.min(100, percent)) : 0;
  $: r = (size - stroke) / 2;
  $: c = 2 * Math.PI * r;
  $: off = c * (1 - p / 100);
</script>

<span class="donut" class:compact style={`--ds:${size}px`}>
  <svg
    width={size}
    height={size}
    viewBox={`0 0 ${size} ${size}`}
    aria-hidden="true"
  >
    <circle
      cx={size / 2}
      cy={size / 2}
      {r}
      fill="none"
      stroke="var(--veil, color-mix(in oklab, var(--foreground) 8%, transparent))"
      stroke-width={stroke}
    />
    <circle
      cx={size / 2}
      cy={size / 2}
      {r}
      fill="none"
      stroke={color}
      stroke-width={stroke}
      stroke-linecap="round"
      stroke-dasharray={c}
      stroke-dashoffset={off}
      transform={`rotate(-90 ${size / 2} ${size / 2})`}
    />
  </svg>
  <strong>{p.toFixed(0)}%</strong>
</span>

<style>
  .donut {
    position: relative;
    display: grid;
    place-items: center;
    width: var(--ds);
    height: var(--ds);
    flex: none;
  }
  .donut svg {
    position: absolute;
    inset: 0;
  }
  .donut strong {
    font-size: calc(var(--ds) * 0.21);
    font-weight: 510;
    letter-spacing: -0.055em;
    font-variant-numeric: tabular-nums;
  }
</style>
