import { describe, expect, it } from 'vitest'
import { formatCount, formatTimeAgo } from './commentFormat'
describe('comment formatting helpers', () => {
  it('formats relative times without negative or invalid values', () => {
    const now = Date.UTC(2026, 11, 24, 12, 0, 0)
    expect(formatTimeAgo(0, now)).toBe('')
    expect(formatTimeAgo(NaN, now)).toBe('')
    expect(formatTimeAgo(now + 60000, now)).toBe('刚刚')
    expect(formatTimeAgo(now - 30_000, now)).toBe('刚刚')
    expect(formatTimeAgo(now - 5 * 60_000, now)).toBe('5 分钟前')
    expect(formatTimeAgo(now - 3 * 3_600_000, now)).toBe('3 小时前')
    expect(formatTimeAgo(now - 10 * 86_400_000, now)).toBe('10 天前')
    expect(formatTimeAgo(now - 90 * 86_400_000, now)).toContain('2026')
  })
  it('shortens counts at ten thousand', () => {
    expect(formatCount(0)).toBe('0')
    expect(formatCount(9999)).toBe('9999')
    expect(formatCount(10000)).toBe('1.0万')
    expect(formatCount(24210)).toBe('2.4万')
    expect(formatCount(9999)).toBe('9999')
    expect(formatCount(9950)).toBe('9950')
    expect(formatCount(10999)).toBe('1.0万')
    expect(formatCount(NaN)).toBe('0')
    expect(formatCount(-5)).toBe('0')
  })
})

describe('comment time formatting with non-finite clock', () => {
  it('returns empty rather than a bogus relative time when the reference clock is invalid', () => {
    expect(formatTimeAgo(1_700_000_000_000, NaN)).toBe('')
    expect(formatTimeAgo(1_700_000_000_000, Infinity)).toBe('')
    expect(formatTimeAgo(1_700_000_000_000, 1_700_000_060_000)).toBe('1 分钟前')
  })
})
