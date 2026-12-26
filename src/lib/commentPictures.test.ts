import { describe, expect, it } from 'vitest'
import { commentPictures, fmtPictureDimensions } from './commentPictures'
describe('comment picture attachments', () => {
  it('keeps only unique https URLs and is robust to missing/legacy rows', () => {
    expect(commentPictures(null)).toEqual([])
    expect(commentPictures({})).toEqual([])
    expect(commentPictures({ pictures: 'bad' as any })).toEqual([])
    expect(commentPictures({ pictures: ['https://i0.hdslb.com/a.jpg', 'https://i0.hdslb.com/a.jpg', 'http://i0.hdslb.com/b.jpg', 'javascript:alert(1)', 'data:image/png;base64,xx', 123, 'https://i0.hdslb.com/a b.jpg'] })).toEqual(['https://i0.hdslb.com/a.jpg'])
  })
  it('caps the gallery at nine attachments and formats dimensions', () => {
    const many = Array.from({ length: 12 }, (_, i) => `https://i0.hdslb.com/p${i}.jpg`)
    expect(commentPictures({ pictures: many })).toHaveLength(9)
    expect(fmtPictureDimensions({ width: 1920, height: 1080 })).toBe('1920 × 1080')
    expect(fmtPictureDimensions({})).toBe('')
    expect(fmtPictureDimensions(null)).toBe('')
  })
})

describe('picture dimension guards', () => {
  it('rejects non-finite or non-positive dimensions and rounds fractional values', () => {
    expect(fmtPictureDimensions({ width: NaN, height: 1080 })).toBe('')
    expect(fmtPictureDimensions({ width: Infinity, height: Infinity })).toBe('')
    expect(fmtPictureDimensions({ width: -1, height: 1080 })).toBe('')
    expect(fmtPictureDimensions({ width: 1919.6, height: 1080.2 })).toBe('1920 × 1080')
    expect(fmtPictureDimensions(null)).toBe('')
  })
})
