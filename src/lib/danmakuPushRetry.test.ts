import { describe, expect, it } from 'vitest'
import { DANMAKU_PUSH_MAX_RETRIES, DANMAKU_PUSH_RETRY_BASE_MS, danmakuPushRetryDelay, shouldRetryDanmakuPush } from './danmakuPushRetry'
describe('danmaku push retry policy', () => {
  it('backs off linearly for bounded attempts and stops when exhausted', () => {
    expect(danmakuPushRetryDelay(1)).toBe(DANMAKU_PUSH_RETRY_BASE_MS)
    expect(danmakuPushRetryDelay(2)).toBe(DANMAKU_PUSH_RETRY_BASE_MS * 2)
    expect(danmakuPushRetryDelay(3)).toBe(DANMAKU_PUSH_RETRY_BASE_MS * 3)
    expect(danmakuPushRetryDelay(DANMAKU_PUSH_MAX_RETRIES + 1)).toBeNull()
    expect(danmakuPushRetryDelay(0)).toBeNull()
    expect(danmakuPushRetryDelay(-1)).toBeNull()
    expect(danmakuPushRetryDelay(1.5)).toBeNull()
    expect(danmakuPushRetryDelay(NaN)).toBeNull()
  })
  it('never retries a superseded request and stops after max retries', () => {
    expect(shouldRetryDanmakuPush(true, 1)).toBe(true)
    expect(shouldRetryDanmakuPush(true, 3)).toBe(true)
    expect(shouldRetryDanmakuPush(true, 4)).toBe(false)
    expect(shouldRetryDanmakuPush(false, 1)).toBe(false)
  })
})
