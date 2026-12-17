/** Aurora mini window geometry (360 × 652, header 53, footer 44, gutter 18).
 * companion.rs re-asserts MINI_HEIGHT and the 360 width; the dashboard test
 * re-asserts the block heights below. */
export const MINI = {
  width: 360,
  header: 53,
  footer: 44,
  gutter: 18,
  duo: 112,
  row: 46,
  net: 52,
  fan: 34,
  procHead: 24,
  procRow: 38,
  procRows: 4,
  gap: 10,
};

/** Header + body blocks + footer: the whole mini window column. */
export function miniCardsHeight(m = MINI) {
  const body =
    m.duo +
    3 * m.row +
    m.net +
    m.fan +
    m.procHead +
    m.procRows * m.procRow +
    4 * m.gap;
  return m.header + body + m.footer;
}

export function miniProcsHeight(m = MINI) {
  return m.procHead + m.procRows * m.procRow;
}

/** The window's logical height: the cards view plus a little slack for
 * DPI rounding of the client area. */
export const MINI_HEIGHT = 652;

export function miniStyle(m = MINI) {
  return Object.entries({ ...m, procs: miniProcsHeight(m) })
    .map(([k, v]) => `--mini-${k}:${v}px`)
    .join(";");
}

/**
 * @template T
 * @param {T[]} rows
 * @param {number} count
 * @returns {(T | null)[]}
 */
export function fixedRows(rows, count) {
  const list = (rows ?? []).slice(0, count);
  return [...list, ...Array(count - list.length).fill(null)];
}
