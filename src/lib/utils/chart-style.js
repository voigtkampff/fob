/** Series colours read the active Aurora theme's semantic role variables
 * (lib/styles/aurora-themes.css) and fall back to the shadcn chart roles. */
/** @type {Record<string, string>} */
export const SERIES_COLOR = {
  cpu: "var(--fob-cpu, var(--chart-1))",
  gpu: "var(--fob-gpu, var(--chart-2))",
  memory: "var(--fob-memory, var(--chart-3))",
  cpu_temp: "var(--fob-temperature, var(--chart-1))",
  gpu_temp: "var(--fob-io, var(--chart-2))",
  received: "var(--fob-cpu, var(--chart-1))",
  sent: "var(--fob-memory, var(--chart-4))",
  disk_read: "var(--fob-io, var(--chart-4))",
  disk_write: "var(--fob-temperature, var(--chart-2))",
};
export const DASHED = new Set(["sent", "disk_write"]);
export const STROKE_WIDTH = 1.5;
export const FILL_TOP = 0.32;
export const FILL_BOTTOM = 0.01;

/**
 * @param {string} line
 * @param {number} height
 */
export function sparkAreaPath(line, height) {
  return line
    .split("M")
    .filter(Boolean)
    .map((/** @type {string} */ run) => {
      // Runs are `x,y [C...]…`; the first and last comma pairs are the run's
      // endpoints, whichever command produced them.
      // Every `x,y` pair in the run; first and last are the endpoints
      // whatever the commands in between look like.
      const pairs = run.match(/-?[\d.]+,-?[\d.]+/g) ?? [];
      const firstX = pairs[0]?.split(",")[0] ?? "0";
      const lastX = pairs[pairs.length - 1]?.split(",")[0] ?? firstX;
      return `M${run}L${lastX},${height}L${firstX},${height}Z`;
    })
    .join("");
}
