import assert from "node:assert/strict";
import test from "node:test";
import {
  buildProcessTree,
  paginateProcessTree,
  processIdentity,
  processRow,
  rowValue,
} from "../src/lib/utils/process-tree.js";

/**
 * Processes in one app share app_root_pid. The root process itself is a
 * member, so a single-process app has members.length === 1.
 */
function process(pid, options = {}) {
  const {
    start_time = pid,
    cpu_usage = 0,
    memory_usage = 0,
    app_root_pid = pid,
    gpu_memory = null,
    gpu_shared_memory = null,
    command = `process-${pid}`,
  } = options;
  return {
    pid,
    ppid: 0,
    start_time,
    name: `app-${app_root_pid}`,
    command,
    cpu_usage,
    memory_usage,
    app_root_pid,
    gpu_memory,
    gpu_shared_memory,
  };
}
const ids = (tree) => tree.rows.map((row) => row.process.pid);
const appKey = (process) => `app:${processIdentity(process)}`;

test("collapsed apps are one row each; single-process apps stay plain rows", () => {
  const processes = [
    process(1),
    process(2, { app_root_pid: 1 }),
    process(3, { app_root_pid: 1 }),
    process(4),
  ];
  const tree = buildProcessTree(processes, new Set());
  assert.deepEqual(ids(tree), [1, 4]);
  const group = tree.rows[0];
  assert.equal(group.summary !== null, true);
  assert.equal(group.childCount, 3);
  assert.equal(group.key, appKey(process(1)));
  // A lone app renders as a normal process row, not a summary row.
  assert.equal(tree.rows[1].summary, null);
  assert.equal(tree.rows[1].childCount, 0);
});

test("expanding an app reveals its members without changing the totals", () => {
  const processes = [
    process(1, { cpu_usage: 10, memory_usage: 100 }),
    process(2, { app_root_pid: 1, cpu_usage: 5, memory_usage: 50 }),
    process(4),
  ];
  const collapsed = buildProcessTree(processes, new Set());
  const expanded = buildProcessTree(processes, new Set([appKey(process(1))]));
  assert.deepEqual(ids(collapsed), [1, 4]);
  assert.deepEqual(ids(expanded), [1, 2, 4]);
  assert.deepEqual(
    expanded.rows.map((row) => row.depth),
    [0, 1, 0],
  );
  assert.deepEqual(
    expanded.rows[0].summary.values,
    collapsed.rows[0].summary.values,
  );
  assert.equal(expanded.rows[0].summary.values.memory_usage, 150);
  // Members are shown with their own readings, not the app totals.
  assert.equal(rowValue(expanded.rows[1], "memory_usage"), 50);
  assert.equal(rowValue(collapsed.rows[0], "memory_usage"), 150);
});

test("a root that left the snapshot does not swallow other members", () => {
  // app_root_pid pointing at an absent pid: each member stands alone.
  const processes = [
    process(7, { app_root_pid: 99 }),
    process(8, { app_root_pid: 99 }),
  ];
  const tree = buildProcessTree(processes, new Set());
  assert.deepEqual(ids(tree), [7, 8]);
  assert.equal(tree.rows[0].summary, null);
});

test("group rows sort by the totals they display, nulls last both ways", () => {
  const processes = [
    process(1, { cpu_usage: 1, memory_usage: 300 }),
    process(2, { app_root_pid: 1, cpu_usage: 2, memory_usage: 100 }),
    process(3, { cpu_usage: null, memory_usage: 200 }),
  ];
  // App 1 totals 400 (300 + 100); app 3 alone shows its own 200.
  const byMemory = { sortConfig: { field: "memory_usage", direction: "desc" } };
  assert.deepEqual(
    ids(buildProcessTree(processes, new Set(), null, byMemory)),
    [1, 3],
  );
  const ascending = { sortConfig: { field: "memory_usage", direction: "asc" } };
  assert.deepEqual(
    ids(buildProcessTree(processes, new Set(), null, ascending)),
    [3, 1],
  );
  const byCpu = { sortConfig: { field: "cpu_usage", direction: "desc" } };
  // App 3 has a member without a CPU reading: its total is unknown, sorted last.
  assert.deepEqual(
    ids(buildProcessTree(processes, new Set(), null, byCpu)),
    [1, 3],
  );
});

test("pinned apps stay on top regardless of the sort column", () => {
  const processes = [
    process(1, { cpu_usage: 90, command: "browser" }),
    process(2, { cpu_usage: 5, memory_usage: 900 }),
  ];
  const options = {
    sortConfig: { field: "cpu_usage", direction: "desc" },
    pinnedProcesses: new Set(["process-2"]),
  };
  assert.deepEqual(
    ids(buildProcessTree(processes, new Set(), null, options)),
    [2, 1],
  );
});

test("search keeps matching apps expanded and totals include hidden members", () => {
  const processes = [
    process(1, { cpu_usage: 10, memory_usage: 100 }),
    process(2, { app_root_pid: 1, cpu_usage: 5, memory_usage: 50 }),
    process(3, { app_root_pid: 1, cpu_usage: 1, memory_usage: 25 }),
    process(4, { cpu_usage: 99 }),
  ];
  const tree = buildProcessTree(processes, new Set(), new Set([2]));
  assert.equal(tree.rootCount, 1);
  assert.deepEqual(ids(tree), [1, 2]);
  assert.equal(tree.rows[0].expanded, true);
  // The hidden members 1 and 3 still count towards the app total.
  assert.equal(tree.rows[0].summary.values.memory_usage, 175);
  assert.equal(tree.rows[0].childCount, 3);
});

test("partial readings sum as a marked subtotal; all-missing stays unknown", () => {
  const processes = [
    process(1, { gpu_memory: 100, gpu_shared_memory: 0 }),
    process(2, { app_root_pid: 1, gpu_memory: null, gpu_shared_memory: 40 }),
    process(3, { app_root_pid: 1, gpu_memory: 200, gpu_shared_memory: 60 }),
  ];
  const tree = buildProcessTree(processes, new Set());
  const summary = tree.rows[0].summary;
  assert.equal(summary.values.gpu_memory, 300);
  assert.equal(summary.values.gpu_shared_memory, 100);
  assert.ok(summary.partial.has("gpu_memory"));
  assert.ok(!summary.partial.has("gpu_shared_memory"));
  const missing = buildProcessTree(
    [
      process(1, { cpu_usage: null, gpu_memory: null }),
      process(2, { app_root_pid: 1, cpu_usage: 3, gpu_memory: null }),
    ],
    new Set(),
  );
  const total = missing.rows[0].summary;
  // CPU keeps the all-members rule: one missing reading voids the total.
  assert.equal(total.values.cpu_usage, null);
  assert.equal(total.values.gpu_memory, null);
  assert.ok(!total.partial.has("gpu_memory"));
});

test("zero readings are summed as real zeros, not treated as missing", () => {
  const processes = [
    process(1, { gpu_memory: 0, gpu_shared_memory: 0 }),
    process(2, { app_root_pid: 1, gpu_memory: 0, gpu_shared_memory: 0 }),
  ];
  const tree = buildProcessTree(processes, new Set());
  const summary = tree.rows[0].summary;
  assert.equal(summary.values.gpu_memory, 0);
  assert.equal(summary.values.gpu_shared_memory, 0);
  assert.equal(summary.partial.size, 0);
});

test("app rows show their own values for columns that are never summed", () => {
  const processes = [
    process(1, { gpu_shared_memory: 7 }),
    process(2, { app_root_pid: 1, gpu_shared_memory: 8 }),
  ];
  const tree = buildProcessTree(processes, new Set());
  const group = tree.rows[0];
  // gpu_usage is not an aggregated resource: the group row shows the root's
  // own reading (null here), not a fabricated total.
  assert.equal(rowValue(group, "gpu_usage"), group.process.gpu_usage);
  assert.ok(!("gpu_usage" in group.summary.values));
  assert.equal(rowValue(group, "gpu_shared_memory"), 15);
});

test("pagination never splits an app and clamps disappearing pages", () => {
  const processes = [process(1), process(2, { app_root_pid: 1 }), process(3)];
  const tree = buildProcessTree(processes, new Set([appKey(process(1))]));
  assert.deepEqual(ids(paginateProcessTree(tree, 1, 1)), [1, 2]);
  const last = paginateProcessTree(tree, 99, 1);
  assert.deepEqual(ids(last), [3]);
  assert.equal(last.currentPage, 2);
  assert.equal(
    paginateProcessTree({ rows: [], rootCount: 0 }, 3, 15).totalPages,
    1,
  );
});

test("large snapshots group without recursion and keep every process once", () => {
  const processes = Array.from({ length: 12000 }, (_, i) =>
    process(i + 1, { app_root_pid: 1 }),
  );
  const tree = buildProcessTree(processes, new Set([appKey(process(1))]));
  assert.equal(tree.rootCount, 1);
  // Group row plus every member except the root it already represents.
  assert.equal(tree.rows.length, processes.length);
  assert.equal(new Set(ids(tree)).size, processes.length);
  assert.equal(tree.rows.at(-1).depth, 1);
});

test("flat rows built by processRow carry no summary", () => {
  const row = processRow(process(1));
  assert.equal(row.summary, null);
  assert.equal(row.key, processIdentity(process(1)));
  assert.equal(rowValue(row, "memory_usage"), 0);
});
