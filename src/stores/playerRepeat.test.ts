import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import type { MediaItem } from '@/api'

// Mock only the Tauri bridge and library store; keep the real player store under test.
const mocks = vi.hoisted(() => ({
  audioLoad: vi.fn(() => Promise.resolve()),
  audioSetVolume: vi.fn(() => Promise.resolve()),
  audioStop: vi.fn(() => Promise.resolve()),
  audioSeek: vi.fn(() => Promise.resolve()),
  audioPlay: vi.fn(() => Promise.resolve()),
  mpvSetBounds: vi.fn(() => Promise.resolve()),
  traySetTitle: vi.fn(() => Promise.resolve()),
  historyNotePlayback: vi.fn(() => Promise.resolve()),
  tracks: vi.fn(() => Promise.resolve([])),
}))
vi.mock('@/api', () => ({ isTauri: () => true, api: mocks, listen: vi.fn(() => Promise.resolve(() => {})) }))
vi.mock('@/stores/library', () => ({ useLibraryStore: () => ({ neteaseAccount: null, biliNav: null, refreshPlayCounts: vi.fn() }) }))
import { usePlayerStore } from './player'

const tone: MediaItem = { id: 'local:tone', source: 'local', kind: 'audio', title: 'probe-tone', subtitle: 'test', durationMs: 1200, badges: [], localPath: 'C:/wplayer/target/probe-tone.wav' }

describe('repeat-one at the end of an audio track', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    const storage = new Map<string, string>()
    vi.stubGlobal('localStorage', { getItem: (k: string) => storage.get(k) ?? null, setItem: (k: string, v: string) => { storage.set(k, String(v)) }, removeItem: (k: string) => { storage.delete(k) } })
    for (const fn of Object.values(mocks)) fn.mockClear()
  })

  it('reloads the current audio item from zero instead of seeking the emptied native player', async () => {
    const store = usePlayerStore()
    store.queue = [tone]; store.index = 0; store.repeat = 'one'
    store.engineState = 'ended'; store.positionMs = 1197; store.playing = false
    await store.next(true)
    expect(mocks.audioLoad).toHaveBeenCalledTimes(1)
    expect(mocks.audioLoad).toHaveBeenCalledWith(tone.localPath, tone.id, true, 0, 1200)
    expect(mocks.audioSeek).not.toHaveBeenCalled()
    expect(mocks.audioPlay).not.toHaveBeenCalled()
    expect(store.positionMs).toBe(0)
    expect(store.playing).toBe(true)
    expect(store.current?.id).toBe(tone.id)
  })
})
