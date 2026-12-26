import { describe, expect, it } from 'vitest'
import { normalizeSubFontSize, readSubVisible } from './subtitleStyle'
describe('subtitle font size normalisation', () => {
  it('returns null for missing or invalid values and clamps numbers into 20..120', () => {
    expect(normalizeSubFontSize(null)).toBeNull()
    expect(normalizeSubFontSize(undefined)).toBeNull()
    expect(normalizeSubFontSize('')).toBeNull()
    expect(normalizeSubFontSize('abc')).toBeNull()
    expect(normalizeSubFontSize(NaN)).toBeNull()
    expect(normalizeSubFontSize('55')).toBe(55)
    expect(normalizeSubFontSize('54.6')).toBe(55)
    expect(normalizeSubFontSize(5)).toBe(20)
    expect(normalizeSubFontSize(9999)).toBe(120)
    expect(normalizeSubFontSize(-3)).toBe(20)
  })
})

describe('subtitle visibility preference', () => {
  it('treats only an explicit zero as hidden', () => {
    expect(readSubVisible('0')).toBe(false)
    expect(readSubVisible('1')).toBe(true)
    expect(readSubVisible(null)).toBe(true)
    expect(readSubVisible(undefined)).toBe(true)
    expect(readSubVisible('')).toBe(true)
  })
})
