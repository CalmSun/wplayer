import { describe, expect, it } from 'vitest'
import { VIDEO_RATE_STORAGE_KEY, clampVideoRate, readPersistedVideoRate } from './videoRate'
describe('video playback rate clamp', () => {
  it('clamps to the shared 0.25x..4x range and falls back to 1x on invalid input', () => {
    expect(clampVideoRate('2')).toBe(2)
    expect(clampVideoRate(0.1)).toBe(0.25)
    expect(clampVideoRate(9)).toBe(4)
    expect(clampVideoRate('1.333')).toBe(1.33)
    expect(clampVideoRate(NaN)).toBe(1)
    expect(clampVideoRate(0)).toBe(1)
    expect(clampVideoRate('abc')).toBe(1)
    expect(clampVideoRate(undefined)).toBe(1)
  })
  it('reads the persisted rate defensively with the same bounds as the native engine', () => {
    expect(VIDEO_RATE_STORAGE_KEY).toBe('wplayer.videoRate')
    expect(readPersistedVideoRate({ getItem: (k) => k === VIDEO_RATE_STORAGE_KEY ? '2' : '9' })).toBe(2)
    expect(readPersistedVideoRate({ getItem: () => '9' })).toBe(4)
    expect(readPersistedVideoRate({ getItem: () => '0.1' })).toBe(0.25)
    expect(readPersistedVideoRate({ getItem: () => '1.333' })).toBe(1.33)
    expect(readPersistedVideoRate({ getItem: () => 'Infinity' })).toBe(1)
    expect(readPersistedVideoRate({ getItem: () => null })).toBe(1)
    expect(readPersistedVideoRate({ getItem: () => { throw new Error('denied') } })).toBe(1)
  })
})
