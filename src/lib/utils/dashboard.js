import { helperView } from "./sensor-setup.js";
import { tEn } from "../i18n/strings.js";

/** @typedef {(key: string, vars?: Record<string, string | number>) => string} Translate */

// winperf card dashboard: pure formatting and series helpers (tested in tests/dashboard.mjs).
const GB = 1024 ** 3;

/** Bytes per second -> { value, unit }, e.g. 5_138_022 -> { value: "4.9", unit: "MB/s" }.
 * Unknown rates stay unknown ("—"), never 0.
 * @param {number | null | undefined} bytesPerSecond
 */
export function formatRate(bytesPerSecond) {
  if (
    bytesPerSecond == null ||
    !Number.isFinite(bytesPerSecond) ||
    bytesPerSecond < 0
  )
    return { value: "—", unit: "" };
  const units = ["B/s", "KB/s", "MB/s", "GB/s"];
  let value = bytesPerSecond;
  let i = 0;
  while (value >= 1024 && i < units.length - 1) {
    value /= 1024;
    i++;
  }
  if (i === 0) return { value: String(Math.round(value)), unit: units[0] };
  return {
    value: value >= 100 ? value.toFixed(0) : value.toFixed(1),
    unit: units[i],
  };
}

/** @param {number} bytes */
export function formatGB(bytes, digits = 1) {
  return `${(bytes / GB).toFixed(digits)} GB`;
}

/** Storage over this total (10 000 GB) reads as TB: five-digit GB figures
 * would overflow the detail page's big readings. */
export const STORAGE_TB_THRESHOLD = 10_000 * GB;

/**
 * Split a byte count into number + unit, switching to TB past the threshold
 * (or whenever the caller pins the unit, e.g. a volume list keyed off the
 * disk total).
 * @param {number} bytes
 * @param {number} [digits]
 * @param {boolean} [useTB]
 * @returns {[string, string]}
 */
export function splitStorage(bytes, digits = 1, useTB) {
  const tb = useTB ?? bytes > STORAGE_TB_THRESHOLD;
  return [(bytes / (tb ? GB * 1024 : GB)).toFixed(digits), tb ? "TB" : "GB"];
}

/**
 * @param {number} bytes
 * @param {number} [digits]
 * @param {boolean} [useTB]
 */
export function formatStorage(bytes, digits = 1, useTB) {
  const [value, unit] = splitStorage(bytes, digits, useTB);
  return `${value} ${unit}`;
}

/**
 * @param {number | null | undefined} value
 * @param {Translate} [t]
 */
export function formatPercent(value, t = tEn) {
  return value == null || !Number.isFinite(value)
    ? t("common.na")
    : String(Math.round(value));
}

/** Seconds -> "up 1 day, 2 hr" / "up 3 hr, 4 min" / "up 5 min".
 * @param {number} seconds
 * @param {Translate} [t]
 */
export function formatUptimeShort(seconds, t = tEn) {
  return t("uptime.up", { d: formatDuration(seconds, t) });
}

/** "2 days, 21 hr" / "3 hr, 4 min" / "5 min" (or the locale's form).
 * @param {number} seconds
 * @param {Translate} [t]
 */
export function formatDuration(seconds, t = tEn) {
  const d = Math.floor(seconds / 86400);
  const h = Math.floor((seconds % 86400) / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  if (d > 0) return t(d === 1 ? "dur.days" : "dur.daysPlural", { d, h });
  if (h > 0) return t("dur.hours", { h, m });
  return t("dur.minutes", { m });
}

/** A process run time: "4h 18m 25s" / "4时18分25秒". The process table
 * passes no `t`, so its run-time column reads "4h 18m 25s" in both languages.
 * @param {number} seconds
 * @param {Translate} [t]
 */
export function formatHms(seconds, t = tEn) {
  const s = Math.max(0, Math.floor(seconds));
  return t("dur.hms", {
    h: Math.floor(s / 3600),
    m: Math.floor((s % 3600) / 60),
    s: s % 60,
  });
}

/** What the uptime chip shows. With Windows Fast Startup the kernel uptime
 * spans days the PC was "shut down"; `startedAt` (Unix s, from the boot event
 * log) is the last real start, so prefer it when known.
 * @param {number} kernelUptime seconds
 * @param {number | null | undefined} startedAt Unix seconds
 * @param {number} nowSec Unix seconds
 */
export function uptimeInfo(kernelUptime, startedAt, nowSec) {
  if (startedAt == null || !Number.isFinite(startedAt))
    return { seconds: kernelUptime, sinceStart: false, kernel: kernelUptime };
  const since = Math.max(0, Math.round(nowSec - startedAt));
  return {
    seconds: Math.min(kernelUptime, since),
    sinceStart: true,
    kernel: kernelUptime,
  };
}

/** Average of per-core usage, or null when unknown.
 * @param {number[]} cores
 */
export function averageCpu(cores) {
  if (!cores?.length || cores.some((v) => !Number.isFinite(v))) return null;
  return Math.min(
    100,
    Math.max(0, cores.reduce((a, b) => a + b, 0) / cores.length),
  );
}

/** The system drive: C:\ on Windows, / elsewhere; falls back to the largest volume.
 * @template {{ mount: string, total: number, available: number }} V
 * @param {V[]} volumes
 * @returns {V | null}
 */
export function systemVolume(volumes) {
  if (!volumes?.length) return null;
  const norm = (/** @type {string} */ m) =>
    m.replace(/[\\/]+$/, "").toUpperCase();
  return (
    volumes.find((v) => norm(v.mount) === "C:") ??
    volumes.find((v) => v.mount === "/") ??
    [...volumes].sort((a, b) => b.total - a.total)[0]
  );
}

/** Busiest adapter wins; null when no adapter reports utilization.
 * @param {{ name: string, utilization: number | null }[]} gpus
 */
export function gpuSummary(gpus) {
  const known = (gpus ?? []).filter(
    (g) => g.utilization != null && Number.isFinite(g.utilization),
  );
  if (!known.length) return { percent: null, name: gpus?.[0]?.name ?? null };
  const top = known.reduce((a, b) =>
    /** @type {number} */ (b.utilization) >
    /** @type {number} */ (a.utilization)
      ? b
      : a,
  );
  return { percent: top.utilization, name: top.name };
}

/** @template {{ memory_usage: number, pid: number }} P
 * @param {P[]} processes
 * @returns {P[]}
 */
export function topByMemory(processes, count = 5) {
  /** @type {P[]} */
  const top = [];
  for (const process of processes ?? []) {
    let index = top.length;
    while (index > 0) {
      const prev = top[index - 1];
      if (
        prev.memory_usage > process.memory_usage ||
        (prev.memory_usage === process.memory_usage && prev.pid <= process.pid)
      )
        break;
      index--;
    }
    if (index >= count) continue;
    top.splice(index, 0, process);
    if (top.length > count) top.pop();
  }
  return top;
}

/** Pull one metric out of the bounded history, keeping gaps as null.
 * @param {Record<string, any>[]} history
 * @param {string} key
 * @returns {(number | null)[]}
 */
export function series(history, key) {
  return (history ?? []).map((s) => {
    const v = s[key];
    return typeof v === "number" && Number.isFinite(v) ? v : null;
  });
}

/** Scale for a shared network chart: at least 1 KB/s so idle lines sit at the bottom.
 * @param {(number | null)[][]} lines
 */
export function chartMax(lines, floor = 1024) {
  return Math.max(floor, ...lines.flat().map((v) => v ?? 0));
}

/** Every small chart shows the same fixed time window (matches the main window charts). */
export const SPARK_WINDOW_MS = 120_000;

/**
 * Peak of the values inside the displayed window only, so one stale spike
 * minutes ago cannot flatten the visible mini curves.
 * @param {any[] | null | undefined} history
 * @param {(s: any) => number | null | undefined} pick
 * @param {number} [floor]
 */
export function windowPeak(history, pick, floor = 0) {
  const list = history ?? [];
  if (!list.length) return floor;
  const right = list[list.length - 1].timestamp;
  const left = right - SPARK_WINDOW_MS;
  let m = floor;
  for (const s of list) {
    if (s.timestamp < left || s.timestamp > right) continue;
    const v = pick(s);
    if (typeof v === "number" && Number.isFinite(v)) m = Math.max(m, v);
  }
  return m;
}

/** SVG path for a sparkline on a fixed time axis: the newest sample sits at the
 * right edge, `windowMs` earlier is the left edge, so a short history is a short
 * line at the right that grows leftwards. Null values and samples older than the
 * window are not drawn; a null breaks the line.
 * @param {{ timestamp: number }[]} history
 * @param {(sample: any) => number | null | undefined} pick
 * @param {{ width: number, height: number, max: number, end?: number, windowMs?: number }} box
 */
export function sparklinePath(
  history,
  pick,
  { width, height, max, end, windowMs = SPARK_WINDOW_MS },
) {
  const list = history ?? [];
  if (!list.length || max <= 0 || windowMs <= 0) return "";
  const right = end ?? list[list.length - 1].timestamp;
  const left = right - windowMs;
  let path = "";
  let pen = false;
  let prev = null;
  for (const sample of list) {
    const v = pick(sample);
    if (
      typeof v !== "number" ||
      !Number.isFinite(v) ||
      sample.timestamp < left ||
      sample.timestamp > right
    ) {
      pen = false;
      prev = null;
      continue;
    }
    const x = ((sample.timestamp - left) / windowMs) * width;
    const y = height - (Math.min(Math.max(v, 0), max) / max) * height;
    if (pen && prev) {
      // Horizontal-tangent cubic so adjacent samples meet without a kink.
      const mid = ((prev.x + x) / 2).toFixed(1);
      path += `C${mid},${prev.y} ${mid},${y.toFixed(1)} ${x.toFixed(1)},${y.toFixed(1)}`;
    } else {
      path += `M${x.toFixed(1)},${y.toFixed(1)}`;
    }
    prev = { x: +x.toFixed(1), y: +y.toFixed(1) };
    pen = true;
  }
  return path;
}

/** Top `count` items by a numeric key (descending); items without a value are skipped.
 * @template T
 * @param {T[]} items
 * @param {(item: T) => number | null | undefined} key
 * @returns {T[]}
 */
export function topBy(items, key, count = 10) {
  return (items ?? [])
    .map((item) => ({ item, value: key(item) }))
    .filter((x) => typeof x.value === "number" && Number.isFinite(x.value))
    .sort(
      (a, b) =>
        /** @type {number} */ (b.value) - /** @type {number} */ (a.value),
    )
    .slice(0, count)
    .map((x) => x.item);
}

/** Pick headline readings for the Temp & fan card.
 * @param {{ hardware: string, id?: string, name: string, kind: "temperature" | "fan" | "control" | "voltage" | "power", value: number }[]} sensors
 */
export function sensorSummary(sensors) {
  const list = sensors ?? [];
  const temps = list.filter(
    (s) => s.kind === "temperature" && Number.isFinite(s.value),
  );
  const best = (/** @type {"cpu" | "gpu"} */ kind) => {
    const rank = kind === "cpu" ? cpuTempRank : gpuTempRank;
    let pick = null;
    for (const s of temps)
      if (sensorDevice(s) === kind && (!pick || rank(s.name) < rank(pick.name)))
        pick = s;
    return pick;
  };
  const cpuTemp = best("cpu");
  const gpuTemp = best("gpu");
  const fans = list.filter((s) => s.kind === "fan" && s.value > 0);
  const fan = fans.length
    ? fans.reduce((a, b) => (b.value > a.value ? b : a))
    : (list.find((s) => s.kind === "control") ?? null);
  // LHM's CPU package power (W): the only power sensor the helper sends, and
  // the one the details page labels "CPU package power" to separate it from
  // the GPU's power.
  const cpuPower =
    list.find(
      (s) =>
        s.kind === "power" &&
        Number.isFinite(s.value) &&
        sensorDevice(s) === "cpu" &&
        s.name.toLowerCase().includes("package"),
    ) ?? null;
  return {
    cpuTemp,
    gpuTemp,
    fan,
    cpuVoltage: voltageReadings(list)[0] ?? null,
    cpuPower,
    count: list.length,
  };
}

/** Which device a sensor belongs to. LibreHardwareMonitor ids start with
 * the hardware type ("/amdcpu/0/…", "/gpu-nvidia/0/…"), so an APU whose
 * name says "Radeon … Graphics" is still a CPU; NVML ids start "nvml/".
 * Without an id, fall back to the hardware name, CPU words first. Same rules
 * as headline_temps in src-tauri/src/sampling.rs.
 * @param {{ hardware: string, id?: string }} s
 * @returns {"cpu" | "gpu" | "other"} */
export function sensorDevice(s) {
  const id = (s.id ?? "").toLowerCase();
  if (id) {
    if (/^\/(amdcpu|intelcpu|cpu)\//.test(id)) return "cpu";
    if (/^(\/(gpu-[a-z]+|nvidiagpu|atigpu)\/|nvml\/)/.test(id)) return "gpu";
    return "other";
  }
  const hw = s.hardware.toLowerCase();
  if (/ryzen|intel core|core i\d|core ultra|\bcpu\b|processor/.test(hw))
    return "cpu";
  if (/gpu|nvidia|geforce|radeon|\barc\b/.test(hw)) return "gpu";
  return "other";
}

/** Which CPU temperature to show first (lower is better): package, then
 * Tctl/Tdie, Tdie, a CCD average or max, a core max or average, anything.
 * @param {string} name */
export function cpuTempRank(name) {
  const n = name.toLowerCase();
  if (n.includes("package")) return 0;
  if (n.includes("tctl")) return 1;
  if (n.includes("tdie") && !n.includes("ccd")) return 2;
  if (n.includes("ccd") && /average|max/.test(n)) return 3;
  if (n.includes("core") && /average|max/.test(n)) return 4;
  return 5;
}

/** GPU: the core reading before hot spot, memory and the rest.
 * @param {string} name */
export function gpuTempRank(name) {
  const n = name.toLowerCase();
  return n.includes("hot") || n.includes("memory") ? 1 : 0;
}

/** Group sensors by hardware, keeping first-seen order.
 * @template {{ hardware: string }} S
 * @param {S[]} sensors
 * @returns {{ hardware: string, sensors: S[] }[]}
 */
export function groupByHardware(sensors) {
  /** @type {Map<string, S[]>} */
  const groups = new Map();
  for (const s of sensors ?? []) {
    if (!groups.has(s.hardware)) groups.set(s.hardware, []);
    /** @type {S[]} */ (groups.get(s.hardware)).push(s);
  }
  return [...groups].map(([hardware, list]) => ({ hardware, sensors: list }));
}

/** @param {{ kind: string, value: number }} s */
export function formatSensor(s) {
  if (s.kind === "temperature") return `${s.value.toFixed(0)} °C`;
  if (s.kind === "fan") return `${Math.round(s.value)} RPM`;
  if (s.kind === "voltage") return `${s.value.toFixed(3)} V`;
  return `${Math.round(s.value)} %`;
}

/** Natural order for sensor names ("Fan #2" before "Fan #10"). */
const natural = new Intl.Collator("en", { numeric: true, sensitivity: "base" });

/** Which voltage reading is the CPU's core supply: the board's VCore rail
 * (0), the CPU's own request "CPU Core" (1), or neither (2). The measured
 * rail wins; a per-core voltage or a non-core rail (CPU Termination) is not
 * a headline candidate. SVI2 is the CPU's own core telemetry (AMD), so it
 * counts as measured. Same rule as voltage_source in
 * src-tauri/src/sampling.rs.
 * @param {string} name */
export function voltageRank(name) {
  const n = name.trim().toLowerCase();
  if (n.includes("vcore")) return 0;
  if (n.includes("cpu core")) return 1;
  if (n.includes("svi2")) return 0;
  return 2;
}

/** Every voltage reading, headline pick first, names in natural order within
 * a rank.
 * @template {{ kind: string, name: string, value: number }} S
 * @param {S[]} sensors
 * @returns {S[]}
 */
export function voltageReadings(sensors) {
  return (sensors ?? [])
    .filter((s) => s.kind === "voltage" && Number.isFinite(s.value))
    .sort(
      (a, b) =>
        voltageRank(a.name) - voltageRank(b.name) ||
        natural.compare(a.name, b.name),
    );
}

/** Which core cluster a per-core voltage reading belongs to, from its name
 * ("P-Core #1" / "E-Core #2"); null for the CPU's own package rails.
 * @param {string} name
 * @returns {"p" | "e" | null} */
export function coreCluster(name) {
  const match = /^\s*([pe])[\s-]?core\b/i.exec(name);
  return match ? /** @type {"p" | "e"} */ (match[1].toLowerCase()) : null;
}

/** Mean of one core cluster's voltage readings, rounded to a millivolt, or
 * null when the cluster has none (a machine without P/E cores, or no
 * per-core voltage at all). Cores that report nothing are left out of the
 * mean, so a partial cluster still says something.
 * @template {{ kind: string, name: string, value: number }} S
 * @param {S[]} sensors
 * @param {"p" | "e"} cluster
 * @returns {number | null}
 */
export function coreVoltageMean(sensors, cluster) {
  const values = (sensors ?? [])
    .filter(
      (s) =>
        s.kind === "voltage" &&
        Number.isFinite(s.value) &&
        coreCluster(s.name) === cluster,
    )
    .map((s) => s.value);
  if (!values.length) return null;
  const mean = values.reduce((a, b) => a + b, 0) / values.length;
  return Math.round(mean * 1000) / 1000;
}

/** The four readings the mini window's voltage card can show: the board's
 * VCore rail, the CPU's own core reading, and the P/E cluster means. Each is
 * null when the machine reports nothing for it.
 * @param {{ kind: string, name: string, value: number }[]} sensors */
export function voltageCard(sensors) {
  const list = voltageReadings(sensors);
  /** @param {number} rank */
  const pick = (rank) => list.find((s) => voltageRank(s.name) === rank)?.value;
  return {
    vcore: pick(0) ?? null,
    cpuCore: pick(1) ?? null,
    p: coreVoltageMean(list, "p"),
    e: coreVoltageMean(list, "e"),
  };
}

/**
 * @typedef {"vcore" | "cpuCore" | "p" | "e"} VoltageRowKey
 */

/** Which explanation a row carries on hover, as the suffix of
 * `voltage.tip.<suffix>`. Only the two summary rails have one: a per-core row
 * ("P-Core #1", "E-Core #2") is a single reading, and the sentence that
 * explains the cluster mean would be wrong on it. Everything else (CPU
 * Termination and the like) has no explanation either.
 * @param {string} name
 * @returns {"vcore" | "cpuCore" | null} */
export function voltageTip(name) {
  const rank = voltageRank(name);
  if (rank === 0) return "vcore";
  if (rank === 1) return "cpuCore";
  return null;
}

/** The voltage rows the card shows for this machine: only the readings it has,
 * so a CPU without P/E cores gets a two-row card instead of empty labels. The
 * decision comes from the data (a "P-Core"/"E-Core" reading exists), never
 * from the vendor or model, so a hybrid AMD CPU works the same way.
 * @param {{ kind: string, name: string, value: number }[]} sensors
 * @returns {{ key: VoltageRowKey, value: number }[]} */
export function voltageCardRows(sensors) {
  const card = voltageCard(sensors);
  /** @type {{ key: VoltageRowKey, value: number | null }[]} */
  const rows = [
    { key: "vcore", value: card.vcore },
    { key: "cpuCore", value: card.cpuCore },
    { key: "p", value: card.p },
    { key: "e", value: card.e },
  ];
  return rows
    .filter((row) => row.value != null)
    .map((row) => ({ key: row.key, value: /** @type {number} */ (row.value) }));
}

/** Fan RPM sensors grouped by hardware (board first-seen order), names in
 * natural order. 0 RPM fans are kept: stopped or not connected.
 * @template {{ hardware: string, name: string, kind: string, value: number }} S
 * @param {S[]} sensors
 * @returns {{ hardware: string, fans: S[] }[]}
 */
export function fanGroups(sensors) {
  return groupByHardware((sensors ?? []).filter((s) => s.kind === "fan"))
    .map(({ hardware, sensors: fans }) => ({
      hardware,
      fans: [...fans].sort((a, b) => natural.compare(a.name, b.name)),
    }))
    .filter((g) => g.fans.length);
}

/** "1102 · 1349 RPM +2" for the spinning fans, or "" when none spin.
 * @param {{ kind: string, value: number }[]} sensors
 */
export function fanText(sensors, max = 3) {
  const spinning = fanGroups(/** @type {any[]} */ (sensors))
    .flatMap((g) => g.fans)
    .filter((f) => f.value > 0);
  if (!spinning.length) return "";
  const shown = spinning.slice(0, max).map((f) => Math.round(f.value));
  const more = spinning.length - shown.length;
  return `${shown.join(" · ")} RPM${more > 0 ? ` +${more}` : ""}`;
}

/** Sensors are sorted temperature, fan, duty, voltage within a hardware group.
 * @template {{ kind: string, name: string }} S
 * @param {S[]} list
 */
export function byKind(list) {
  const rank = { temperature: 0, fan: 1, control: 2, voltage: 3 };
  return [...list].sort(
    (a, b) =>
      (rank[/** @type {keyof typeof rank} */ (a.kind)] ?? 3) -
        (rank[/** @type {keyof typeof rank} */ (b.kind)] ?? 3) ||
      natural.compare(a.name, b.name),
  );
}

/** What the user has to do for fan/temperature readings, from the setup status.
 * "none": nothing to offer (not Windows / dev build / unsupported).
 * @param {import("./sensor-setup.js").Status | null | undefined} status
 * @returns {"none" | "missing-files" | "enable" | "repair" | "update" | "starting" | "ready"}
 */
export function setupState(status) {
  /** @type {Record<import("./sensor-setup.js").HelperKind, "none"|"missing-files"|"enable"|"repair"|"update"|"starting"|"ready">} */
  const states = {
    unsupported: "none",
    checking: "none",
    unavailable: "none",
    "missing-files": "missing-files",
    install: "enable",
    repair: "repair",
    retask: "repair",
    update: "update",
    current: "ready",
    stopped: "starting",
  };
  return states[helperView(status).kind];
}

/** The steps the elevated setup will take, shown before anything runs.
 * @param {{ pawnio_installed: boolean, installed: boolean, task: string }} status
 * @param {Translate} [t]
 */
export function setupSteps(status, t = tEn) {
  const steps = [];
  if (!status.pawnio_installed) steps.push(t("steps.pawnio"));
  steps.push(t(status.installed ? "steps.replace" : "steps.copy"));
  steps.push(t(status.task === "missing" ? "steps.task" : "steps.retask"));
  return steps;
}

/** Per-app network rows for the network detail: apps grouped by name (a
 * browser's processes add up), kept for `keepMs` after their last traffic so
 * the list doesn't jump, busiest first.
 * @param {Map<string, { name: string, rx: number, tx: number, seen: number }>} prev
 * @param {{ name: string, rx: number, tx: number }[]} apps current rates (B/s)
 * @param {number} now ms
 */
export function mergeNetApps(prev, apps, now, keepMs = 30000) {
  /** @type {Map<string, { name: string, rx: number, tx: number, seen: number }>} */
  const next = new Map();
  for (const [name, row] of prev)
    if (now - row.seen <= keepMs) next.set(name, { ...row, rx: 0, tx: 0 });
  for (const app of apps) {
    const row = next.get(app.name) ?? {
      name: app.name,
      rx: 0,
      tx: 0,
      seen: now,
    };
    row.rx += app.rx;
    row.tx += app.tx;
    if (app.rx + app.tx > 0) row.seen = now;
    next.set(app.name, row);
  }
  return next;
}

/** @param {Map<string, { name: string, rx: number, tx: number, seen: number }>} rows */
export function sortedNetRows(rows) {
  return [...rows.values()].sort(
    (a, b) => b.rx + b.tx - (a.rx + a.tx) || natural.compare(a.name, b.name),
  );
}
