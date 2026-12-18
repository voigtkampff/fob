/** 显存读数：仅 dedicated 且分母有效时返回比例，否则 null（保留行高显示 —）。
 * 移植自交付包 integration/vram.mjs。 */
/**
 * @param {import("$lib/types").GpuDevice | null | undefined} device
 */
export function vram(device) {
  if (device?.memory_kind !== "dedicated") return null;
  const used = device.memory_used;
  const total = device.memory_total;
  if (used == null || total == null) return null;
  if (
    !Number.isFinite(used) ||
    used < 0 ||
    !Number.isFinite(total) ||
    total <= 0
  )
    return null;
  return { used, total, percent: Math.min(100, (used / total) * 100) };
}
