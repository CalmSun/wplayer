import { describe, expect, it } from 'vitest'
import { AUDIO_ATTACH_RETRY_DELAYS_MS, AUDIO_ATTACH_READY_WAIT_MS, openFileReady, selectedTrackReady } from './audioAttachGate'

describe('audio attach readiness policy', () => {
  const state = { active: true, loadSeq: 3, fileLoaded: true, audioReady: false }
  it('requires the exact active load sequence and true readiness, not merely a truthy or missing value', () => {
    expect(openFileReady(state, 3)).toBe(true)
    expect(openFileReady(state, 2)).toBe(false)
    expect(openFileReady({ ...state, active: false }, 3)).toBe(false)
    expect(openFileReady({ active: true, audioReady: false }, 3)).toBe(false)
    expect(openFileReady(null, 3)).toBe(false)
    expect(selectedTrackReady({ ...state, audioReady: true }, 3)).toBe(true)
    expect(selectedTrackReady(state, 3)).toBe(false)
    expect(selectedTrackReady({ ...state, audioReady: true }, 4)).toBe(false)
    expect(selectedTrackReady(undefined, 3)).toBe(false)
  })
  it('keeps waits and retry delays small and bounded', () => {
    expect(AUDIO_ATTACH_READY_WAIT_MS).toBeLessThanOrEqual(2000)
    expect(AUDIO_ATTACH_RETRY_DELAYS_MS.length).toBeLessThanOrEqual(2)
    expect(AUDIO_ATTACH_RETRY_DELAYS_MS.every((ms) => ms > 0 && ms < 500)).toBe(true)
  })
})
