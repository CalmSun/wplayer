/** Bounded wait for a queued native audio seek to become visible in engine status reports. */
export const AUDIO_SEEK_SETTLE_MS = 1800

/**
 * Native audio status acknowledges a queued seek only once its reported position is near the
 * requested target. A still-advancing pre-seek position must not clear the pending target guard.
 */
export function audioStatusMatchesPendingSeek(positionMs: number, targetMs: number, toleranceMs = 1500): boolean {
  return Number.isFinite(positionMs) && Number.isFinite(targetMs) && Number.isFinite(toleranceMs) && toleranceMs >= 0 && Math.abs(positionMs - targetMs) <= toleranceMs
}
