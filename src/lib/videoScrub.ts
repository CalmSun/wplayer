/** Pure geometry for press-drag-release scrubbing on the video timeline (no DOM or store access). */

/** Ratio under the pointer, clamped to the bar. Null when the pointer or bar geometry is unusable. */
export function scrubRatioAt(clientX: number, rect: { left: number; width: number }): number | null {
  if (!Number.isFinite(clientX) || !Number.isFinite(rect.left) || !Number.isFinite(rect.width) || rect.width <= 0) return null
  return Math.max(0, Math.min(1, (clientX - rect.left) / rect.width))
}

/** Preview/commit position for a drag ratio; null when the clip has no seekable duration. */
export function scrubMsAt(ratio: number, durationMs: number): number | null {
  if (!Number.isFinite(durationMs) || durationMs <= 0) return null
  const r = Number.isFinite(ratio) ? Math.max(0, Math.min(1, ratio)) : 0
  return Math.round(r * durationMs)
}

/** Keep the floating time bubble inside the bar when the pointer is dragged beyond an end (default 6% inset). */
export function scrubTipPercent(ratio: number, edge = 6): number {
  const e = Number.isFinite(edge) ? Math.max(0, Math.min(50, edge)) : 6
  const r = Number.isFinite(ratio) ? Math.max(0, Math.min(1, ratio)) : 0
  return Math.max(e, Math.min(100 - e, r * 100))
}
