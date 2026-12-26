import { describe, expect, it } from 'vitest'
import { isValidProxiedImageData } from './commentPictureProxy'
describe('comment picture proxy helpers', () => {
  it('validates proxied image data and rejects non-image or malformed strings', () => {
    expect(isValidProxiedImageData('data:image/png;base64,AAAA')).toBe(true)
    expect(isValidProxiedImageData('data:image/jpeg;base64,AAAA')).toBe(true)
    expect(isValidProxiedImageData('data:image/svg+xml;base64,AAAA')).toBe(true)
    expect(isValidProxiedImageData('data:text/html;base64,AAAA')).toBe(false)
    expect(isValidProxiedImageData('data:image/png,AAAA')).toBe(false)
    expect(isValidProxiedImageData('')).toBe(false)
    expect(isValidProxiedImageData(null)).toBe(false)
  })
})

describe('proxied image data validation', () => {
  it('rejects prefix-only or non-base64 payloads', () => {
    expect(isValidProxiedImageData('data:image/jpeg;base64,')).toBe(false)
    expect(isValidProxiedImageData('data:image/jpeg;base64,!!!')).toBe(false)
    expect(isValidProxiedImageData('data:image/jpeg;base64,/9j/4AA')).toBe(true)
  })
})
