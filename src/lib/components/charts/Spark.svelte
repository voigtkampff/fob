<script lang="ts">
  import { sparklinePath, SPARK_WINDOW_MS } from "$lib/utils/dashboard.js";
  import {
    SERIES_COLOR,
    DASHED,
    STROKE_WIDTH,
    FILL_TOP,
    FILL_BOTTOM,
    sparkAreaPath,
  } from "$lib/utils/chart-style.js";
  import type { ResourceSample } from "$lib/types";

  type Key = keyof typeof SERIES_COLOR;
  let {
    history,
    lines,
    max,
    width,
    height,
    windowMs = SPARK_WINDOW_MS,
    class: klass = "",
    /** Right-end dot size: `main` charts get r=4 with a background ring,
     * mini trends r=2.5; `none` opts out. */
    dot = "mini" as "mini" | "main" | "none",
  }: {
    history: ResourceSample[];
    lines: {
      key: Key;
      pick: (s: ResourceSample) => number | null | undefined;
      /** Force a solid stroke even for keys the style sheet dashes. */
      solid?: boolean;
      /** Explicit stroke/fill color, overriding the key's series color. */
      color?: string;
    }[];
    max: number;
    width: number;
    height: number;
    windowMs?: number;
    class?: string;
    dot?: "mini" | "main" | "none";
  } = $props();
  const uid = Math.random().toString(36).slice(2, 8);
  /** Last in-window point of a series, for the right-end dot. */
  function endPoint(pick: (s: ResourceSample) => number | null | undefined) {
    const list = history ?? [];
    if (!list.length) return null;
    const right = list[list.length - 1].timestamp;
    const left = right - windowMs;
    let last: { x: number; y: number } | null = null;
    for (const s of list) {
      const v = pick(s);
      if (
        typeof v !== "number" ||
        !Number.isFinite(v) ||
        s.timestamp < left ||
        s.timestamp > right
      ) {
        last = null;
        continue;
      }
      last = {
        x: ((s.timestamp - left) / windowMs) * width,
        y: height - (Math.min(Math.max(v, 0), max) / max) * height,
      };
    }
    return last;
  }
  const paths = $derived(
    lines.map((l) => {
      const d = sparklinePath(history, l.pick, {
        width,
        height,
        max,
        windowMs,
      });
      return {
        key: l.key,
        d,
        area: d ? sparkAreaPath(d, height) : "",
        solid: l.solid,
        color: l.color,
        end: endPoint(l.pick),
      };
    }),
  );
</script>

<svg
  viewBox={`0 0 ${width} ${height}`}
  preserveAspectRatio="none"
  class={klass}
>
  <defs>
    {#each paths as p}<linearGradient
        id={`spark-${uid}-${p.key}`}
        x1="0"
        y1="0"
        x2="0"
        y2="1"
        ><stop
          offset="0%"
          stop-color={p.color ?? SERIES_COLOR[p.key]}
          stop-opacity={FILL_TOP}
        /><stop
          offset="100%"
          stop-color={p.color ?? SERIES_COLOR[p.key]}
          stop-opacity={FILL_BOTTOM}
        /></linearGradient
      >{/each}
  </defs>
  {#each paths as p}<path
      d={p.area}
      fill={`url(#spark-${uid}-${p.key})`}
      stroke="none"
    />{/each}
  {#each paths as p}<path
      d={p.d}
      fill="none"
      stroke={p.color ?? SERIES_COLOR[p.key]}
      stroke-width={STROKE_WIDTH}
      stroke-dasharray={p.solid || !DASHED.has(p.key) ? undefined : "3 2"}
      stroke-linecap="round"
      stroke-linejoin="round"
      vector-effect="non-scaling-stroke"
    />{/each}
  {#if dot !== "none"}{#each paths as p}{#if p.end}<circle
          cx={p.end.x}
          cy={p.end.y}
          r={dot === "main" ? 4 : 2.5}
          fill={p.color ?? SERIES_COLOR[p.key]}
          stroke={dot === "main" ? "var(--background)" : "none"}
          stroke-width={dot === "main" ? 1.5 : 0}
          vector-effect="non-scaling-stroke"
        />{/if}{/each}{/if}
</svg>
