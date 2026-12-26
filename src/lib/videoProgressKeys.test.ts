import { describe, expect, it } from 'vitest'
import { videoProgressKeyTarget } from './videoProgressKeys'
describe('video progress slider keyboard policy', () => {
  it('seeks by 5 s, Shift 1 s, Page 30 s and clamps inside the clip', () => {
    expect(videoProgressKeyTarget('ArrowRight', 10_000, 120_000)).toBe(15_000)
    expect(videoProgressKeyTarget('ArrowLeft', 10_000, 120_000)).toBe(5_000)
    expect(videoProgressKeyTarget('ArrowUp', 10_000, 120_000)).toBe(15_000)
    expect(videoProgressKeyTarget('ArrowDown', 10_000, 120_000)).toBe(5_000)
    expect(videoProgressKeyTarget('ArrowRight', 10_000, 120_000, true)).toBe(11_000)
    expect(videoProgressKeyTarget('ArrowLeft', 10_000, 120_000, true)).toBe(9_000)
    expect(videoProgressKeyTarget('PageUp', 10_000, 120_000)).toBe(40_000)
    expect(videoProgressKeyTarget('PageDown', 10_000, 120_000)).toBe(0)
    expect(videoProgressKeyTarget('ArrowLeft', 1_000, 120_000)).toBe(0)
    expect(videoProgressKeyTarget('ArrowRight', 118_000, 120_000)).toBe(120_000)
    expect(videoProgressKeyTarget('Home', 50_000, 120_000)).toBe(0)
    expect(videoProgressKeyTarget('End', 50_000, 120_000)).toBe(120_000)
    expect(videoProgressKeyTarget('ArrowRight', -5_000, 120_000)).toBe(5_000)
  })
  it('ignores unknown keys and unavailable durations', () => {
    expect(videoProgressKeyTarget('a', 10_000, 120_000)).toBeNull()
    expect(videoProgressKeyTarget(' ', 10_000, 120_000)).toBeNull()
    expect(videoProgressKeyTarget('ArrowRight', 10_000, 0)).toBeNull()
    expect(videoProgressKeyTarget('Home', 10_000, NaN)).toBeNull()
  })
})
