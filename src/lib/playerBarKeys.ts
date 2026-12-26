/** Pure keyboard adjustments for PlayerBar sliders (audio timeline and volume). */
export const VOLUME_STEP = 0.05
/** Return the next clamped volume (0..1) for a key, or null when the key is not a volume adjustment. */
export function volumeForKey(key: string, current: number, shift = false): number | null {
  const base = Number.isFinite(current) ? Math.min(1, Math.max(0, current)) : 0
  const step = shift ? 0.01 : VOLUME_STEP
  let next: number | null = null
  if (key === 'ArrowRight' || key === 'ArrowUp') next = base + step
  else if (key === 'ArrowLeft' || key === 'ArrowDown') next = base - step
  else if (key === 'Home') next = 0
  else if (key === 'End') next = 1
  else if (key === 'PageUp') next = base + VOLUME_STEP * 2
  else if (key === 'PageDown') next = base - VOLUME_STEP * 2
  if (next === null) return null
  return Math.round(Math.min(1, Math.max(0, next)) * 100) / 100
}

/** Return the next position in ms for timeline keys, clamped to [0, duration]; null for unrelated keys. */
export function timelineSeekForKey(key: string, positionMs: number, durationMs: number, shift = false): number | null {
  const dur = Number.isFinite(durationMs) && durationMs > 0 ? durationMs : 0
  const pos = Number.isFinite(positionMs) ? Math.min(dur, Math.max(0, positionMs)) : 0
  if (key === 'Home') return 0
  if (key === 'End') return dur
  let delta: number | null = null
  if (key === 'ArrowLeft') delta = -(shift ? 1000 : 5000)
  else if (key === 'ArrowRight') delta = shift ? 1000 : 5000
  else if (key === 'PageDown') delta = -30000
  else if (key === 'PageUp') delta = 30000
  if (delta === null) return null
  return Math.round(Math.min(dur, Math.max(0, pos + delta)))
}
