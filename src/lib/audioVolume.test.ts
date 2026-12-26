import { describe, expect, it } from 'vitest'
import { effectiveAudioVolume, readPersistedVolume, readSavedVolume } from './audioVolume'
describe('effective audio volume', () => {
  it('returns zero while muted even when a track loads with a saved volume', () => {
    expect(effectiveAudioVolume(0.85, true)).toBe(0)
    expect(effectiveAudioVolume(0.85, false)).toBe(0.85)
    expect(effectiveAudioVolume(2, false)).toBe(1)
    expect(effectiveAudioVolume(-1, false)).toBe(0)
    expect(effectiveAudioVolume(NaN, false)).toBe(0)
  })
})

describe('persisted master volume', () => {
  it('falls back for missing or non-finite values and clamps out-of-range values', () => {
    expect(readPersistedVolume(null)).toBe(0.85)
    expect(readPersistedVolume(undefined)).toBe(0.85)
    expect(readPersistedVolume('')).toBe(0.85)
    expect(readPersistedVolume('abc')).toBe(0.85)
    expect(readPersistedVolume('Infinity')).toBe(0.85)
    expect(readPersistedVolume('NaN')).toBe(0.85)
    expect(readPersistedVolume('0.6')).toBe(0.6)
    expect(readPersistedVolume('0')).toBe(0)
    expect(readPersistedVolume('5')).toBe(1)
    expect(readPersistedVolume('-2')).toBe(0)
  })
  it('distinguishes an absent or invalid saved value from a real zero volume', () => {
    for (const raw of [null, undefined, '', '   ', 'abc', 'NaN', 'Infinity']) expect(readSavedVolume(raw)).toBeNull()
    expect(readSavedVolume('0')).toBe(0)
    expect(readSavedVolume(' 0.3 ')).toBe(0.3)
    expect(readSavedVolume('5')).toBe(1)
    expect(readSavedVolume('-2')).toBe(0)
  })
})
