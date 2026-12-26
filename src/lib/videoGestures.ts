export type GestureZone = 'left' | 'center' | 'right'

export interface SeekGestureResult { seekSeconds: number; previewMs: number; side: 'left' | 'right' | null }

/** Horizontal screen thirds for touch/pointer gestures on the video surface. */
export function gestureZone(ratioX: number): GestureZone {
  if (!Number.isFinite(ratioX)) return 'center'
  if (ratioX < 1 / 3) return 'left'
  if (ratioX > 2 / 3) return 'right'
  return 'center'
}

/** Seconds seeked by a horizontal swipe (100px ≈ 10s, capped at ±90s). */
export function swipeSeekSeconds(deltaX: number): number {
  if (!Number.isFinite(deltaX)) return 0
  const capped = Math.max(-900, Math.min(900, deltaX))
  return Math.sign(capped) * Math.round(Math.abs(capped) / 10)
}

/** Seconds seeked by a double-tap on the left/right third; center double-tap is reserved for fullscreen. */
export function doubleTapSeekSeconds(zone: GestureZone): number {
  if (zone === 'left') return -10
  if (zone === 'right') return 10
  return 0
}

/** Volume delta from a vertical swipe: up increases, down decreases (full stage height ≈ ±0.5). */
export function swipeVolumeDelta(deltaY: number, stageHeight: number): number {
  if (!(stageHeight > 0)) return 0
  const capped = Math.max(-stageHeight, Math.min(stageHeight, deltaY))
  return Math.round((-capped / stageHeight) * 50) / 100
}

/** Compute the preview target while a horizontal swipe is in progress. */
export function previewSeekMs(baseMs: number, deltaX: number, durationMs: number): number {
  const base = Number.isFinite(baseMs) ? Math.max(0, baseMs) : 0
  const target = base + swipeSeekSeconds(deltaX) * 1000
  return Math.max(0, Math.min(Number.isFinite(durationMs) ? Math.max(0, durationMs) : 0, target))
}

/** Format a gesture HUD value (e.g. `+10s`, `-10s`, `65%`). */
export function formatSeekHud(seconds: number): string { return Number.isFinite(seconds) ? (seconds >= 0 ? '+' : '') + seconds + 's' : '0s' }
