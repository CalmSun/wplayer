import { describe, expect, it } from 'vitest'
import { scrubMsAt, scrubRatioAt, scrubTipPercent } from './videoScrub'

describe('video timeline drag scrubbing calculations', () => {
  it('maps the pointer into a clamped timeline ratio and rejects unusable geometry', () => {
    const bar = { left: 100, width: 800 }
    expect(scrubRatioAt(100, bar)).toBe(0)
    expect(scrubRatioAt(500, bar)).toBe(0.5)
    expect(scrubRatioAt(900, bar)).toBe(1)
    expect(scrubRatioAt(-50, bar)).toBe(0)
    expect(scrubRatioAt(2000, bar)).toBe(1)
    expect(scrubRatioAt(500, { left: 100, width: 0 })).toBeNull()
    expect(scrubRatioAt(500, { left: 100, width: -10 })).toBeNull()
    expect(scrubRatioAt(Number.NaN, bar)).toBeNull()
    expect(scrubRatioAt(500, { left: Number.POSITIVE_INFINITY, width: 800 })).toBeNull()
  })

  it('converts a ratio into a whole millisecond target without leaving the clip', () => {
    expect(scrubMsAt(0, 721_737)).toBe(0)
    expect(scrubMsAt(0.25, 721_737)).toBe(180_434)
    expect(scrubMsAt(1, 721_737)).toBe(721_737)
    expect(scrubMsAt(-0.5, 100_000)).toBe(0)
    expect(scrubMsAt(1.5, 100_000)).toBe(100_000)
    expect(scrubMsAt(Number.NaN, 100_000)).toBe(0)
    expect(scrubMsAt(0.5, 0)).toBeNull()
    expect(scrubMsAt(0.5, -100)).toBeNull()
    expect(scrubMsAt(0.5, Number.NaN)).toBeNull()
    expect(scrubMsAt(0.5, Number.POSITIVE_INFINITY)).toBeNull()
  })

  it('pins the preview time bubble inside the track edges while tracking interior positions', () => {
    expect(scrubTipPercent(0)).toBe(6)
    expect(scrubTipPercent(0.25)).toBe(25)
    expect(scrubTipPercent(0.5)).toBe(50)
    expect(scrubTipPercent(0.95)).toBe(94)
    expect(scrubTipPercent(1)).toBe(94)
    expect(scrubTipPercent(-1)).toBe(6)
    expect(scrubTipPercent(Number.NaN)).toBe(6)
    expect(scrubTipPercent(1, 10)).toBe(90)
    expect(scrubTipPercent(0.5, 60)).toBe(50)
  })
})
