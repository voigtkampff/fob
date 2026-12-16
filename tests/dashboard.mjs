import assert from "node:assert/strict";
import {
  formatRate,
  formatGB,
  formatPercent,
  formatUptimeShort,
  formatDuration,
  uptimeInfo,
  averageCpu,
  systemVolume,
  gpuSummary,
  topByMemory,
  series,
  SPARK_WINDOW_MS,
  chartMax,
  sparklinePath,
  topBy,
  sensorSummary,
  sensorDevice,
  cpuTempRank,
  groupByHardware,
  formatSensor,
  voltageCard,
  voltageCardRows,
  voltageTip,
  coreVoltageMean,
  coreCluster,
  voltageRank,
  voltageReadings,
  fanGroups,
  fanText,
  byKind,
  setupState,
  setupSteps,
  mergeNetApps,
  sortedNetRows,
} from "../src/lib/utils/dashboard.js";
import { readFileSync } from "node:fs";
import { RESOURCE_WINDOW_MS } from "../src/lib/utils/resource-history.js";

assert.deepEqual(formatRate(null), { value: "—", unit: "" });
assert.deepEqual(formatRate(-1), { value: "—", unit: "" });
assert.deepEqual(formatRate(0), { value: "0", unit: "B/s" });
assert.deepEqual(formatRate(512), { value: "512", unit: "B/s" });
assert.deepEqual(formatRate(437 * 1024), { value: "437", unit: "KB/s" });
assert.deepEqual(formatRate(4.9 * 1024 * 1024), { value: "4.9", unit: "MB/s" });
assert.equal(formatGB(24.96 * 1024 ** 3, 2), "24.96 GB");
assert.equal(formatPercent(null), "n/a");
assert.equal(formatPercent(51.6), "52");

assert.equal(formatUptimeShort(26 * 3600 + 5), "kernel up 1 day, 2 hr");
assert.equal(formatUptimeShort(3 * 86400), "kernel up 3 days, 0 hr");
assert.equal(formatUptimeShort(3 * 3600 + 4 * 60), "kernel up 3 hr, 4 min");
assert.equal(formatUptimeShort(59), "kernel up 0 min");
assert.equal(formatDuration(69 * 3600), "2 days, 21 hr");
// Fast Startup: kernel up 2 days 21 hr, but started 3 h 4 min ago.
const now = 2_000_000_000;
assert.deepEqual(uptimeInfo(69 * 3600, now - (3 * 3600 + 240), now), {
  seconds: 3 * 3600 + 240,
  sinceStart: true,
  kernel: 69 * 3600,
});
assert.deepEqual(uptimeInfo(600, null, now), {
  seconds: 600,
  sinceStart: false,
  kernel: 600,
});
// Never more than the kernel uptime, never negative.
assert.equal(uptimeInfo(600, now - 5000, now).seconds, 600);
assert.equal(uptimeInfo(600, now + 50, now).seconds, 0);

assert.equal(averageCpu([10, 20, 30, 40]), 25);
assert.equal(averageCpu([]), null);
assert.equal(averageCpu([10, NaN]), null);

const vols = [
  { mount: "D:\\", total: 2000, available: 1000 },
  { mount: "C:\\", total: 1000, available: 400 },
];
assert.equal(systemVolume(vols)?.mount, "C:\\");
assert.equal(
  systemVolume([
    { mount: "/boot", total: 1, available: 1 },
    { mount: "/", total: 9, available: 3 },
  ])?.mount,
  "/",
);
assert.equal(
  systemVolume([
    { mount: "/a", total: 1, available: 1 },
    { mount: "/b", total: 9, available: 3 },
  ])?.mount,
  "/b",
);
assert.equal(systemVolume([]), null);

assert.deepEqual(gpuSummary([]), { percent: null, name: null });
assert.deepEqual(gpuSummary([{ name: "iGPU", utilization: null }]), {
  percent: null,
  name: "iGPU",
});
assert.deepEqual(
  gpuSummary([
    { name: "iGPU", utilization: 3 },
    { name: "RTX", utilization: 40 },
    { name: "X", utilization: null },
  ]),
  { percent: 40, name: "RTX" },
);

const procs = [
  { pid: 3, memory_usage: 10 },
  { pid: 1, memory_usage: 50 },
  { pid: 2, memory_usage: 50 },
  { pid: 4, memory_usage: 5 },
];
assert.deepEqual(
  topByMemory(procs, 3).map((p) => p.pid),
  [1, 2, 3],
);
assert.equal(procs[0].pid, 3, "input is not mutated");

assert.deepEqual(series([{ cpu: 1 }, { cpu: null }, { cpu: NaN }, {}], "cpu"), [
  1,
  null,
  null,
  null,
]);
assert.equal(chartMax([[null, 10], [20]]), 1024);
assert.equal(chartMax([[5000], [null]]), 5000);

const at = (/** @type {number} */ t, /** @type {number|null} */ v) => ({
  timestamp: t,
  v,
});
const pickV = (/** @type {{v: number|null}} */ s) => s.v;
assert.equal(sparklinePath([], pickV, { width: 10, height: 10, max: 1 }), "");
// a full 120 s of samples spans the whole width
assert.equal(
  sparklinePath([at(0, 0), at(60_000, 50), at(120_000, 100)], pickV, {
    width: 100,
    height: 10,
    max: 100,
  }),
  "M0.0,10.0L50.0,5.0L100.0,0.0",
);
// a short history is drawn at its real time position: right edge, growing left
assert.equal(
  sparklinePath([at(0, 10), at(6_000, 10)], pickV, {
    width: 120,
    height: 10,
    max: 10,
  }),
  "M114.0,0.0L120.0,0.0",
);
// nulls break the line; a long gap keeps its width instead of collapsing to one slot
assert.equal(
  sparklinePath(
    [at(0, 10), at(3_000, null), at(90_000, 10), at(93_000, 10)],
    pickV,
    {
      width: 93,
      height: 10,
      max: 10,
      windowMs: 93_000,
    },
  ),
  "M0.0,0.0M90.0,0.0L93.0,0.0",
);
// samples older than the window are dropped; values above max are clamped
assert.equal(
  sparklinePath([at(0, 5), at(200_000, 200)], pickV, {
    width: 100,
    height: 10,
    max: 100,
  }),
  "M100.0,0.0",
);
assert.equal(SPARK_WINDOW_MS, RESOURCE_WINDOW_MS, "same window as main charts");

// detail views
const ps = [
  { pid: 1, cpu_usage: 5, gpu_usage: null },
  { pid: 2, cpu_usage: 50, gpu_usage: 3 },
  { pid: 3, cpu_usage: NaN, gpu_usage: 9 },
];
assert.deepEqual(
  topBy(ps, (p) => p.cpu_usage).map((p) => p.pid),
  [2, 1],
);
assert.deepEqual(
  topBy(ps, (p) => p.gpu_usage, 1).map((p) => p.pid),
  [3],
);
assert.deepEqual(
  topBy(null, (p) => p),
  [],
);

const sensors = [
  { hardware: "Example Chip", name: "CPU", kind: "temperature", value: 41 },
  {
    hardware: "Example Hybrid CPU",
    name: "Core Max",
    kind: "temperature",
    value: 55,
  },
  {
    hardware: "Example Hybrid CPU",
    name: "CPU Package",
    kind: "temperature",
    value: 52,
  },
  {
    hardware: "NVIDIA Example GPU",
    name: "GPU Core",
    kind: "temperature",
    value: 48.5,
  },
  { hardware: "Example Chip", name: "Fan #1", kind: "fan", value: 1102 },
  { hardware: "Example Chip", name: "Fan #2", kind: "fan", value: 1349 },
  {
    hardware: "Example Chip",
    name: "Fan #2 duty",
    kind: "control",
    value: 42,
  },
  {
    hardware: "Example Chip",
    id: "/lpc/example/0/voltage/0",
    name: "Vcore",
    kind: "voltage",
    value: 1.24,
  },
  {
    hardware: "Example Hybrid CPU",
    id: "/intelcpu/0/voltage/0",
    name: "CPU Core",
    kind: "voltage",
    value: 1.448608,
  },
  {
    hardware: "Example Hybrid CPU",
    id: "/intelcpu/0/voltage/1",
    name: "P-Core #1",
    kind: "voltage",
    value: 1.428589,
  },
];
const sum = sensorSummary(sensors);
assert.equal(sum.cpuTemp?.name, "CPU Package");
assert.equal(sum.gpuTemp?.name, "GPU Core");
assert.equal(sum.fan?.name, "Fan #2");
// The board's real VCore rail beats the CPU's requested-VID readout.
assert.equal(sum.cpuVoltage?.name, "Vcore");
assert.equal(sum.cpuPower, null, "no power sensor in this fixture");
assert.equal(sum.count, 10);
assert.deepEqual(sensorSummary([]), {
  cpuTemp: null,
  gpuTemp: null,
  fan: null,
  cpuVoltage: null,
  cpuPower: null,
  count: 0,
});
// CPU package power (W) is picked only from the CPU's package sensor.
const powered = sensorSummary([
  {
    hardware: "Example Hybrid CPU",
    name: "CPU Package",
    kind: "power",
    value: 85.3,
  },
  {
    hardware: "NVIDIA Example GPU",
    name: "GPU Package",
    kind: "power",
    value: 200,
  },
]);
assert.equal(powered.cpuPower?.value, 85.3);
// NVML only: GPU temp + fan duty, no CPU temp
const nv = sensorSummary([
  {
    hardware: "NVIDIA Example GPU",
    name: "GPU core",
    kind: "temperature",
    value: 50,
  },
  {
    hardware: "NVIDIA Example GPU",
    name: "GPU fan",
    kind: "control",
    value: 30,
  },
]);
assert.equal(nv.cpuTemp, null);
assert.equal(nv.gpuTemp?.value, 50);
assert.equal(nv.fan?.kind, "control");
assert.deepEqual(
  groupByHardware(sensors).map((g) => [g.hardware, g.sensors.length]),
  [
    ["Example Chip", 5],
    ["Example Hybrid CPU", 4],
    ["NVIDIA Example GPU", 1],
  ],
);
assert.equal(formatSensor(sensors[2]), "52 °C");
assert.equal(formatSensor(sensors[5]), "1349 RPM");
assert.equal(formatSensor(sensors[6]), "42 %");
assert.equal(formatSensor(sensors[7]), "1.240 V");
assert.equal(voltageRank(" VCore "), 0);
assert.equal(voltageRank("CPU Core"), 1);
assert.equal(voltageRank("CPU Core Voltage (SVI2 TFN)"), 1);
assert.equal(voltageRank("E-Core #3"), 2);
// 0.8.13: not a core-supply rail, so it is not a headline candidate.
assert.equal(voltageRank("CPU Termination"), 2);
// AMD's SVI2 core telemetry is a measured core rail, so it ranks with Vcore.
assert.equal(voltageRank("Core (SVI2 TFN)"), 0);
assert.deepEqual(
  voltageReadings([
    ...sensors,
    { hardware: "B", name: "CPU Termination", kind: "voltage", value: 0.54 },
  ]).map((s) => s.name),
  ["Vcore", "CPU Core", "CPU Termination", "P-Core #1"],
);
assert.deepEqual(
  voltageReadings(sensors).map((s) => s.name),
  ["Vcore", "CPU Core", "P-Core #1"],
);
// A CPU with only its own rails: "CPU Core" first, then the per-core ones.
assert.deepEqual(
  voltageReadings(sensors.slice(8)).map((s) => s.name),
  ["CPU Core", "P-Core #1"],
);
assert.deepEqual(voltageReadings([]), []);
assert.deepEqual(
  byKind([sensors[9], sensors[7], sensors[8], sensors[0]]).map((s) => s.name),
  ["CPU", "CPU Core", "P-Core #1", "Vcore"],
);
// The mini window's four rows: the two CPU rails and the P/E cluster means.
const v = (/** @type {string} */ name, /** @type {number} */ value) => ({
  hardware: "Example Hybrid CPU",
  name,
  kind: "voltage",
  value,
});
const card = voltageCard([
  v("Vcore", 1.24),
  v("CPU Core", 1.448608),
  v("P-Core #1", 1.4),
  v("P-Core #2", 1.42),
  v("E-Core #1", 1.36),
  v("E-Core #2", 1.38),
]);
assert.deepEqual(card, { vcore: 1.24, cpuCore: 1.448608, p: 1.41, e: 1.37 });
assert.equal(
  coreVoltageMean([v("P-Core #1", 1.4), v("P-Core #2", 1.42)], "p"),
  1.41,
);
// Cores that report nothing are left out: two of three cores still average.
assert.equal(
  coreVoltageMean([v("P-Core #1", 1.4), v("P-Core #3", 1.42)], "p"),
  1.41,
);
// A cluster with no reading at all, and a machine with no per-core rails.
assert.equal(coreVoltageMean([v("P-Core #1", 1.4)], "e"), null);
assert.equal(coreVoltageMean([], "p"), null);
assert.deepEqual(voltageCard([]), {
  vcore: null,
  cpuCore: null,
  p: null,
  e: null,
});
assert.deepEqual(
  voltageCard([v("Core #1", 1.1)]),
  { vcore: null, cpuCore: null, p: null, e: null },
  "an unnamed core is neither P nor E",
);
assert.deepEqual(
  [coreCluster("P-Core #1"), coreCluster("e-core #4"), coreCluster("CPU Core")],
  ["p", "e", null],
);
// Millivolt precision: 1.2345 rounds to 1.235, and formats like the rest.
assert.equal(
  coreVoltageMean([v("E-Core #1", 1.2345), v("E-Core #2", 1.2345)], "e"),
  1.235,
);
assert.equal(
  formatSensor({
    kind: "voltage",
    value: coreVoltageMean([v("E-Core #1", 1.3)], "e"),
  }),
  "1.300 V",
);
assert.equal(formatSensor({ kind: "voltage", value: card.p }), "1.410 V");

// The card renders only the rows this machine has: no P/E core readings, no
// empty P/E labels. The rule reads the data, not the vendor.
const keys = (list) => voltageCardRows(list).map((r) => r.key);
const rails = [v("Vcore", 1.24), v("CPU Core", 1.448608)];
assert.deepEqual(keys(rails), ["vcore", "cpuCore"], "no P/E cores: two rows");
assert.deepEqual(
  keys([...rails, v("P-Core #1", 1.4)]),
  ["vcore", "cpuCore", "p"],
  "P cores only",
);
assert.deepEqual(
  keys([...rails, v("E-Core #1", 1.36)]),
  ["vcore", "cpuCore", "e"],
  "E cores only",
);
assert.deepEqual(
  keys([...rails, v("P-Core #1", 1.4), v("E-Core #1", 1.36)]),
  ["vcore", "cpuCore", "p", "e"],
  "a hybrid CPU keeps all four",
);
// A machine that only names per-core rails still gets a useful card.
assert.deepEqual(keys([v("P-Core #1", 1.4), v("E-Core #1", 1.36)]), ["p", "e"]);
assert.deepEqual(keys([]), [], "no readings at all: no card");
// Hover text belongs to the four summary labels only. A per-core row is one
// reading, so the sentence about the cluster mean must never appear on it.
assert.deepEqual(
  [
    "Vcore",
    "CPU Core",
    "P-Core #3",
    "E-Core #7",
    "CPU Termination",
    "Core #1",
  ].map(voltageTip),
  ["vcore", "cpuCore", null, null, null, null],
);
const perCore = [
  ...Array.from({ length: 8 }, (_, i) => `P-Core #${i + 1}`),
  ...Array.from({ length: 8 }, (_, i) => `E-Core #${i + 1}`),
];
assert.deepEqual(
  perCore.map(voltageTip),
  perCore.map(() => null),
  "no per-core row carries the cluster-mean explanation",
);
// The card's rows are the four summary labels, so every row it draws has one.
assert.deepEqual(
  voltageCardRows([
    ...rails,
    ...perCore.map((n, i) => v(n, 1.3 + i * 0.01)),
  ]).map((r) => r.key),
  ["vcore", "cpuCore", "p", "e"],
);
{
  const base = {
    supported: true,
    bundled: true,
    pawnio_installed: false,
    installed: false,
    task: "missing",
    update_available: false,
    running: false,
    fake: false,
  };
  assert.equal(setupState(null), "none");
  assert.equal(setupState({ ...base, supported: false }), "none");
  assert.equal(setupState(base), "enable");
  // Uninstalled with a broken bundle still offers the install path: the
  // click reports the exact file instead of leaving a dead card.
  assert.equal(setupState({ ...base, bundled: false }), "enable");
  assert.equal(
    setupState({ ...base, installed: true, bundled: false }),
    "missing-files",
  );
  const done = { ...base, pawnio_installed: true, installed: true, task: "ok" };
  assert.equal(setupState({ ...done, running: true }), "ready");
  assert.equal(setupState(done), "starting");
  assert.equal(
    setupState({
      ...done,
      update_available: true,
      installed_version: "0.8.1",
      bundled_version: "0.8.2",
    }),
    "update",
  );
  assert.equal(setupState({ ...done, task: "mismatch" }), "repair");
  assert.equal(setupState({ ...base, task: "unknown" }), "repair");
  const fresh = setupSteps(base);
  assert.equal(fresh.length, 3);
  assert.match(fresh[0], /PawnIO driver/);
  assert.match(fresh[1], /C:\\Program Files\\Fob\\sensors/);
  assert.match(fresh[2], /“fob-sensors”/);
  const again = setupSteps(done);
  assert.equal(again.length, 2); // driver already there: no driver step
  assert.match(again[0], /^Replace/);
  assert.match(again[1], /^Re-create/);
}
console.log(
  "PASS: sensor helper pipe summary, fan groups, setup states and steps",
);

{
  let rows = mergeNetApps(
    new Map(),
    [
      { name: "chrome.exe", rx: 1000, tx: 10 },
      { name: "chrome.exe", rx: 500, tx: 0 },
      { name: "steam.exe", rx: 3000, tx: 0 },
      { name: "idle.exe", rx: 0, tx: 0 },
    ],
    1000,
  );
  assert.deepEqual(
    sortedNetRows(rows).map((r) => [r.name, r.rx, r.tx]),
    [
      ["steam.exe", 3000, 0],
      ["chrome.exe", 1500, 10],
      ["idle.exe", 0, 0],
    ],
  );
  // Next second: steam is quiet (kept, at 0), chrome continues.
  rows = mergeNetApps(rows, [{ name: "chrome.exe", rx: 200, tx: 0 }], 2000);
  assert.deepEqual(
    sortedNetRows(rows).map((r) => [r.name, r.rx]),
    [
      ["chrome.exe", 200],
      ["idle.exe", 0],
      ["steam.exe", 0],
    ],
  );
  // 31 s after its last traffic an app drops out.
  rows = mergeNetApps(rows, [], 31_500);
  assert.deepEqual(
    sortedNetRows(rows).map((r) => r.name),
    ["chrome.exe"],
  );
  rows = mergeNetApps(rows, [], 40_000);
  assert.equal(rows.size, 0);
}
console.log("PASS: per-app network rows group, stick for 30 s and sort");

// mini window: one fixed size; the cards view fits it; nothing resizes or moves it
{
  const {
    MINI,
    MINI_HEIGHT,
    miniCardsHeight,
    miniProcsHeight,
    fixedRows,
    miniStyle,
  } = await import("../src/lib/utils/mini-layout.js");
  const { readFileSync, readdirSync, statSync } = await import("node:fs");
  const { join } = await import("node:path");
  // The cards view is built only from fixed-height blocks: it fits, with a
  // few px of slack for DPI rounding, so it never shows a scrollbar.
  const cards = miniCardsHeight();
  assert.ok(
    cards <= MINI_HEIGHT,
    `cards view ${cards} px > window ${MINI_HEIGHT} px`,
  );
  assert.ok(MINI_HEIGHT - cards <= 8, "no large empty band under the cards");
  assert.equal(miniProcsHeight(), 2 + 8 + MINI.procHead + 5 * MINI.procRow);
  assert.match(miniStyle(), /--mini-procs:169px/);
  // Exactly MINI.procRows process rows whatever the data (0..12 processes).
  for (let n = 0; n <= 12; n++) {
    const rows = fixedRows(
      Array.from({ length: n }, (_, pid) => ({ pid })),
      MINI.procRows,
    );
    assert.equal(rows.length, MINI.procRows);
    assert.equal(rows.filter(Boolean).length, Math.min(n, MINI.procRows));
  }
  // 1080p at 150 %: 720 logical px minus a 48 px taskbar and the 8 px gap.
  assert.ok(MINI_HEIGHT + 8 <= 1080 / 1.5 - 48, "fits a 1080p screen at 150 %");
  // No frontend code can resize or move the mini window: view changes, data
  // refreshes and clicks (a blank-area click used to re-measure and call
  // fit_companion, which moved the whole window) only change the page.
  const files = [];
  const walk = (/** @type {string} */ dir) => {
    for (const name of readdirSync(dir)) {
      const path = join(dir, name);
      if (statSync(path).isDirectory()) walk(path);
      else if (/\.(svelte|ts|js)$/.test(name)) files.push(path);
    }
  };
  walk("src");
  for (const path of files) {
    const text = readFileSync(path, "utf8");
    for (const banned of [
      "fit_companion",
      "setSize(",
      "setPosition(",
      "scrollHeight",
    ]) {
      // Drag reordering reads scrollHeight to find the scrolling list it
      // should auto-scroll; it never sizes a window.
      if (banned === "scrollHeight" && path.endsWith("drag-reorder.js"))
        continue;
      assert.ok(!text.includes(banned), `${path} uses ${banned}`);
    }
  }
  const mini = readFileSync(
    "src/lib/components/MenuBarOverview.svelte",
    "utf8",
  );
  assert.ok(
    !/class="mini"[^>]*on:click/.test(mini),
    "no click handler on the panel",
  );
  assert.ok(
    !mini.includes("data-tauri-drag-region"),
    "the mini window is not draggable",
  );
  console.log(
    "PASS: mini window has one fixed size; cards fit; clicks never resize or move it",
  );
}

{
  // Same machines as headline_temps in src-tauri/src/sampling.rs.
  const { cases } = JSON.parse(
    readFileSync(
      new URL("./fixtures/headline-temps.json", import.meta.url),
      "utf8",
    ),
  );
  const key = (s) => (s == null ? null : s.id || s.value);
  for (const c of cases) {
    const sum = sensorSummary(c.sensors);
    assert.equal(key(sum.cpuTemp), c.cpu, `${c.machine}: CPU`);
    assert.equal(key(sum.gpuTemp), c.gpu, `${c.machine}: GPU`);
  }
  assert.equal(
    sensorDevice({
      hardware: "AMD Ryzen 7 8845H w/ Radeon 780M Graphics",
      id: "/amdcpu/0/temperature/2",
    }),
    "cpu",
    "an APU is a CPU whatever its name says",
  );
  assert.equal(
    sensorDevice({
      hardware: "Example Chip",
      id: "/lpc/example/0/temperature/0",
    }),
    "other",
  );
  assert.deepEqual(
    [
      "Core #1",
      "Core Average",
      "CCDs Max (Tdie)",
      "Tdie",
      "Core (Tctl/Tdie)",
      "CPU Package",
    ].map(cpuTempRank),
    [5, 4, 3, 2, 1, 0],
  );
  console.log(
    "PASS: CPU and GPU temperature picked per machine (Intel, AMD desktop, AMD APU laptop)",
  );
}

{
  const { SERIES_COLOR, DASHED, sparkAreaPath } = await import(
    "../src/lib/utils/chart-style.js"
  );
  const src = (p) =>
    readFileSync(new URL(`../src/${p}`, import.meta.url), "utf8");
  assert.equal(
    sparkAreaPath("M0,10L5,4M8,2L9,3", 36),
    "M0,10L5,4L5,36L0,36ZM8,2L9,3L9,36L8,36Z",
    "each run of the line closes to the baseline",
  );
  assert.equal(SERIES_COLOR.received, "var(--chart-1)");
  assert.equal(SERIES_COLOR.gpu_memory, "var(--chart-3)");
  assert.ok(
    DASHED.has("sent") &&
      DASHED.has("disk_write") &&
      DASHED.has("gpu_memory") &&
      !DASHED.has("received"),
  );
  for (const p of [
    "lib/components/stats/ResourceTrend.svelte",
    "lib/components/dashboard/Dashboard.svelte",
    "lib/components/dashboard/CardDetail.svelte",
  ]) {
    const s = src(p);
    assert.ok(
      s.includes("chart-style.js"),
      `${p} draws with the shared chart style`,
    );
    assert.ok(
      !/var\(--(peach|yellow|blue|green)\)"/.test(s),
      `${p}: no chart colour of its own`,
    );
  }
  // Dedicated GPU memory rides along with the GPU curve wherever the GPU
  // history is drawn, so each of those components reads gpu_memories. The
  // curve plots the percent; the hover and keyboard readouts show used bytes.
  for (const p of [
    "lib/components/stats/ResourceTrend.svelte",
    "lib/components/dashboard/Dashboard.svelte",
    "lib/components/dashboard/CardDetail.svelte",
  ]) {
    const s = src(p);
    assert.ok(s.includes("gpu_memories"), `${p} overlays the VRAM curve`);
    assert.ok(s.includes("formatBytes"), `${p} reads VRAM in bytes`);
  }
  assert.ok(
    src("lib/components/stats/ResourceTrend.svelte").includes(
      "gpu_memory_used",
    ),
    "ResourceTrend flattens the used bytes for the readout",
  );
  const cursor = src("lib/components/charts/ChartCursor.svelte");
  assert.ok(
    cursor.includes("format?:") &&
      cursor.includes("line.format(v, hit.sample)"),
    "ChartCursor lets a line format its own readout",
  );
  assert.ok(
    !src("lib/components/OverlayBar.svelte").includes("secondary") &&
      !src("lib/utils/overlay.js").includes("secondary"),
    "the status bar GPU curve stays a single line",
  );
  const { zh } = await import("../src/lib/i18n/strings.js");
  assert.equal(zh["stats.gpuMemory"], "显存");
  assert.ok(
    !/@media[^{]*\{\s*\.resource-grid/.test(src("app.css")),
    "the Processes cards keep one spacing at every window width",
  );
  // CPU and GPU detail headers are one block: model, specs line, then the
  // reading in the same size and weight, left aligned. Two renders, one
  // snippet, so the two panels cannot drift apart again.
  const cardDetail = src("lib/components/dashboard/CardDetail.svelte");
  assert.equal(
    cardDetail.split("{@render detailHead(").length - 1,
    2,
    "the CPU and GPU details render the same header",
  );
  assert.ok(cardDetail.includes("{#snippet detailHead("), "one header snippet");
  assert.ok(!cardDetail.includes("head-row"), "no header floating right");
  assert.ok(
    !/\.identity/.test(cardDetail),
    "no second header layout of its own",
  );
  assert.match(
    cardDetail,
    /\.head-block \.big \{[^}]*line-height:/,
    "the reading's line height belongs to the shared header",
  );
  // The voltage hint is the app's own native `title` (the yellow system box),
  // not a bubble: one title on the row label itself, and no tooltip markup in
  // either place, so a trigger on the card or list container cannot come back.
  assert.match(
    cardDetail,
    /<span class="name" title=\{\$t\(`voltage\.tip\.\$\{row\.key\}`\)\}/,
    "the card's voltage label carries the native hint",
  );
  assert.equal(
    (cardDetail.match(/<Tooltip\./g) ?? []).length,
    0,
    "the card draws no tooltip of its own",
  );
  const sheet = src("lib/components/stats/ResourceDetailsContent.svelte");
  assert.equal(
    (sheet.match(/<Tooltip\./g) ?? []).length,
    0,
    "the detail list draws no tooltip of its own",
  );
  assert.match(
    sheet,
    /\{@const tip = voltageTip\(s\.name\)\}/,
    "the detail list asks voltageTip about each reading",
  );
  assert.match(
    sheet,
    /title=\{tip \?\? label\}/,
    "a row without an explanation keeps the plain label as its hint",
  );
  const page = src("routes/+page.svelte");
  assert.ok(page.includes('= "processes";'), "Fob starts on the Processes tab");
  console.log(
    "PASS: one chart style everywhere; Processes tab default; card spacing fixed",
  );
}

{
  const field = readFileSync(
    new URL("../src/lib/components/HotkeyField.svelte", import.meta.url),
    "utf8",
  );
  assert.ok(
    /class=\{`flex h-8 w-44 /.test(field),
    "every hotkey box has one fixed width",
  );
  assert.ok(
    field.includes('<span class="size-8 shrink-0" aria-hidden="true"></span>'),
    "an unset field keeps the clear button's slot",
  );
  console.log("PASS: hotkey fields line up set or unset");
}

{
  const field = readFileSync(
    new URL("../src/lib/components/HotkeyField.svelte", import.meta.url),
    "utf8",
  );
  const root = field.slice(field.indexOf("</script>"));
  assert.ok(
    root.trimStart().includes('<div class="w-[13.5rem]">'),
    "the field, error included, has one fixed width",
  );
  assert.ok(
    root.indexOf('role="alert"') < root.lastIndexOf("</div>"),
    "the error sits inside that width",
  );
  console.log("PASS: a hotkey error wraps under its box without moving it");
}
