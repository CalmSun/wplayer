/** Keyboard policy for the video stage progress slider (role=slider). Pure and clamped. */
export function videoProgressKeyTarget(key: string, positionMs: number, durationMs: number, shift = false): number | null {
  const dur = Number.isFinite(durationMs) && durationMs > 0 ? durationMs : 0
  if (dur <= 0) return null
  const pos = Number.isFinite(positionMs) ? Math.min(dur, Math.max(0, positionMs)) : 0
  if (key === 'Home') return 0
  if (key === 'End') return Math.round(dur)
  let delta: number | null = null
  if (key === 'ArrowLeft' || key === 'ArrowDown') delta = shift ? -1000 : -5000
  else if (key === 'ArrowRight' || key === 'ArrowUp') delta = shift ? 1000 : 5000
  else if (key === 'PageDown') delta = -30000
  else if (key === 'PageUp') delta = 30000
  if (delta === null) return null
  return Math.round(Math.min(dur, Math.max(0, pos + delta)))
}
