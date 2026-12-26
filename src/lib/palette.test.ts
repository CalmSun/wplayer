import { describe, expect, it } from 'vitest'
import { FALLBACK_PALETTE, normalizePalette } from './palette'
describe('palette normalisation', () => {
  it('accepts valid hex and hsl colors and replaces invalid or missing slots with the fallback', () => {
    expect(normalizePalette({ a: '#123456', b: 'hsl(120 50% 60%)', c: 'hsla(45, 80%, 50%, 0.5)', dominant: '#101010' }))
      .toEqual({ a: '#123456', b: 'hsl(120 50% 60%)', c: 'hsla(45, 80%, 50%, 0.5)', dominant: '#101010' })
    expect(normalizePalette({ a: 'javascript:alert(1)', b: 'url(x)', c: null, dominant: 'rgb(1,2,3)' })).toEqual(FALLBACK_PALETTE)
    expect(normalizePalette(null)).toEqual(FALLBACK_PALETTE)
  })
})
