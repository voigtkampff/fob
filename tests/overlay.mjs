import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  METRICS,
  DEFAULT_METRICS,
  BLOCK_IDS,
  DEFAULT_BLOCKS,
  DEFAULT_FIELD_ORDER,
  FIELD_TIPS,
  overlayVisibleBlocks,
  overlayBlockOrder,
  overlayFieldOrder,
  overlaySettings,
  settingsBlocks,
  toggleBlockVisibility,
  toggleMetric,
  shortRate,
  cells,
  reorderMetric,
  dropSlot,
  inkShift,
  overlayOpacity,
  chartFor,
  OPACITY_FLOOR,
  CHART_METRICS,
  chartMetrics,
  chartsPatch,
  toggleChart,
  overlayTheme,
  overlayThemeOptions,
  overlayColors,
  overlayPresetProfile,
  overlayPresetPatch,
  saveOverlayPreset,
  applyOverlayPreset,
  SLOT_TEMPLATES,
  PART_PREFIX_LEN,
  CPU_VOLTAGE_LABEL_TEMPLATE,
  partTemplate,
} from "../src/lib/utils/overlay.js";

const defaults = JSON.parse(
  readFileSync(
    new URL("../src/lib/definitions/default-config.json", import.meta.url),
  ),
).behavior;
assert.deepEqual(
  overlaySettings(defaults),
  {
    enabled: false,
    metrics: DEFAULT_METRICS,
    order: BLOCK_IDS,
    blocks: DEFAULT_BLOCKS,
    fieldOrder: {
      cpu: ["cpu", "cpuPower", "cpuTemp", "cpuVoltage", "cpuClock"],
      gpu: ["gpu", "power", "gpuTemp"],
      game: ["gameFps", "gameLow1", "gameFrameTime", "gameInputLatency"],
    },
    dock: "top",
    opacity: 60,
    locked: false,
    charts: [],
    theme: "",
    density: "normal",
    height: 44,
    preset: "daily",
  },
  "off by default; the saved defaults match the code's",
);
const rust = readFileSync(
  new URL("../src-tauri/src/preferences.rs", import.meta.url),
  "utf8",
);
for (const id of METRICS)
  assert.ok(rust.includes(`"${id}"`), `preferences.rs accepts ${id}`);
// FPS is not a bare metric: it arrives through the game block's own fields,
// read from Windows tracing rather than from inside a game.
assert.ok(
  !METRICS.includes("fps"),
  "no bare fps metric; the game block has gameFps",
);
assert.ok(
  METRICS.includes("gameFps") && METRICS.includes("gameInputLatency"),
  "the game block's fields are ordinary metrics",
);

const bad = overlaySettings({
  overlayEnabled: "yes",
  overlayMetrics: ["net", "bogus", "net", "cpu"],
  overlayDock: "left",
  overlayOpacity: 250,
});
assert.deepEqual(
  bad.metrics,
  ["cpu", "net"],
  "unknown and repeated ids dropped, fields in their canonical order",
);
assert.deepEqual(
  bad.order,
  ["net", "cpu", "gpu", "ram", "vram", "disk", "game"],
  "no saved block order: the old field order decides, missing blocks follow",
);
assert.equal(bad.enabled, false);
assert.equal(bad.dock, "top");
assert.equal(bad.opacity, 100);
assert.equal(overlaySettings({ overlayOpacity: -3 }).opacity, OPACITY_FLOOR);
// 0.7.1: whole-bar opacity, 10–100; 0.7.0 values under 10 move up to 10.
assert.equal(overlayOpacity(0), 10);
assert.equal(overlayOpacity(9.4), 10);
assert.equal(overlayOpacity(10), 10);
assert.equal(overlayOpacity(55.6), 56);
assert.equal(overlayOpacity(250), 100);
assert.equal(overlayOpacity(undefined), 60);
assert.equal(overlayOpacity("x"), 60);
// 0.7.3 per-metric charts; the 0.7.1 flag migrates to all or none.
assert.deepEqual(CHART_METRICS, ["cpu", "gpu", "ram", "disk", "net"]);
assert.deepEqual(
  overlaySettings({ overlayCharts: true }).charts,
  CHART_METRICS,
);
assert.deepEqual(overlaySettings({ overlayCharts: false }).charts, []);
assert.deepEqual(overlaySettings({ overlayCharts: "yes" }).charts, []);
assert.deepEqual(overlaySettings({}).charts, []);
assert.deepEqual(
  chartMetrics({
    overlayCharts: true,
    overlayChartMetrics: ["net", "vram", "cpu"],
  }),
  ["cpu", "net"],
  "the list wins over the old flag; no chart for video memory; fixed order",
);
assert.deepEqual(
  chartMetrics({ overlayCharts: true, overlayChartMetrics: [] }),
  [],
);
assert.deepEqual(toggleChart(["net"], "cpu", true), ["cpu", "net"]);
assert.deepEqual(toggleChart(["cpu", "net"], "cpu", false), ["net"]);
assert.deepEqual(
  toggleChart(["cpu"], "vram", true),
  ["cpu"],
  "no history: ignored",
);
assert.deepEqual(chartsPatch(["net", "cpu"]), {
  overlayChartMetrics: ["cpu", "net"],
});
assert.deepEqual(chartsPatch([]), { overlayChartMetrics: [] });
assert.deepEqual(
  overlaySettings({ overlayMetrics: [] }).metrics,
  [],
  "all off stays all off",
);

let shown = ["cpu", "gpu", "ram"];
shown = toggleMetric(shown, "net", true);
assert.deepEqual(shown, ["cpu", "gpu", "ram", "net"]);
shown = toggleMetric(shown, "gpu", false);
assert.deepEqual(shown, ["cpu", "ram", "net"]);
// 0.8.13: a block order carries whole families; fields never have a slot.
assert.deepEqual(
  overlayBlockOrder(undefined, ["net", "gpuTemp", "cpu"]),
  ["net", "gpu", "cpu", "ram", "vram", "disk", "game"],
  "old flat order gives the first blocks their old place, then the rest",
);
assert.deepEqual(
  overlayBlockOrder(["net", "bogus", "gpu", "net"], ["cpu"]),
  ["cpu", "net", "game", "gpu", "ram", "vram", "disk"],
  "saved order: unknown/repeated dropped, missing back in default place",
);
// Parent visibility is separate from the child switches.
const childFields = ["cpu", "cpuTemp", "cpuVoltage"];
const onBlocks = ["cpu"];
const shownBlock = settingsBlocks(
  childFields,
  BLOCK_IDS,
  [],
  DEFAULT_FIELD_ORDER,
  {},
  onBlocks,
)[0];
const hiddenBlock = settingsBlocks(
  childFields,
  BLOCK_IDS,
  [],
  DEFAULT_FIELD_ORDER,
  {},
  toggleBlockVisibility(onBlocks, "cpu", false),
)[0];
assert.equal(hiddenBlock.on, false);
assert.deepEqual(
  hiddenBlock.rows.map((r) => [r.id, r.on]),
  shownBlock.rows.map((r) => [r.id, r.on]),
  "parent off keeps every child switch",
);
assert.deepEqual(
  settingsBlocks(
    childFields,
    BLOCK_IDS,
    [],
    DEFAULT_FIELD_ORDER,
    {},
    toggleBlockVisibility([], "cpu", true),
  )[0].rows.map((r) => [r.id, r.on]),
  shownBlock.rows.map((r) => [r.id, r.on]),
  "parent on restores the same child switches",
);
assert.deepEqual(
  toggleBlockVisibility(["gpu"], "cpu", true),
  ["cpu", "gpu"],
  "parent visibility is a set, not a field list",
);
// A field off/on keeps its slot; dragging reorders without touching switches.
const fieldOrder = {
  ...DEFAULT_FIELD_ORDER,
  cpu: ["cpuPower", "cpu", "cpuTemp", "cpuVoltage", "cpuClock"],
};
const beforeField = settingsBlocks(
  childFields,
  BLOCK_IDS,
  ["cpu"],
  fieldOrder,
  {},
  onBlocks,
)[0];
const withoutTemp = settingsBlocks(
  childFields.filter((id) => id !== "cpuTemp"),
  BLOCK_IDS,
  ["cpu"],
  fieldOrder,
  {},
  onBlocks,
)[0];
assert.deepEqual(
  withoutTemp.rows.map((r) => r.id),
  beforeField.rows.map((r) => r.id),
  "a disabled field keeps its position",
);
const dragged = settingsBlocks(
  childFields,
  BLOCK_IDS,
  ["cpu"],
  fieldOrder,
  { cpu: { id: "cpuPower", target: "cpu", after: true } },
  onBlocks,
)[0];
assert.deepEqual(
  dragged.rows.map((r) => [r.id, r.on]).sort(),
  beforeField.rows.map((r) => [r.id, r.on]).sort(),
  "dragging only changes order, never a switch",
);
assert.deepEqual(
  overlayVisibleBlocks(undefined, ["cpu", "cpuTemp", "gpu"]),
  ["cpu", "gpu"],
  "old configs make a block visible when any field was on",
);
const blockDragged = settingsBlocks(
  childFields,
  ["gpu", ...BLOCK_IDS.filter((id) => id !== "gpu")],
  [],
  DEFAULT_FIELD_ORDER,
  {},
  onBlocks,
);
assert.deepEqual(
  blockDragged.flatMap((b) => b.rows.map((r) => [b.id, r.id, r.on])).sort(),
  settingsBlocks(childFields, BLOCK_IDS, [], DEFAULT_FIELD_ORDER, {}, onBlocks)
    .flatMap((b) => b.rows.map((r) => [b.id, r.id, r.on]))
    .sort(),
  "dragging a block changes no switch",
);
// Order and enabled state are independent: unchecking a block leaves it in
// place (and greyed), and checking it again returns to the same slot.
const fullOrder = ["net", "gpu", "cpu", "ram", "vram", "disk", "game"];
let orderFields = ["net", "gpu", "cpu"];
const off = toggleMetric(orderFields, "gpu", false);
const offBlocks = settingsBlocks(
  off,
  fullOrder,
  [],
  DEFAULT_FIELD_ORDER,
  {},
  DEFAULT_BLOCKS,
);
assert.equal(
  offBlocks.findIndex((b) => b.id === "gpu"),
  1,
  "an unchecked block keeps its position",
);
assert.equal(
  offBlocks.find((b) => b.id === "gpu").on,
  true,
  "a field off does not hide its parent block",
);
assert.equal(
  offBlocks.find((b) => b.id === "gpu").rows.find((r) => r.id === "gpu").on,
  false,
  "the field switch itself is off",
);
const back = toggleMetric(off, "gpu", true);
assert.deepEqual(overlayBlockOrder(fullOrder, back), fullOrder);
assert.equal(
  settingsBlocks(
    back,
    fullOrder,
    [],
    DEFAULT_FIELD_ORDER,
    {},
    DEFAULT_BLOCKS,
  ).findIndex((b) => b.id === "gpu"),
  1,
  "checking it again uses the same position",
);
const sections = settingsBlocks(
  ["cpu", "cpuPower", "cpuTemp"],
  ["cpu", "gpu", "ram", "vram", "disk", "net"],
  ["cpu"],
  DEFAULT_FIELD_ORDER,
  {},
  DEFAULT_BLOCKS,
);
assert.deepEqual(
  sections.map((b) => [b.id, b.single, b.on, b.chartable]),
  [
    ["cpu", false, true, true],
    ["gpu", false, true, true],
    ["ram", true, true, true],
    ["vram", true, false, false],
    ["disk", true, false, true],
    ["net", true, true, true],
  ],
);
assert.deepEqual(
  sections[0].rows.map((r) => [r.id, r.on]),
  [
    ["cpu", true],
    ["cpuPower", true],
    ["cpuTemp", true],
    ["cpuVoltage", false],
    ["cpuClock", false],
  ],
  "CPU slots: usage, power, temperature, voltage, frequency",
);
assert.deepEqual(
  sections[1].rows.map((r) => [r.id, r.on]),
  [
    ["gpu", false],
    ["power", false],
    ["gpuTemp", false],
  ],
  "GPU slots: usage, power, temperature",
);
assert.deepEqual(sections[2].rows, [], "single blocks have no children");
assert.equal(sections[2].field, "ram");

assert.deepEqual(overlayFieldOrder(undefined), DEFAULT_FIELD_ORDER);
assert.deepEqual(
  overlayFieldOrder({
    cpu: ["cpuPower", "cpu", "cpuTemp"],
    gpu: ["power", "gpu"],
  }),
  {
    cpu: ["cpuPower", "cpu", "cpuTemp", "cpuVoltage", "cpuClock"],
    gpu: ["power", "gpu", "gpuTemp"],
    game: ["gameFps", "gameLow1", "gameFrameTime", "gameInputLatency"],
  },
  "a saved order is kept; missing slots follow in default order",
);
assert.deepEqual(
  overlayFieldOrder({ cpu: ["cpu", "cpu", "bogus"], gpu: [] }),
  DEFAULT_FIELD_ORDER,
  "repeated/unknown slots fall back to the default order",
);

// Every settings icon must carry a native title, including blocked rows;
// aria-disabled keeps Chromium's title working where disabled would not.
const settingsSource = readFileSync(
  new URL("../src/lib/components/SettingsWindow.svelte", import.meta.url),
  "utf8",
);
const delay = Number(settingsSource.match(/delayDuration=\{(\d+)\}/)?.[1]);
const skipDelay = Number(
  settingsSource.match(/skipDelayDuration=\{(\d+)\}/)?.[1],
);
assert.ok(delay >= 120 && delay <= 150, "tooltip opens after 120–150 ms");
assert.ok(
  skipDelay >= 400 && skipDelay <= 600,
  "adjacent icons skip the delay for 400–600 ms",
);
assert.ok(settingsSource.includes('side="top"'), "tooltip sits above the icon");
assert.ok(
  !settingsSource.includes("overlayFieldOn"),
  "tooltip copy is only the field name, not its state",
);
for (const id of METRICS) {
  assert.match(
    FIELD_TIPS[id],
    /^overlay\.(child|metric)\./,
    `${id} has a short tooltip key`,
  );
}
assert.equal(FIELD_TIPS.cpuPower, "overlay.child.power");
assert.equal(FIELD_TIPS.power, "overlay.child.power");
assert.equal(FIELD_TIPS.cpuClock, "overlay.child.clock");
assert.ok(!settingsSource.includes("native-tip"), "no custom tooltip CSS");
assert.ok(!settingsSource.includes("showTitle"), "no custom tooltip timer");
assert.ok(!settingsSource.includes("clearTitle"), "no custom tooltip timer");
const settingsLines = settingsSource.split("\n");
const iconLines = settingsLines
  .map((line, i) => (line.includes('class="icon-toggle"') ? i : -1))
  .filter((i) => i >= 0);
assert.ok(iconLines.length >= 3, "settings has icon switches");
assert.ok(
  settingsLines.filter((line) => line.includes("<Tooltip.Root>")).length >=
    iconLines.length,
  "every icon is inside a Tooltip.Root",
);
for (const at of iconLines) {
  const around = settingsLines.slice(Math.max(0, at - 14), at + 40).join("\n");
  assert.match(around, /<Tooltip\.Trigger>/, "icon wrapped in Tooltip.Trigger");
  assert.match(around, /<Tooltip\.Content/, "icon has Tooltip.Content");
  assert.doesNotMatch(
    around,
    /\n\s*disabled=\{/,
    "tooltip triggers must not be disabled",
  );
}

const head = (id, label) => ({
  id,
  key: `${id}:block`,
  block: id,
  value: "",
  parts: [],
  label,
});

assert.equal(shortRate(0), "0B");
assert.equal(shortRate(35 * 1024), "35K");
assert.equal(shortRate(1.25 * 1024 * 1024), "1.3M");
assert.equal(shortRate(null), "—");
assert.deepEqual(
  cells(
    {
      cpu: 12.4,
      cpuTemp: 55.6,
      ramUsed: 13.4 * 1024 ** 3,
      netRx: 2048,
      netTx: 0,
    },
    ["cpu", "cpuTemp", "ram", "net", "gpu"],
    BLOCK_IDS,
  ),
  [
    head("cpu", "CPU"),
    { id: "cpu", value: "12%", parts: ["12%"], label: "" },
    { id: "cpuTemp", value: "56°C", parts: ["56°C"], label: "" },
    head("gpu", "GPU"),
    { id: "gpu", value: "—", parts: ["—"], label: "" },
    { id: "ram", value: "13.4G", parts: ["13.4G"], label: null },
    {
      id: "net",
      value: "↓2.0 KB/s ↑0 B/s",
      parts: ["↓2.0 KB/s", "↑0 B/s"],
      label: null,
    },
  ],
);
// The final bar layout: each slot is its own cell, in the family order.
assert.deepEqual(
  cells(
    {
      cpu: 15,
      cpuPower: 45,
      cpuTemp: 47,
      cpuVoltage: 1.28,
      cpuVoltageSource: "measured",
      cpuClock: 5320,
      gpu: 80,
      gpuPower: 180,
      gpuTemp: 62,
    },
    [
      "cpu",
      "cpuPower",
      "gpu",
      "power",
      "cpuVoltage",
      "cpuClock",
      "cpuTemp",
      "gpuTemp",
    ],
    ["cpu", "gpu"],
    DEFAULT_FIELD_ORDER,
  ),
  [
    head("cpu", "CPU"),
    { id: "cpu", value: "15%", parts: ["15%"], label: "" },
    { id: "cpuPower", value: "45W", parts: ["45W"], label: "" },
    { id: "cpuTemp", value: "47°C", parts: ["47°C"], label: "" },
    { id: "cpuVoltage", value: "1.28V", parts: ["1.28V"], label: "Vcore" },
    { id: "cpuClock", value: "5.32GHz", parts: ["5.32GHz"], label: "CLK" },
    head("gpu", "GPU"),
    { id: "gpu", value: "80%", parts: ["80%"], label: "" },
    { id: "power", value: "180W", parts: ["180W"], label: "" },
    { id: "gpuTemp", value: "62°C", parts: ["62°C"], label: "" },
  ],
  "CPU 15% 45W  47°C  Vcore 1.28V  CLK 5.32GHz | GPU 80% 180W  62°C",
);
// The block order moves whole families; the family field order moves slots.
assert.deepEqual(
  cells(
    { cpu: 15, cpuTemp: 47, gpu: 80 },
    ["cpu", "cpuTemp", "gpu"],
    ["gpu", "cpu"],
  )
    .filter((c) => !c.block)
    .map((c) => c.id),
  ["gpu", "cpu", "cpuTemp"],
);
assert.deepEqual(
  cells(
    { cpu: 15, cpuPower: 45, cpuTemp: 47, gpu: 80, gpuPower: 180 },
    ["cpu", "cpuPower", "cpuTemp", "gpu", "power"],
    ["cpu", "gpu"],
    {
      cpu: ["cpuPower", "cpu", "cpuTemp"],
      gpu: ["power", "gpu"],
    },
  )
    .filter((c) => !c.block)
    .map((c) => c.id),
  ["cpuPower", "cpu", "cpuTemp", "power", "gpu"],
);
// The block name is fixed first even when usage is moved to the end.
assert.deepEqual(
  cells(
    { cpu: 40, cpuPower: 63, cpuVoltage: 1.27 },
    ["cpu", "cpuPower", "cpuVoltage"],
    ["cpu"],
    {
      cpu: ["cpuVoltage", "cpuPower", "cpu"],
      gpu: DEFAULT_FIELD_ORDER.gpu,
    },
  )
    .filter((c) => !c.block)
    .map((c) => c.id),
  ["cpuVoltage", "cpuPower", "cpu"],
);
assert.equal(
  cells(
    { cpu: 40, cpuPower: 63, cpuVoltage: 1.27 },
    ["cpu", "cpuPower", "cpuVoltage"],
    ["cpu"],
    {
      cpu: ["cpuVoltage", "cpuPower", "cpu"],
      gpu: DEFAULT_FIELD_ORDER.gpu,
    },
  )[0].label,
  "CPU",
);
// THR follows CPU temperature, or the last CPU field when temp is off.
const badge = cells(
  { cpu: 100, cpuTemp: 98, cpuPower: 188 },
  ["cpu", "cpuTemp", "cpuPower"],
  ["cpu"],
  DEFAULT_FIELD_ORDER,
  ["cpu"],
  true,
);
assert.equal(
  badge.find((c) => c.id === "cpuTemp").throttleAfter,
  true,
  "THR follows the temperature cell",
);
const badgeNoTemp = cells(
  { cpu: 100, cpuPower: 188, cpuClock: 4610 },
  ["cpu", "cpuPower", "cpuClock"],
  ["cpu"],
  DEFAULT_FIELD_ORDER,
  ["cpu"],
  true,
);
assert.equal(
  badgeNoTemp.filter((c) => !c.block).at(-1).throttleAfter,
  true,
  "without temperature THR goes at the CPU block end",
);
// Power is an independent slot, with no name of its own.
assert.deepEqual(cells({ cpu: 15, cpuPower: 45 }, ["cpu", "cpuPower"]), [
  head("cpu", "CPU"),
  { id: "cpu", value: "15%", parts: ["15%"], label: "" },
  { id: "cpuPower", value: "45W", parts: ["45W"], label: "" },
]);
assert.deepEqual(cells({ cpuPower: 45 }, ["cpuPower"]), [
  head("cpu", "CPU"),
  { id: "cpuPower", value: "45W", parts: ["45W"], label: "" },
]);
assert.deepEqual(cells({ cpu: 15 }, ["cpu", "cpuPower"]), [
  head("cpu", "CPU"),
  { id: "cpu", value: "15%", parts: ["15%"], label: "" },
  { id: "cpuPower", value: "—", parts: ["—"], label: "" },
]);
assert.deepEqual(cells({}, ["cpu", "cpuPower"]), [
  head("cpu", "CPU"),
  { id: "cpu", value: "—", parts: ["—"], label: "" },
  { id: "cpuPower", value: "—", parts: ["—"], label: "" },
]);
// The game block reads the foreground game through Windows tracing; with no
// game (or no data) every field is a plain dash, like any missing reading.
assert.deepEqual(
  cells(
    {
      game: {
        active: true,
        status: "ok",
        pid: 4242,
        fps: 143.6,
        low1Fps: 91.2,
        frameTimeMs: 6.94,
        inputLatencyMs: 12.4,
      },
    },
    ["gameFps", "gameLow1", "gameFrameTime", "gameInputLatency"],
    ["game"],
  ),
  [
    { id: "gameFps", value: "144", parts: ["144"], label: null },
    { id: "gameLow1", value: "91", parts: ["91"], label: null },
    { id: "gameFrameTime", value: "6.9ms", parts: ["6.9ms"], label: null },
    { id: "gameInputLatency", value: "12ms", parts: ["12ms"], label: null },
  ],
);
assert.deepEqual(
  cells(
    {
      game: {
        active: false,
        status: "idle",
        pid: null,
        fps: null,
        low1Fps: null,
        frameTimeMs: null,
        inputLatencyMs: null,
      },
    },
    ["gameFps", "gameLow1"],
    ["game"],
  ),
  [
    { id: "gameFps", value: "—", parts: ["—"], label: null },
    { id: "gameLow1", value: "—", parts: ["—"], label: null },
  ],
  "no game in front: every game field is a dash",
);
// The game pipe contract: Rust dials \\.\pipe\fob-game; the helper serves
// the same name through NamedPipeServerStream (which adds the prefix).
const gameMetricsRs = readFileSync(
  new URL("../src-tauri/src/game_metrics.rs", import.meta.url),
  "utf8",
);
const helperProgram = readFileSync(
  new URL("../sensors-helper/src/Program.cs", import.meta.url),
  "utf8",
);
assert.ok(
  gameMetricsRs.includes('r"\\\\.\\pipe\\fob-game"'),
  "Rust dials the game pipe",
);
assert.ok(
  helperProgram.includes('GamePipeName = "fob-game"'),
  "the helper serves the game pipe",
);
// Drag and drop helpers still used elsewhere.
const four = ["cpu", "gpu", "ram", "net"];
assert.deepEqual(reorderMetric(four, 0, 4), ["gpu", "ram", "net", "cpu"]);
assert.deepEqual(reorderMetric(four, 3, 0), ["net", "cpu", "gpu", "ram"]);
assert.deepEqual(reorderMetric(four, 1, 3), ["cpu", "ram", "gpu", "net"]);
assert.equal(reorderMetric(four, 1, 1), four, "dropped on itself");
assert.equal(reorderMetric(four, 1, 2), four, "dropped right after itself");
assert.equal(reorderMetric(four, -1, 2), four);
assert.equal(reorderMetric(four, 0, 9), four);
assert.deepEqual(four, ["cpu", "gpu", "ram", "net"], "input untouched");
assert.equal(dropSlot(10, [{ top: 0, bottom: 20 }]), 1);
// Charts: usage and the single readings that had one scale; power, voltage
// and frequency have no curve at all.
const hist = [
  { timestamp: 1, cpu: 10, gpus: { a: 20, b: 70 }, received: 3000, sent: 1000 },
  { timestamp: 2, cpu: null, gpus: {}, received: null, sent: null },
];
assert.equal(chartFor("cpu", hist).max, 100);
assert.equal(chartFor("gpu", hist).pick(hist[0]), 70);
assert.equal(chartFor("gpu", hist).pick(hist[1]), null);
assert.equal(chartFor("net", hist).max, 4000);
assert.equal(chartFor("net", hist).pick(hist[1]), null);
assert.equal(chartFor("disk", []).max, 1024);
assert.equal(chartFor("vram", hist), null);
assert.equal(chartFor("power", hist), null);
assert.equal(chartFor("cpuPower", hist), null);
assert.equal(chartFor("cpuClock", hist), null);
assert.equal(chartFor("cpuVoltage", hist), null);
assert.equal(chartFor("cpuTemp", hist).max, 100);

// Own appearance: unknown/removed/unset names → follow the main theme.
const TH = {
  Aurora: { name: "Aurora", label: "Aurora" },
  Lagoon: { name: "Lagoon", label: "Lagoon" },
  Frost: { name: "Frost", label: "Frost" },
};
const main = TH.Frost;
assert.equal(overlayTheme("", main, TH), main);
assert.equal(overlayTheme(undefined, main, TH), main);
assert.equal(overlayTheme(42, main, TH), main);
assert.equal(overlayTheme("Lagoon", main, TH), TH.Lagoon);
assert.equal(overlayTheme("removedTheme", main, TH), main);
assert.equal(overlayTheme("toString", main, TH), main, "no prototype keys");
assert.equal(
  overlayTheme("glassy", main, TH),
  main,
  "removed theme follows main",
);
assert.equal(
  overlayTheme("catppuccin", main, TH),
  main,
  "removed theme follows main",
);
assert.deepEqual(overlayThemeOptions(TH), [
  { value: "Aurora", label: "Aurora" },
  { value: "Lagoon", label: "Lagoon" },
  { value: "Frost", label: "Frost" },
]);
assert.equal(overlaySettings({ overlayTheme: "Frost" }).theme, "Frost");
assert.equal(overlaySettings({ overlayTheme: 3 }).theme, "");
assert.deepEqual(
  overlayColors({
    background: "#000",
    foreground: "#fff",
    primary: "#0af",
    border: "#333",
    "chart-1": "#f0a",
  }),
  {
    "--ob-bg": "#000",
    "--ob-fg": "#fff",
    "--ob-accent": "#0af",
    "--ob-border": "#333",
    "--ob-chart": "#f0a",
  },
);
// Pointer drag: slot from the pointer's y over the shown rows' boxes.
const rowsY = [0, 28, 56, 84].map((top) => ({ top, bottom: top + 28 }));
assert.equal(dropSlot(-10, rowsY), 0);
assert.equal(dropSlot(13, rowsY), 0);
assert.equal(dropSlot(15, rowsY), 1);
assert.equal(dropSlot(70, rowsY), 3);
assert.equal(dropSlot(99, rowsY), 4);
assert.equal(dropSlot(500, rowsY), 4);
assert.equal(dropSlot(5, []), 0);
// Dragging CPU (row 0) below the last row puts it last.
assert.deepEqual(reorderMetric(four, 0, dropSlot(120, rowsY)), [
  "gpu",
  "ram",
  "net",
  "cpu",
]);
// Ink centring from font metrics (11px; YaHei UI-like tall metrics vs a
// font whose ascent+descent equals the size).
const close = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} ≈ ${b}`);
close(
  inkShift(10, {
    fontBoundingBoxAscent: 8,
    fontBoundingBoxDescent: 2,
    actualBoundingBoxAscent: 6,
    actualBoundingBoxDescent: 0,
  }),
  0,
);
// Ideographs (ink 9.5 above / 1.2 below baseline) in a font with 11.6 / 3.0
// metrics: baseline at 9.8, ink centre 5.65, so 0.15 px up.
close(
  inkShift(11, {
    fontBoundingBoxAscent: 11.6,
    fontBoundingBoxDescent: 3,
    actualBoundingBoxAscent: 9.5,
    actualBoundingBoxDescent: 1.2,
  }),
  -0.15,
);
// Digits sit on the baseline with no descent; in a 13px box whose metrics
// are 13 / 3, the baseline is at 11.5 and the ink centre at 6.85: 0.35 px up.
close(
  inkShift(13, {
    fontBoundingBoxAscent: 13,
    fontBoundingBoxDescent: 3,
    actualBoundingBoxAscent: 9.3,
    actualBoundingBoxDescent: 0,
  }),
  -0.35,
);
// Preset auto-save: customisations live in the active preset's profile and
// survive switching presets and switching back; reset only touches that one.
{
  const base = {
    overlayPreset: "daily",
    overlayPresets: { daily: overlayPresetProfile("daily") },
    overlayMetrics: ["cpu", "gpu"],
    overlayHeight: 44,
  };
  const custom = saveOverlayPreset(base, "daily", {
    overlayMetrics: ["cpu", "gpu", "ram"],
    overlayDensity: "compact",
    overlayHeight: 50,
  });
  assert.deepEqual(custom.overlayPresets.daily.metrics, ["cpu", "gpu", "ram"]);
  assert.equal(custom.overlayPresets.daily.density, "compact");
  assert.equal(custom.overlayPresets.daily.height, 50);
  const gaming = applyOverlayPreset(custom, "gaming");
  assert.equal(gaming.overlayPreset, "gaming");
  assert.deepEqual(
    gaming.overlayMetrics,
    overlayPresetProfile("gaming").metrics,
  );
  assert.equal(gaming.overlayHeight, 42);
  const back = applyOverlayPreset(gaming, "daily");
  assert.deepEqual(back.overlayMetrics, ["cpu", "gpu", "ram"]);
  assert.equal(back.overlayHeight, 50);
  assert.equal(back.overlayDensity, "compact");
  const reset = saveOverlayPreset(back, "daily", {
    ...overlayPresetPatch("daily", overlayPresetProfile("daily")),
  });
  assert.equal(reset.overlayHeight, 44);
  assert.equal(reset.overlayDensity, "normal");
  assert.deepEqual(reset.overlayPresets.daily, overlayPresetProfile("daily"));
}
// Presets also carry their own opacity, dock and dragged position; a drag
// save lands in the profile, later edits preserve it, and reset clears it.
{
  const position = {
    monitor: "\\\\.\\DISPLAY1",
    dx: 10,
    dy: 0,
    align: "right",
    anchor_x: 5,
  };
  const dragged = saveOverlayPreset(
    {
      overlayPreset: "daily",
      overlayPresets: { daily: overlayPresetProfile("daily") },
      overlayOpacity: 60,
      overlayDock: "top",
    },
    "daily",
    {
      overlayPosition: position,
      overlayDock: "bottom",
      overlayMetrics: ["cpu"],
    },
  );
  assert.deepEqual(dragged.overlayPresets.daily.position, position);
  assert.equal(dragged.overlayPresets.daily.dock, "bottom");
  assert.equal(dragged.overlayDock, "bottom");
  // A later edit to the same preset must not wipe the stored position.
  const edited = saveOverlayPreset(dragged, "daily", { overlayHeight: 50 });
  assert.deepEqual(
    edited.overlayPresets.daily.position,
    position,
    "height edit keeps the position",
  );
  assert.equal(edited.overlayPresets.daily.dock, "bottom");
  // The opacity slider save keeps position too.
  const opacity = saveOverlayPreset(edited, "daily", { overlayOpacity: 90 });
  assert.equal(opacity.overlayPresets.daily.opacity, 90);
  assert.deepEqual(opacity.overlayPresets.daily.position, position);
  // Switching away restores the other preset's own values and never leaves
  // a stray top-level overlayPosition.
  const away = applyOverlayPreset(opacity, "compact");
  assert.equal(away.overlayOpacity, 60);
  assert.equal(away.overlayDock, "top");
  assert.equal("overlayPosition" in away, false);
  const back = applyOverlayPreset(away, "daily");
  assert.equal(back.overlayOpacity, 90);
  assert.equal(back.overlayDock, "bottom");
  assert.deepEqual(back.overlayPresets.daily.position, position);
  // Reset restores factory opacity/dock and clears the position.
  const reset = saveOverlayPreset(back, "daily", {
    ...overlayPresetPatch("daily", overlayPresetProfile("daily")),
  });
  assert.equal(reset.overlayPresets.daily.opacity, 60);
  assert.equal(reset.overlayPresets.daily.dock, "top");
  assert.equal(reset.overlayPresets.daily.position, null);
  assert.equal(reset.overlayOpacity, 60);
  assert.equal(reset.overlayDock, "top");
  assert.equal("overlayPosition" in reset, false);
}
// The appearance theme travels with the preset: switching presets restores
// each one's own theme, and reset clears it back to follow.
{
  const base = {
    overlayPreset: "daily",
    overlayPresets: {
      daily: overlayPresetProfile("daily"),
      gaming: overlayPresetProfile("gaming"),
    },
    overlayTheme: "",
  };
  const themed = saveOverlayPreset(base, "daily", { overlayTheme: "TauCeti" });
  assert.equal(themed.overlayPresets.daily.theme, "TauCeti");
  const gaming = applyOverlayPreset(themed, "gaming");
  assert.equal(gaming.overlayTheme, "", "gaming follows the main theme");
  const back = applyOverlayPreset(gaming, "daily");
  assert.equal(back.overlayTheme, "TauCeti");
  const reset = saveOverlayPreset(back, "daily", {
    ...overlayPresetPatch("daily", overlayPresetProfile("daily")),
  });
  assert.equal(reset.overlayTheme, "");
  assert.equal(reset.overlayPresets.daily.theme, "");
  assert.deepEqual(reset.overlayPresets.daily, overlayPresetProfile("daily"));
}

// Fixed-width slots: every metric renders its widest possible text as an
// invisible placeholder, so the window never chases the digits. Walk each
// metric's boundary values (minimum, typical, dashes, maximum) and check the
// template covers what cells() can actually emit. Character counts are a
// proxy — digits are tabular — the pixel truth is checked in the browser
// sweep (scripts/overlay-width-check.py).
{
  const GIB = 1024 ** 3;
  const MIB = 1024 ** 2;
  for (const id of METRICS) {
    const templates = SLOT_TEMPLATES[id];
    assert.ok(
      Array.isArray(templates) && templates.length > 0,
      `${id} has slot templates`,
    );
    for (const t of templates)
      assert.ok(t.length > 0, `${id} templates non-empty`);
  }
  // The voltage label flickers between "Vcore", "VID" and ""; its slot is
  // pinned to the widest of the three.
  assert.equal(CPU_VOLTAGE_LABEL_TEMPLATE, "Vcore");
  assert.ok(CPU_VOLTAGE_LABEL_TEMPLATE.length >= "VID".length);

  /** Boundary readings per metric: [label, reading patch]. */
  const battery = /** @type {[string, Record<string, any>][]} */ ([
    ["cpu", { cpu: 0 }],
    ["cpu", { cpu: 4.2 }],
    ["cpu", { cpu: 99.9 }],
    ["cpu", { cpu: 100 }],
    ["cpu", { cpu: null }],
    ["gpu", { gpu: null }],
    ["cpuTemp", { cpuTemp: 0 }],
    ["cpuTemp", { cpuTemp: 55.6 }],
    ["cpuTemp", { cpuTemp: 100 }],
    ["cpuTemp", { cpuTemp: null }],
    ["gpuTemp", { gpuTemp: null }],
    ["cpuPower", { cpuPower: 0 }],
    ["cpuPower", { cpuPower: 45 }],
    ["cpuPower", { cpuPower: 999 }],
    ["cpuPower", { cpuPower: null }],
    ["power", { gpuPower: null }],
    ["cpuVoltage", { cpuVoltage: 0 }],
    ["cpuVoltage", { cpuVoltage: 0.05 }],
    ["cpuVoltage", { cpuVoltage: 1.28, cpuVoltageSource: "measured" }],
    ["cpuVoltage", { cpuVoltage: 1.5, cpuVoltageSource: "requested" }],
    ["cpuVoltage", { cpuVoltage: null }],
    ["cpuClock", { cpuClock: 0 }],
    ["cpuClock", { cpuClock: 1000 }],
    ["cpuClock", { cpuClock: 5320 }],
    ["cpuClock", { cpuClock: 8200 }],
    ["cpuClock", { cpuClock: null }],
    ["ram", { ramUsed: 0 }],
    ["ram", { ramUsed: 13.4 * GIB }],
    ["ram", { ramUsed: 999.9 * GIB }],
    ["ram", { ramUsed: null }],
    ["vram", { vramUsed: null }],
    ["disk", { diskRead: 0, diskWrite: 0 }],
    ["disk", { diskRead: 940 * MIB, diskWrite: 12 * 1024 }],
    ["disk", { diskRead: 999 * MIB, diskWrite: 999 * MIB }],
    // shortRate rounds 999.5+ up to the next magnitude: "1000M" is real.
    ["disk", { diskRead: 999.5 * MIB, diskWrite: 999.5 * MIB }],
    ["disk", { diskRead: null, diskWrite: null }],
    ["net", { netRx: 0, netTx: 0 }],
    ["net", { netRx: 1023, netTx: 2048 }],
    // formatRate renders 99.95 as "100.0" at the next unit: the widest
    // string it can emit (~105 MB/s bursts hit it).
    ["net", { netRx: 99.95 * 1024, netTx: 99.95 * 1024 ** 2 }],
    ["net", { netRx: 1023 * MIB, netTx: 1023 * MIB }],
    ["net", { netRx: 99.95 * MIB, netTx: 1023.5 * MIB }],
    ["net", { netRx: 999 * GIB, netTx: null }],
    ["net", { netRx: null, netTx: null }],
    [
      "gameFps",
      {
        game: {
          active: true,
          status: "ok",
          fps: 0,
          low1Fps: 0,
          frameTimeMs: 0,
          inputLatencyMs: 0,
        },
      },
    ],
    [
      "gameFps",
      {
        game: {
          active: true,
          status: "ok",
          fps: 9,
          low1Fps: 9,
          frameTimeMs: 4.1,
          inputLatencyMs: 1,
        },
      },
    ],
    [
      "gameFps",
      {
        game: {
          active: true,
          status: "ok",
          fps: 240,
          low1Fps: 240,
          frameTimeMs: 120.5,
          inputLatencyMs: 240,
        },
      },
    ],
    [
      "gameFps",
      {
        game: {
          active: true,
          status: "ok",
          fps: 999,
          low1Fps: 999,
          frameTimeMs: 999.9,
          inputLatencyMs: 999,
        },
      },
    ],
    [
      "gameFps",
      {
        game: {
          active: false,
          status: "idle",
          fps: null,
          low1Fps: null,
          frameTimeMs: null,
          inputLatencyMs: null,
        },
      },
    ],
  ]);
  for (const [id, patch] of battery) {
    const cellsOut = cells(patch, [id]);
    assert.ok(
      cellsOut.some((c) => c.id === id),
      `${id} renders in its block`,
    );
    for (const cell of cellsOut) {
      if (cell.block || !cell.parts.length) continue;
      for (const part of cell.parts) {
        const template = partTemplate(cell.id, part);
        assert.ok(
          template.length > 0,
          `${cell.id} part "${part}" has a template`,
        );
        assert.ok(
          template.length >= part.length,
          `template "${template}" covers "${part}"`,
        );
        const prefixLen = PART_PREFIX_LEN[cell.id] ?? 0;
        if (prefixLen) {
          assert.equal(
            template.slice(0, prefixLen),
            part.slice(0, prefixLen),
            `prefix of "${template}" matches "${part}"`,
          );
        } else if (part !== "—") {
          // Units stay put: the live text and its placeholder end alike.
          const suffix = (s) => s.match(/[^\d]*$/)[0];
          assert.ok(
            template.endsWith(suffix(part)),
            `template "${template}" keeps the "${suffix(part)}" suffix of "${part}"`,
          );
        }
      }
    }
  }
  // The formatter edges the templates were sized against.
  assert.equal(shortRate(999.5 * MIB), "1000M");
  assert.equal(shortRate(999 * MIB), "999M");
  assert.equal(shortRate(999), "999B");
}

console.log(
  "PASS: status bar settings, metric order, cell text and slot templates",
);
