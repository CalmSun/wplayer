/** Bounds for the manual lyric timing offset (milliseconds). */
export const MAX_LYRIC_OFFSET_MS = 30_000
/** Clamp a requested lyric offset to ±30 s; non-finite values reset to 0. */
export function clampLyricOffset(ms: number): number {
  const n = Number(ms)
  if (!Number.isFinite(n)) return 0
  return Math.min(MAX_LYRIC_OFFSET_MS, Math.max(-MAX_LYRIC_OFFSET_MS, Math.round(n)))
}
/** Apply a relative shift to the current offset, staying within bounds. */
export function shiftLyricOffset(currentMs: number, deltaMs: number): number {
  const base = Number.isFinite(Number(currentMs)) ? Math.round(Number(currentMs)) : 0
  const delta = Number(deltaMs)
  if (!Number.isFinite(delta)) return clampLyricOffset(base)
  return clampLyricOffset(base + Math.round(delta))
}
/**
 * Lyric timeline position: the playback position shifted by the user's manual offset.
 * Both the embedded Now Playing view and the desktop-lyrics payload use this so they
 * highlight and reveal the same line. Invalid positions fall back to 0; the offset is clamped.
 */
export function lyricTimelineMs(positionMs: number, offsetMs: number): number {
  const pos = Number(positionMs)
  const base = Number.isFinite(pos) ? pos : 0
  return base + clampLyricOffset(offsetMs)
}
