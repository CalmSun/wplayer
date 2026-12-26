/** Retry policy for pushing the generated danmaku ASS track into native mpv. */
export const DANMAKU_PUSH_MAX_RETRIES = 3
export const DANMAKU_PUSH_RETRY_BASE_MS = 300

/** Delay before the next retry after `failedAttempt` (1-based), or null when retries are exhausted. */
export function danmakuPushRetryDelay(failedAttempt: number): number | null {
  if (!Number.isInteger(failedAttempt) || failedAttempt < 1 || failedAttempt > DANMAKU_PUSH_MAX_RETRIES) return null
  return DANMAKU_PUSH_RETRY_BASE_MS * failedAttempt
}

/** True when another push is still the latest request and retries remain. */
export function shouldRetryDanmakuPush(stillLatest: boolean, failedAttempt: number): boolean {
  return stillLatest && danmakuPushRetryDelay(failedAttempt) !== null
}
