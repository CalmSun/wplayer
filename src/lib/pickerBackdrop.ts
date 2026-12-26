/** Grace period that keeps the opening double-click from dismissing or activating the dialog it just opened. */
export const PICKER_BACKDROP_GRACE_MS = 500

/** Decide whether an outside-pointer dismissal happened after the opening gesture. Pure for unit tests. */
export function backdropDismissAllowed(openedAt: number, now: number): boolean {
  if (!Number.isFinite(openedAt) || !Number.isFinite(now)) return false
  const elapsed = now - openedAt
  return elapsed >= PICKER_BACKDROP_GRACE_MS
}

/** True for the repeated mouse events of a double-click that opened a dialog within the grace period. */
export function isOpeningRepeatedClick(detail: number, openedAt: number, now: number): boolean {
  if (!Number.isFinite(openedAt) || !Number.isFinite(now) || !Number.isFinite(detail)) return false
  return detail >= 2 && !backdropDismissAllowed(openedAt, now)
}
