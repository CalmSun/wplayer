import { describe, expect, it } from 'vitest'
import { clampLyricOffset, lyricTimelineMs, shiftLyricOffset, MAX_LYRIC_OFFSET_MS } from './lyricOffset'
describe('lyric timing offset bounds', () => {
  it('clamps absolute and relative offsets to plus or minus 30 seconds', () => {
    expect(clampLyricOffset(500)).toBe(500)
    expect(clampLyricOffset(-500)).toBe(-500)
    expect(clampLyricOffset(999_999)).toBe(MAX_LYRIC_OFFSET_MS)
    expect(clampLyricOffset(-999_999)).toBe(-MAX_LYRIC_OFFSET_MS)
    expect(clampLyricOffset(NaN)).toBe(0)
    expect(clampLyricOffset(Infinity)).toBe(0)
    expect(clampLyricOffset(12.6)).toBe(13)
    expect(shiftLyricOffset(29_800, 500)).toBe(MAX_LYRIC_OFFSET_MS)
    expect(shiftLyricOffset(-29_800, -500)).toBe(-MAX_LYRIC_OFFSET_MS)
    expect(shiftLyricOffset(100, NaN)).toBe(100)
    expect(shiftLyricOffset(NaN, 500)).toBe(500)
  })
  it('shifts the lyric timeline by the manual offset for both lyric surfaces', () => {
    expect(lyricTimelineMs(89_045, 2000)).toBe(91_045)
    expect(lyricTimelineMs(1000, -2000)).toBe(-1000)
    expect(lyricTimelineMs(1000, 999_999)).toBe(1000 + MAX_LYRIC_OFFSET_MS)
    expect(lyricTimelineMs(1000, -999_999)).toBe(1000 - MAX_LYRIC_OFFSET_MS)
    expect(lyricTimelineMs(1000, NaN)).toBe(1000)
    expect(lyricTimelineMs(NaN, 500)).toBe(500)
    expect(lyricTimelineMs(1000, 0)).toBe(1000)
  })
})
