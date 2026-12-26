import { describe, expect, it } from 'vitest'
import { DEFAULT_VIDEO_SYNC, VIDEO_SYNC_MODES, VIDEO_SYNC_STORAGE_KEY, normalizeVideoSyncMode, readVideoSyncMode } from './videoSync'

describe('video display-sync preference normalisation', () => {
  it('accepts only the three UI/native modes and falls back to display-resample for invalid or legacy values', () => {
    expect(DEFAULT_VIDEO_SYNC).toBe('display-resample')
    expect(VIDEO_SYNC_MODES).toEqual(['display-resample', 'display-resample-desync', 'audio'])
    expect(normalizeVideoSyncMode('audio')).toBe('audio')
    expect(normalizeVideoSyncMode(' display-resample-desync ')).toBe('display-resample-desync')
    expect(normalizeVideoSyncMode('display-resample')).toBe('display-resample')
    expect(normalizeVideoSyncMode('bogus')).toBe('display-resample')
    expect(normalizeVideoSyncMode('')).toBe('display-resample')
    expect(normalizeVideoSyncMode(null)).toBe('display-resample')
    expect(normalizeVideoSyncMode(undefined)).toBe('display-resample')
    expect(normalizeVideoSyncMode(42)).toBe('display-resample')
  })
  it('reads the persisted key defensively and survives unavailable storage', () => {
    expect(readVideoSyncMode({ getItem: (k) => k === VIDEO_SYNC_STORAGE_KEY ? 'audio' : 'bogus' })).toBe('audio')
    expect(readVideoSyncMode({ getItem: (k) => k === VIDEO_SYNC_STORAGE_KEY ? 'desync' : null })).toBe('display-resample')
    expect(readVideoSyncMode({ getItem: () => null })).toBe('display-resample')
    expect(readVideoSyncMode({ getItem: () => { throw new Error('denied') } })).toBe('display-resample')
  })
})
