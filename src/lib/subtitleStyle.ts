/** mpv accepts sub-font-size in a bounded range; sanitise persisted or external values before passing them on. */
export const DEFAULT_SUB_FONT_SIZE = 55
export const MIN_SUB_FONT_SIZE = 20
export const MAX_SUB_FONT_SIZE = 120
export function normalizeSubFontSize(raw: unknown): number | null {
  if (raw === null || raw === undefined || raw === '') return null
  const n = Number(raw)
  if (!Number.isFinite(n)) return null
  return Math.min(MAX_SUB_FONT_SIZE, Math.max(MIN_SUB_FONT_SIZE, Math.round(n)))
}

/** Subtitle visibility preference shared by the native toggle and per-video setup; anything but an explicit '0' means visible. */
export function readSubVisible(raw: unknown): boolean { return raw !== '0' }
