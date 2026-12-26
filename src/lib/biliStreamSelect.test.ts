import { describe, expect, it } from 'vitest'
import { parseBiliFrameRate, pickBestDashVideo, type BiliDashVideoCandidate } from './biliStreamSelect'
const v = (over: Partial<BiliDashVideoCandidate>): BiliDashVideoCandidate => ({ url: 'https://cdn.example/v.m4s', width: 1920, height: 1080, bandwidth: 2_000_000, frameRate: '30', codecs: 'avc1', ...over })
describe('Bilibili DASH video variant selection', () => {
  it('prefers the higher frame rate within one quality tier even when its bitrate is lower', () => {
    const slow = v({ bandwidth: 9_000_000, frameRate: '30', codecs: 'avc1' })
    const fast = v({ bandwidth: 4_000_000, frameRate: '60', codecs: 'hev1' })
    expect(pickBestDashVideo([slow, fast])).toBe(fast)
    expect(pickBestDashVideo([fast, slow])).toBe(fast)
  })
  it('falls back to resolution then bandwidth for equal or unknown frame rates', () => {
    const hd30 = v({ width: 1920, height: 1080, bandwidth: 8_000_000, frameRate: '30' })
    const uhd30 = v({ width: 3840, height: 2160, bandwidth: 3_000_000, frameRate: '30' })
    expect(pickBestDashVideo([hd30, uhd30])).toBe(uhd30)
    const low = v({ bandwidth: 1_000_000, frameRate: '' })
    const high = v({ bandwidth: 5_000_000, frameRate: 'unknown' })
    expect(pickBestDashVideo([low, high])).toBe(high)
    const noFps = [v({ frameRate: undefined }), v({ frameRate: 'abc' })]
    expect(pickBestDashVideo(noFps)).toBe(noFps[0])
  })
  it('ignores empty or missing URLs, handles ratio fps, and never mutates input', () => {
    const bad = v({ url: '   ', bandwidth: 99_000_000, frameRate: '120' })
    const good = v({ frameRate: '30' })
    const input = [bad, good]
    expect(pickBestDashVideo(input)).toBe(good)
    expect(input[0]).toBe(bad)
    expect(pickBestDashVideo([])).toBeNull()
    expect(pickBestDashVideo([bad])).toBeNull()
    expect(parseBiliFrameRate('59.94')).toBeCloseTo(59.94)
    expect(parseBiliFrameRate('60/1')).toBe(60)
    expect(parseBiliFrameRate('30000/1001')).toBeCloseTo(29.97, 1)
    expect(parseBiliFrameRate('0/0')).toBe(0)
    expect(parseBiliFrameRate(-5)).toBe(0)
    expect(parseBiliFrameRate(null)).toBe(0)
  })
  it('returns the single served stream unchanged when only one variant exists', () => {
    const only = v({ frameRate: '23.976', width: 3840, height: 2160 })
    expect(pickBestDashVideo([only])).toBe(only)
  })
})
