/**
 * @template T
 * @param {T[]} items
 * @param {(item: T) => number} value
 * @param {{ x: number, y: number, w: number, h: number }} rect
 * @param {{ last?: (item: T) => boolean }} [options]
 * @returns {{ item: T, x: number, y: number, w: number, h: number }[]}
 */
export function squarify(items, value, rect, { last = () => false } = {}) {
  const sized = items
    .map((item) => ({ item, v: value(item), end: last(item) ? 1 : 0 }))
    .filter((n) => Number.isFinite(n.v) && n.v > 0)
    .sort((a, b) => a.end - b.end || b.v - a.v);
  const total = sized.reduce((sum, n) => sum + n.v, 0);
  if (!total || rect.w <= 0 || rect.h <= 0) return [];
  const scale = (rect.w * rect.h) / total;
  const nodes = sized.map((n) => ({ item: n.item, area: n.v * scale }));
  /** @type {{ item: T, x: number, y: number, w: number, h: number }[]} */
  const out = [];
  let { x, y, w, h } = rect;
  const worst = (
    /** @type {typeof nodes} */ row,
    /** @type {number} */ side,
  ) => {
    const s = row.reduce((sum, n) => sum + n.area, 0);
    const max = Math.max(...row.map((n) => n.area));
    const min = Math.min(...row.map((n) => n.area));
    return Math.max(
      (side * side * max) / (s * s),
      (s * s) / (side * side * min),
    );
  };
  const place = (/** @type {typeof nodes} */ row, last = false) => {
    const s = row.reduce((sum, n) => sum + n.area, 0);
    if (w >= h) {
      const t = last ? w : s / h;
      let cy = y;
      row.forEach((n, i) => {
        const nh = i === row.length - 1 ? y + h - cy : n.area / t;
        out.push({ item: n.item, x, y: cy, w: t, h: nh });
        cy += nh;
      });
      x += t;
      w -= t;
    } else {
      const t = last ? h : s / w;
      let cx = x;
      row.forEach((n, i) => {
        const nw = i === row.length - 1 ? x + w - cx : n.area / t;
        out.push({ item: n.item, x: cx, y, w: nw, h: t });
        cx += nw;
      });
      y += t;
      h -= t;
    }
  };
  /** @type {typeof nodes} */
  let row = [];
  for (let i = 0; i < nodes.length; ) {
    const side = Math.min(w, h);
    const candidate = [...row, nodes[i]];
    if (!row.length || worst(candidate, side) <= worst(row, side)) {
      row = candidate;
      i++;
    } else {
      place(row);
      row = [];
    }
  }
  if (row.length) place(row, true);
  return out;
}

/**
 * @typedef {{ n: string, s: number, f: number, d?: boolean, c?: SpaceNode[],
 *   o?: number, oc?: number, x?: boolean }} SpaceNode
 * @typedef {{ node: SpaceNode | null, size: number, count: number,
 *   merged?: SpaceNode[] }} Block
 */

export const MIN_TILE_AREA = 600;

/**
 * @param {SpaceNode} folder
 * @param {{ area: number, minArea?: number, maxItems?: number }} options
 * @returns {Block[]}
 */
export function blocks(
  folder,
  { area, minArea = MIN_TILE_AREA, maxItems = 60 },
) {
  const kids = [...(folder.c ?? [])].sort((a, b) => b.s - a.s);
  /** @type {Block[]} */
  const out = [];
  /** @type {SpaceNode[]} */
  const merged = [];
  let rest = folder.o ?? 0;
  for (const kid of kids) {
    if (
      out.length < maxItems &&
      folder.s > 0 &&
      (kid.s / folder.s) * area >= minArea
    )
      out.push({ node: kid, size: kid.s, count: 1 });
    else {
      rest += kid.s;
      merged.push(kid);
    }
  }
  if (rest > 0)
    out.push({
      node: null,
      size: rest,
      count: (folder.oc ?? 0) + merged.length,
      merged,
    });
  return out;
}

/**
 * Readability-guarded squarify: lays out a folder's kids, then folds the
 * smallest offending block into the “other” rest block until every drawn
 * block clears minW/minH/maxAspect — never at the cost of the two largest
 * kids, and never losing bytes (the rest block keeps the folded mass, so
 * clicking it still drills into everything).
 * @param {SpaceNode} folder
 * @param {{ x: number, y: number, w: number, h: number }} rect
 * @param {{ minW?: number, minH?: number, maxAspect?: number,
 *   maxItems?: number, keep?: number }} [opts]
 * @returns {{ item: { node: SpaceNode | null, size: number, count: number,
 *   merged?: SpaceNode[] }, x: number, y: number, w: number, h: number }[]}
 */
export function readableLayout(folder, rect, opts = {}) {
  const {
    minW = 84,
    minH = 58,
    maxAspect = 5.5,
    maxItems = 18,
    keep = 2,
  } = opts;
  /** @type {SpaceNode[]} */
  let pool = [...(folder.c ?? [])]
    .filter((k) => k.s > 0)
    .sort((a, b) => b.s - a.s);
  let restSize = folder.o ?? 0;
  let restCount = folder.oc ?? 0;
  /** @type {SpaceNode[]} */
  const merged = [];
  while (pool.length > maxItems) {
    const tail = pool.pop();
    if (!tail) break;
    restSize += tail.s;
    restCount += 1;
    merged.push(tail);
  }
  /** @typedef {{ item: { node: SpaceNode | null, size: number },
   * x: number, y: number, w: number, h: number }} Laid */
  /** @param {Laid} r */
  const offending = (r) =>
    r.item.node != null &&
    (r.w < minW ||
      r.h < minH ||
      Math.max(r.w, r.h) / Math.min(Math.max(r.w, 0.001), r.h) > maxAspect);
  /** @type {Laid[]} */
  let laid = [];
  const iters = pool.length + 2;
  for (let guard = 0; guard <= iters; guard++) {
    /** @type {{ node: SpaceNode | null, size: number }[]} */
    const candidates = pool.map((p) => ({ node: p, size: p.s }));
    if (restSize > 0) candidates.push({ node: null, size: restSize });
    laid = squarify(candidates, (b) => b.size, rect, {
      last: (b) => b.node == null,
    });
    const bad = laid.filter(offending);
    if (!bad.length || pool.length <= keep) break;
    bad.sort((a, b) => a.item.size - b.item.size);
    const victim = bad[0].item.node;
    if (!victim) break;
    pool = pool.filter((p) => p !== victim);
    restSize += victim.s;
    restCount += 1;
    merged.push(victim);
  }
  return laid.map((r) => ({
    item:
      r.item.node == null
        ? { node: null, size: r.item.size, count: restCount, merged }
        : { node: r.item.node, size: r.item.size, count: 1 },
    x: r.x,
    y: r.y,
    w: r.w,
    h: r.h,
  }));
}

/**
 * @param {SpaceNode} root @param {string[]} path */
export function folderAt(root, path) {
  let node = root;
  for (const name of path) {
    const next = node.c?.find((c) => c.n === name && c.d);
    if (!next) return null;
    node = next;
  }
  return node;
}

/**
 * @param {string} root
 * @param {string[]} names @param {string} sep */
export function joinPath(root, names, sep) {
  if (!names.length) return root;
  return (root.endsWith(sep) ? root : root + sep) + names.join(sep);
}

const TYPES = /** @type {const} */ ({
  video: "mp4 mkv avi mov wmv webm m4v flv ts mpg",
  media:
    "jpg jpeg png gif webp heic bmp tif tiff raw psd mp3 flac wav aac ogg m4a",
  archive:
    "zip 7z rar tar gz tgz xz bz2 zst iso img vhd vhdx vmdk wim esd cab msi",
  program: "exe dll sys pak bin dat db sqlite node so dylib lib obj pdb jar",
  document:
    "pdf doc docx xls xlsx ppt pptx txt md csv json xml js ts rs py c h cpp log",
});
/** @type {Map<string, keyof typeof TYPES>} */
const BY_EXTENSION = new Map(
  Object.entries(TYPES).flatMap(([kind, list]) =>
    list
      .split(" ")
      .map((ext) => [ext, /** @type {keyof typeof TYPES} */ (kind)]),
  ),
);
/** @param {string} name */
export function fileKind(name) {
  const dot = name.lastIndexOf(".");
  if (dot <= 0) return "other";
  return BY_EXTENSION.get(name.slice(dot + 1).toLowerCase()) ?? "other";
}

export const KIND_TONE = {
  video: "var(--status-stopped)",
  media: "var(--chart-2)",
  archive: "var(--chart-3)",
  program: "var(--chart-4)",
  document: "var(--chart-5)",
  other: "var(--chart-1)",
};
/**
 * @param {keyof typeof KIND_TONE | "folder" | "rest"} kind
 * @param {1 | 2} [depth] */
export function tileColor(kind, depth = 1) {
  if (kind === "folder")
    return `color-mix(in oklab, var(--foreground) ${depth === 1 ? 6 : 16}%, var(--card))`;
  if (kind === "rest")
    return "repeating-linear-gradient(135deg, color-mix(in oklab, var(--muted-foreground) 18%, var(--card)) 0 6px, color-mix(in oklab, var(--muted-foreground) 28%, var(--card)) 6px 12px)";
  return `color-mix(in oklab, ${KIND_TONE[kind]} ${kind === "other" ? 34 : 45}%, var(--card))`;
}
