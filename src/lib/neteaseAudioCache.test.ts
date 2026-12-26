import { describe, expect, it } from 'vitest'
import { neteaseAudioCacheKey } from './neteaseAudioCache'
describe('NetEase audio cache identity', () => {
  it('scopes cached streams by track, requested quality and account', () => {
    expect(neteaseAudioCacheKey('ne:5247627', 'exhigh')).toBe('ne:5247627@exhigh@u0')
    expect(neteaseAudioCacheKey('ne:5247627', 'lossless', 42)).toBe('ne:5247627@lossless@u42')
    expect(neteaseAudioCacheKey('ne:5247627', 'exhigh', 0)).not.toBe(neteaseAudioCacheKey('ne:5247627', 'lossless', 0))
    expect(neteaseAudioCacheKey('ne:5247627', 'exhigh', 0)).not.toBe(neteaseAudioCacheKey('ne:5247627', 'exhigh', 42))
    expect(neteaseAudioCacheKey('ne:5247627', ' EXHIGH ', NaN)).toBe('ne:5247627@exhigh@u0')
    expect(neteaseAudioCacheKey('', 'exhigh')).toBe('')
  })
})
