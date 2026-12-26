import { describe, expect, it } from 'vitest'
import { doubleTapSeekSeconds, formatSeekHud, gestureZone, previewSeekMs, swipeSeekSeconds, swipeVolumeDelta } from './videoGestures'
describe('video stage gestures', () => {
  it('maps horizontal position to left, center and right zones', () => {
    expect(gestureZone(0.1)).toBe('left')
    expect(gestureZone(0.5)).toBe('center')
    expect(gestureZone(0.9)).toBe('right')
    expect(gestureZone(1 / 3)).toBe('center')
  })
  it('converts horizontal swipe distance into seconds and double-tap zones into ±10s', () => {
    expect(swipeSeekSeconds(100)).toBe(10)
    expect(swipeSeekSeconds(-55)).toBe(-6)
    expect(swipeSeekSeconds(5000)).toBe(90)
    expect(doubleTapSeekSeconds('left')).toBe(-10)
    expect(doubleTapSeekSeconds('right')).toBe(10)
    expect(doubleTapSeekSeconds('center')).toBe(0)
  })
  it('converts vertical swipe into volume delta and clamps preview seek to the video bounds', () => {
    expect(swipeVolumeDelta(-400, 800)).toBe(0.25)
    expect(swipeVolumeDelta(400, 800)).toBe(-0.25)
    expect(swipeVolumeDelta(10, 0)).toBe(0)
    expect(previewSeekMs(5_000, 100, 60_000)).toBe(15_000)
    expect(previewSeekMs(5_000, -500, 60_000)).toBe(0)
    expect(previewSeekMs(59_000, 500, 60_000)).toBe(60_000)
    expect(formatSeekHud(10)).toBe('+10s')
    expect(formatSeekHud(-10)).toBe('-10s')
  })
})

describe('non-finite gesture telemetry', () => {
  it('falls back to neutral zones, zero seeks and bounded previews on NaN/Infinity', () => {
    expect(gestureZone(NaN)).toBe('center')
    expect(gestureZone(Infinity)).toBe('center')
    expect(swipeSeekSeconds(NaN)).toBe(0)
    expect(swipeSeekSeconds(Infinity)).toBe(0)
    expect(previewSeekMs(NaN, 100, 60_000)).toBe(10_000)
    expect(previewSeekMs(10_000, 100, NaN)).toBe(0)
    expect(previewSeekMs(10_000, NaN, 60_000)).toBe(10_000)
    expect(swipeVolumeDelta(10, NaN)).toBe(0)
    expect(formatSeekHud(NaN)).toBe('0s')
    expect(formatSeekHud(Infinity)).toBe('0s')
  })
})
