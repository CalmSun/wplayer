import { describe, expect, it } from 'vitest'
import { audioStatusMatchesPendingSeek } from './audioSeekTarget'

describe('pending native audio seek target acknowledgement', () => {
  it('honours the inclusive target tolerance boundary (within 1500 ms, outside 1500 ms)', () => {
    expect(audioStatusMatchesPendingSeek(45000, 45000)).toBe(true)
    expect(audioStatusMatchesPendingSeek(43499, 45000)).toBe(false)
    expect(audioStatusMatchesPendingSeek(43500, 45000)).toBe(true)
    expect(audioStatusMatchesPendingSeek(43501, 45000)).toBe(true)
    expect(audioStatusMatchesPendingSeek(46499, 45000)).toBe(true)
    expect(audioStatusMatchesPendingSeek(46500, 45000)).toBe(true)
    expect(audioStatusMatchesPendingSeek(46501, 45000)).toBe(false)
  })
  it('keeps a still-advancing pre-seek position pending even though it moved forward', () => {
    expect(audioStatusMatchesPendingSeek(640, 45000)).toBe(false)
    expect(audioStatusMatchesPendingSeek(45000 - 1499, 45000)).toBe(true)
    expect(audioStatusMatchesPendingSeek(1000, 3000)).toBe(false)
  })
  it('rejects unavailable positions and custom tolerances stay clamped to non-negative finite values', () => {
    expect(audioStatusMatchesPendingSeek(Number.NaN, 45000)).toBe(false)
    expect(audioStatusMatchesPendingSeek(45000, Number.POSITIVE_INFINITY)).toBe(false)
    expect(audioStatusMatchesPendingSeek(45000, 45000, Number.NaN)).toBe(false)
    expect(audioStatusMatchesPendingSeek(45000, 45000, -1)).toBe(false)
    expect(audioStatusMatchesPendingSeek(45500, 45000, 500)).toBe(true)
  })
})
