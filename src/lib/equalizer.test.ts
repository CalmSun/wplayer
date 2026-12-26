import { describe, expect, it } from 'vitest'
import { EQ_BAND_COUNT, normalizeEqGains, normalizeEqPreamp } from './equalizer'
describe('equalizer value normalisation', () => {
  it('always returns ten bounded gains and a bounded preamp', () => {
    expect(normalizeEqGains([3, -2, 0.46, 99, -99, NaN, Infinity, undefined, '4', null])).toEqual([3, -2, 0.5, 12, -12, 0, 0, 0, 4, 0])
    expect(normalizeEqGains([1, 2])).toHaveLength(EQ_BAND_COUNT)
    expect(normalizeEqGains(null)).toEqual(new Array(10).fill(0))
    expect(normalizeEqGains('bad')).toEqual(new Array(10).fill(0))
    expect(normalizeEqPreamp(20)).toBe(6)
    expect(normalizeEqPreamp(-50)).toBe(-12)
    expect(normalizeEqPreamp('3.14')).toBe(3.1)
    expect(normalizeEqPreamp(NaN)).toBe(0)
    expect(normalizeEqPreamp(undefined)).toBe(0)
  })
})
