/** @typedef {import('../types').Process} Process */
/** @typedef {import('../types').ProcessTreeRow} ProcessTreeRow */

/** @param {Process} process */
export function processIdentity(process) {
  return `${process.pid}:${process.start_time}`;
}

/** @param {Process} process @param {number} [depth] @param {number} [rootIndex]
 * @returns {ProcessTreeRow} */
export function processRow(process, depth = 0, rootIndex = 0) {
  return {
    process,
    depth,
    key: processIdentity(process),
    childCount: 0,
    expanded: false,
    rootIndex,
    summary: null,
  };
}

/** @param {ProcessTreeRow} row @param {keyof Process} field */
export function rowValue(row, field) {
  if (!row.summary || field === "name") return row.process[field];
  // Aggregated columns show the app total; everything else shows the root
  // process's own value (GPU % and identity columns are never summed).
  return field in row.summary.values
    ? row.summary.values[field]
    : row.process[field];
}

/** @param {Process[]} members @returns {NonNullable<ProcessTreeRow["summary"]>} */
function summarize(members) {
  /** @type {NonNullable<ProcessTreeRow["summary"]>} */
  const summary = { values: {}, partial: new Set() };
  const fields = /** @type {const} */ ([
    "cpu_usage",
    "memory_usage",
    "virtual_memory",
    "gpu_memory",
    "gpu_shared_memory",
    "disk_read",
    "disk_write",
  ]);
  for (const field of fields) {
    let sum = 0;
    let count = 0;
    for (const member of members) {
      const value = member[field];
      if (value == null || !Number.isFinite(value)) continue;
      count++;
      sum += value;
    }
    if (count > 0 && count < members.length) summary.partial.add(field);
    // CPU is an interval total. Preserve its existing all-members coverage rule.
    summary.values[field] =
      count === 0 || (field === "cpu_usage" && count < members.length)
        ? null
        : sum;
  }
  return summary;
}

/**
 * @param {Process[]} sortedProcesses sorted by the displayed individual process column
 * @param {Set<string>} expanded
 * @param {Set<number> | null} matchingPids null means no active search/filter
 * @param {{sortConfig?: import('../types').SortConfig, pinnedProcesses?: Set<string>}} options
 * @returns {{rows: ProcessTreeRow[], rootCount: number}}
 */
export function buildProcessTree(
  sortedProcesses,
  expanded,
  matchingPids = null,
  options = {},
) {
  const byPid = new Map(
    sortedProcesses.map((process) => [process.pid, process]),
  );
  /** @type {Map<Process, Process[]>} */
  const apps = new Map();
  for (const process of byPid.values()) {
    const root = byPid.get(process.app_root_pid) ?? process;
    const members = apps.get(root) ?? [];
    members.push(process);
    apps.set(root, members);
  }
  const groups = [];
  for (const [root, members] of apps) {
    const shown =
      matchingPids === null
        ? members
        : members.filter((member) => matchingPids.has(member.pid));
    if (!shown.length) continue;
    const row = processRow(root);
    if (members.length > 1) {
      row.key = "app:" + row.key;
      row.summary = summarize(members);
      row.childCount = members.length;
      row.expanded = matchingPids !== null || expanded.has(row.key);
    }
    groups.push({
      root,
      row,
      shown,
      pinned: members.some((p) => options.pinnedProcesses?.has(p.command)),
    });
  }

  groups.sort((a, b) => {
    if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
    if (!options.sortConfig) return 0;
    const { field, direction } = options.sortConfig;
    const left = rowValue(a.row, field);
    const right = rowValue(b.row, field);
    if (left == null || right == null)
      return left == null ? (right == null ? 0 : 1) : -1;
    const difference =
      typeof left === "string"
        ? left.localeCompare(String(right))
        : Number(left) - Number(right);
    return direction === "asc" ? difference : -difference;
  });
  const rows = [];
  for (const [rootIndex, { root, row, shown }] of groups.entries()) {
    row.rootIndex = rootIndex;
    rows.push(row);
    if (row.expanded) {
      // The group row already is the root process; members list the rest.
      for (const member of shown)
        if (member.pid !== root.pid)
          rows.push(processRow(member, 1, rootIndex));
    }
  }
  return { rows, rootCount: groups.length };
}

/**
 * @param {{rows: ProcessTreeRow[], rootCount: number}} tree
 * @param {number} page
 * @param {number} perPage
 */
export function paginateProcessTree(tree, page, perPage) {
  const size =
    Number.isFinite(perPage) && perPage > 0
      ? Math.max(1, Math.floor(perPage))
      : 15;
  const totalPages = Math.max(1, Math.ceil(tree.rootCount / size));
  const currentPage = Math.max(
    1,
    Math.min(totalPages, Number.isFinite(page) ? Math.floor(page) : 1),
  );
  const start = (currentPage - 1) * size;
  return {
    rows: tree.rows.filter(
      (row) => row.rootIndex >= start && row.rootIndex < start + size,
    ),
    totalPages,
    currentPage,
  };
}
