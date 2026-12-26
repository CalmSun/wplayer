import { describe, expect, it } from 'vitest'
import { BILI_QUALITY_CAP_KEY, BILI_QUALITY_CAPS, LEGACY_BILI_QUALITY_CAP_KEY, bestServedWithinCap, biliQualityCapLabel, exceedsBiliQualityCap, normalizeBiliQualityCap, readBiliQualityCap, writeBiliQualityCap } from './biliQualityCap'
describe('Bilibili quality cap preference', () => {
  it('reads only known persisted caps and defaults to unlimited', () => {
    expect(readBiliQualityCap({ getItem: (k: string) => k === BILI_QUALITY_CAP_KEY ? '120' : null })).toBe(120)
    expect(readBiliQualityCap({ getItem: () => '99' })).toBe(0)
    expect(readBiliQualityCap({ getItem: () => null })).toBe(0)
    expect(readBiliQualityCap({ getItem: () => 'abc' })).toBe(0)
  })
  it('ignores the legacy key written by earlier shared-profile QA sessions', () => {
    // A real profile could carry a stale low ceiling such as 480P/720P in the old key; the new key must start unlimited.
    expect(BILI_QUALITY_CAP_KEY).not.toBe(LEGACY_BILI_QUALITY_CAP_KEY)
    expect(readBiliQualityCap({ getItem: (k: string) => k === LEGACY_BILI_QUALITY_CAP_KEY ? '32' : null })).toBe(0)
    expect(readBiliQualityCap({ getItem: (k: string) => k === LEGACY_BILI_QUALITY_CAP_KEY ? '64' : k === BILI_QUALITY_CAP_KEY ? '120' : null })).toBe(120)
  })
  it('writes the normalized cap only under the current key and returns what was stored', () => {
    const store = new Map<string, string>([[LEGACY_BILI_QUALITY_CAP_KEY, '32']])
    const storage = { setItem: (k: string, v: string) => { store.set(k, v) } }
    expect(writeBiliQualityCap(0, storage)).toBe(0)
    expect(store.get(BILI_QUALITY_CAP_KEY)).toBe('0')
    expect(writeBiliQualityCap(120, storage)).toBe(120)
    expect(store.get(BILI_QUALITY_CAP_KEY)).toBe('120')
    expect(writeBiliQualityCap(77, storage)).toBe(0)
    expect(store.get(BILI_QUALITY_CAP_KEY)).toBe('0')
    // The old value is left untouched, never rewritten or deleted by this build.
    expect(store.get(LEGACY_BILI_QUALITY_CAP_KEY)).toBe('32')
    // A throwing storage backend must not break switching back to unlimited.
    expect(writeBiliQualityCap(80, { setItem: () => { throw new Error('quota') } })).toBe(80)
  })
  it('offers every advertised tier and labels/normalizes selections', () => {
    expect(BILI_QUALITY_CAPS.map((c) => c.v)).toEqual([0, 127, 126, 125, 120, 116, 112, 80, 64, 32, 16])
    expect(biliQualityCapLabel(0)).toBe('不限制（自动最高）')
    expect(biliQualityCapLabel(120)).toBe('4K')
    expect(normalizeBiliQualityCap(125)).toBe(125)
    expect(normalizeBiliQualityCap(-5)).toBe(0)
  })
  it('detects tiers above the ceiling and picks the best allowed served tier', () => {
    expect(exceedsBiliQualityCap(120, 0)).toBe(false)
    expect(exceedsBiliQualityCap(120, 120)).toBe(false)
    expect(exceedsBiliQualityCap(127, 120)).toBe(true)
    expect(bestServedWithinCap([127, 120, 116, 80, 64, 32, 16], 120)).toBe(120)
    expect(bestServedWithinCap([127, 120, 116, 80, 64, 32, 16], 64)).toBe(64)
    expect(bestServedWithinCap([80, 64, 32, 16], 0)).toBe(80)
    // Every served tier is above the ceiling: nothing is allowed at that cap.
    expect(bestServedWithinCap([80, 64], 32)).toBeNull()
    expect(bestServedWithinCap([], 64)).toBeNull()
  })
})
