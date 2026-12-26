/** Allowed playback-rate range for video (mpv and DOM fallback share these bounds). */
export const MIN_VIDEO_RATE = 0.25
export const MAX_VIDEO_RATE = 4
export const VIDEO_RATE_STORAGE_KEY = 'wplayer.videoRate'
/** Normalise a stored or requested playback rate into [0.25, 4]; invalid values fall back to 1x. */
export function clampVideoRate(rate: unknown): number {
  const n = Number(rate)
  if (!Number.isFinite(n) || n <= 0) return 1
  return Math.min(MAX_VIDEO_RATE, Math.max(MIN_VIDEO_RATE, Math.round(n * 100) / 100))
}
/** Read the saved video rate with the same bounds used by the native engine, so UI and playback agree after restart. */
export function readPersistedVideoRate(storage?: Pick<Storage, 'getItem'>): number {
  try { return clampVideoRate((storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined))?.getItem(VIDEO_RATE_STORAGE_KEY) ?? '1') } catch { return 1 }
}
