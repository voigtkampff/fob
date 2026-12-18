/** Aurora mini window geometry (360 × 652, header 53, footer 44, gutter 18).
 * companion.rs re-asserts MINI_HEIGHT and the 360 width; the dashboard test
 * re-asserts the block heights below. */
export const MINI = {
  width: 360,
  header: 53,
  footer: 44,
  gutter: 18,
  /* zone heights include their own 14px air and hairline, so the body
     stacks them with zero extra gap and closes exactly at MINI_HEIGHT */
  duo: 121, // 13 + 16 + 4 + 34 + 4 + 36 + 13 + 1 hairline
  rows: 137, // 12 + 3×29 + 2×12 gaps + 12 + 1 hairline
  net: 74, // 12 + 2×28 + 6
  fan: 44, // 6 + 25 + 12 + 1 hairline
  procsPad: 20, // 12 + 8
  procHead: 26, // 20 + 6
  procRow: 32,
  procRows: 4,
  gap: 0,
};

/** Header + body zones + footer: the whole mini window column. */
export function miniCardsHeight(m = MINI) {
  const body =
    m.duo +
    m.rows +
    m.net +
    m.fan +
    m.procsPad +
    m.procHead +
    m.procRows * m.procRow +
    m.gap;
  return m.header + body + m.footer;
}

export function miniProcsHeight(m = MINI) {
  return m.procsPad + m.procHead + m.procRows * m.procRow;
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
