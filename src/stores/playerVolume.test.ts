import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'

const mocks = vi.hoisted(() => ({
  audioStatus: vi.fn<() => Promise<{ state: 'idle'; positionMs: number; durationMs: number; volume: number }>>(),
  audioSetVolume: vi.fn((_volume: number) => Promise.resolve()),
}))
vi.mock('@/api', () => ({ isTauri: () => true, api: mocks, listen: vi.fn(() => Promise.resolve(() => {})) }))
vi.mock('@/stores/library', () => ({ useLibraryStore: () => ({ neteaseAccount: null, refreshPlayCounts: vi.fn() }) }))
import { usePlayerStore } from './player'

describe('master volume restored during native player init', () => {
  let storage: Map<string, string>
  beforeEach(() => {
    setActivePinia(createPinia())
    storage = new Map()
    vi.stubGlobal('localStorage', { getItem: (k: string) => storage.get(k) ?? null, setItem: (k: string, v: string) => { storage.set(k, String(v)) }, removeItem: (k: string) => { storage.delete(k) } })
    mocks.audioStatus.mockReset().mockResolvedValue({ state: 'idle', positionMs: 0, durationMs: 0, volume: 0.8 })
    mocks.audioSetVolume.mockClear()
  })

  it('keeps a saved volume, including zero, when the fresh engine reports its own default', async () => {
    for (const saved of [0.29725683851871465, 0]) {
      storage.clear(); mocks.audioSetVolume.mockClear()
      storage.set('wplayer.volume', String(saved))
      const store = usePlayerStore()
      store.restoreHistory()
      await store.init()
      expect(store.volume).toBeCloseTo(saved, 10)
      expect(mocks.audioSetVolume).toHaveBeenCalledTimes(1)
      expect(mocks.audioSetVolume.mock.calls[0][0]).toBeCloseTo(saved, 10)
    }
  })

  it('adopts the native default when no usable saved volume exists and does not push the fallback', async () => {
    for (const raw of [undefined, '', 'not-a-number']) {
      storage.clear(); mocks.audioSetVolume.mockClear()
      if (raw !== undefined) storage.set('wplayer.volume', raw)
      const store = usePlayerStore()
      store.restoreHistory()
      await store.init()
      expect(store.volume).toBe(0.8)
      expect(mocks.audioSetVolume).not.toHaveBeenCalled()
    }
  })

  it('keeps ordinary mute and unmute working at a non-zero level', async () => {
    const store = usePlayerStore()
    store.restoreHistory(); await store.init()
    await store.setVolume(0.6)
    expect(store.lastAudibleVolume).toBeCloseTo(0.6, 10)
    mocks.audioSetVolume.mockClear()
    await store.toggleMute()
    expect(store.muted).toBe(true); expect(store.volume).toBeCloseTo(0.6, 10)
    expect(mocks.audioSetVolume).toHaveBeenLastCalledWith(0)
    await store.toggleMute()
    expect(store.muted).toBe(false); expect(store.volume).toBeCloseTo(0.6, 10)
    expect(mocks.audioSetVolume).toHaveBeenLastCalledWith(0.6)
  })

  it('restores the last audible level when the M shortcut is used from a zero slider', async () => {
    const store = usePlayerStore()
    store.restoreHistory(); await store.init()
    await store.setVolume(0.3); await store.setVolume(0)
    expect(store.volume).toBe(0); expect(store.muted).toBe(false); expect(store.lastAudibleVolume).toBeCloseTo(0.3, 10)
    expect(storage.get('wplayer.volume')).toBe('0'); expect(Number(storage.get('wplayer.lastAudibleVolume'))).toBeCloseTo(0.3, 10)
    mocks.audioSetVolume.mockClear()
    await store.toggleMute()
    expect(store.muted).toBe(false); expect(store.volume).toBeCloseTo(0.3, 10)
    expect(Number(storage.get('wplayer.volume'))).toBeCloseTo(0.3, 10)
    expect(mocks.audioSetVolume).toHaveBeenCalledTimes(1); expect(mocks.audioSetVolume.mock.calls[0][0]).toBeCloseTo(0.3, 10)
  })

  it('remembers the audible level across a restart at saved zero volume', async () => {
    storage.set('wplayer.volume', '0'); storage.set('wplayer.lastAudibleVolume', '0.42')
    const store = usePlayerStore()
    store.restoreHistory(); await store.init()
    expect(store.volume).toBe(0); expect(store.lastAudibleVolume).toBeCloseTo(0.42, 10)
    mocks.audioSetVolume.mockClear()
    await store.toggleMute()
    expect(store.muted).toBe(false); expect(store.volume).toBeCloseTo(0.42, 10)
    expect(Number(storage.get('wplayer.volume'))).toBeCloseTo(0.42, 10)
    expect(mocks.audioSetVolume).toHaveBeenLastCalledWith(0.42)
  })
})
