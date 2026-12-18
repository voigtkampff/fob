// winperf: Aurora detail drawer domain. The drawer unifies the nine
// resource views behind one shell; the stats panels and older saved state
// still name the drives detail "disk", so normalizeDetailKind maps it.
export type DetailKind =
  | "cpu"
  | "gpu"
  | "memory"
  | "storage"
  | "network"
  | "temp"
  | "system"
  | "diskHealth"
  | "process";

export const DETAIL_KINDS: DetailKind[] = [
  "cpu",
  "gpu",
  "memory",
  "storage",
  "network",
  "temp",
  "system",
  "diskHealth",
  "process",
];

/** The seven resources the drawer footer jumps to directly. */
export const FOOTER_KINDS: DetailKind[] = [
  "cpu",
  "gpu",
  "memory",
  "storage",
  "network",
  "temp",
  "system",
];

const LEGACY: Record<string, DetailKind> = { disk: "storage" };

export function normalizeDetailKind(
  kind: string | null | undefined,
): DetailKind | null {
  if (!kind) return null;
  if (DETAIL_KINDS.includes(kind as DetailKind)) return kind as DetailKind;
  return LEGACY[kind] ?? null;
}

/** Drawer navigation history: a stack plus a cursor. Opening a detail
 * truncates anything after the cursor and pushes; back/forward move the
 * cursor; closing keeps the stack so the caller can reopen it. */
export type DrawerNav = { stack: DetailKind[]; index: number };

export function drawerOpen(nav: DrawerNav, kind: DetailKind): DrawerNav {
  const next = nav.stack.slice(0, nav.index + 1);
  next.push(kind);
  return { stack: next, index: next.length - 1 };
}
export function drawerBack(nav: DrawerNav): DrawerNav {
  return { stack: nav.stack, index: Math.max(0, nav.index - 1) };
}
export function drawerForward(nav: DrawerNav): DrawerNav {
  return {
    stack: nav.stack,
    index: Math.min(nav.stack.length - 1, nav.index + 1),
  };
}
export function drawerClose(nav: DrawerNav): DrawerNav {
  return { stack: nav.stack, index: -1 };
}
