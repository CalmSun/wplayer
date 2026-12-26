import { describe, expect, it } from 'vitest'
import { chooseQualityCapTarget } from './qualityCapTarget'
describe('quality cap downgrade target', () => {
  it('picks the best known allowed tier, or asks the backend to clamp to the cap', () => {
    const known = [{ qn: 80 }, { qn: 64 }, { qn: 32 }, { qn: 16 }]
    expect(chooseQualityCapTarget(known, 64, 80)).toBe(64)
    expect(chooseQualityCapTarget(known, 127, 80)).toBeNull()
    expect(chooseQualityCapTarget(known, 80, 80)).toBeNull()
    expect(chooseQualityCapTarget([{ qn: 80 }, { qn: 64 }], 32, 80)).toBe(32)
    expect(chooseQualityCapTarget([], 64, 80)).toBe(64)
    expect(chooseQualityCapTarget(known, 0, 80)).toBeNull()
    expect(chooseQualityCapTarget(known, NaN, 80)).toBeNull()
  })
})
