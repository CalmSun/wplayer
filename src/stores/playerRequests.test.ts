import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import type { MediaItem } from '@/api'

// Only the Tauri bridge and library store are fake. The real Pinia player store and its async edge ordering run.
const mocks = vi.hoisted(() => ({
  audioCacheGet: vi.fn((..._args: unknown[]): Promise<string | null> => Promise.resolve(null)),
  audioLoadUrl: vi.fn((..._args: unknown[]): Promise<string> => Promise.resolve('')),
  audioLoad: vi.fn((..._args: unknown[]): Promise<void> => Promise.resolve()),
  audioSetVolume: vi.fn((..._args: unknown[]) => Promise.resolve()),
  audioStop: vi.fn(() => Promise.resolve()),
  audioSeek: vi.fn(() => Promise.resolve()),
  audioPlay: vi.fn(() => Promise.resolve()),
  neSongUrl: vi.fn((..._args: unknown[]) => Promise.resolve({ url: '', trial: false })),
  neLyric: vi.fn(() => Promise.resolve({ synced: false, lines: [] })),
  traySetTitle: vi.fn((..._args: unknown[]) => Promise.resolve()),
  historyNotePlayback: vi.fn((..._args: unknown[]) => Promise.resolve()),
  mpvSetBounds: vi.fn(() => Promise.resolve()),
  mpvStop: vi.fn(() => Promise.resolve()),
  setVideoDuration: vi.fn(() => Promise.resolve()),
  fetchCover: vi.fn(() => Promise.resolve(null)),
}))
vi.mock('@/api', () => ({ isTauri: () => true, api: mocks, listen: vi.fn(() => Promise.resolve(() => {})) }))
vi.mock('@/stores/library', () => ({ useLibraryStore: () => ({ neteaseAccount: null, biliNav: null, refreshPlayCounts: vi.fn() }) }))
import { usePlayerStore } from './player'

const song = (id: number, title: string): MediaItem => ({ id: `ne:${id}`, source: 'netease', kind: 'audio', title, subtitle: 'artist', durationMs: 180000, badges: [], nativeId: String(id) })
const first = song(1001, 'first track')
const second = song(1002, 'second track')
function deferred<T>() { let resolve!: (v: T) => void; let reject!: (e: unknown) => void; const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej }); return { promise, resolve, reject } }
async function flush(n = 8) { for (let i = 0; i < n; i++) await Promise.resolve() }
const nativePlaying = (store: ReturnType<typeof usePlayerStore>, item: MediaItem, durationMs = 180000) => store.onAudioStatus({ state: 'playing', positionMs: 640, durationMs, volume: 0.8, trackId: item.id })

describe('latest NetEase playback request owns the UI state', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    const storage = new Map<string, string>()
    vi.stubGlobal('localStorage', { getItem: (k: string) => storage.get(k) ?? null, setItem: (k: string, v: string) => { storage.set(k, String(v)) }, removeItem: (k: string) => { storage.delete(k) } })
    vi.stubGlobal('window', { setTimeout: vi.fn(() => 1), clearTimeout: vi.fn() })
    for (const fn of Object.values(mocks)) fn.mockReset()
    mocks.audioCacheGet.mockResolvedValue(null)
    mocks.neLyric.mockResolvedValue({ synced: false, lines: [] })
    mocks.neSongUrl.mockImplementation((...args: unknown[]) => { const id=Number(args[0]); return Promise.resolve({ url: `https://example.test/${id}.mp3`, trial: false }); })
  })
  it('does not let a superseded failed download overwrite the newer playing UI or show a stale error', async () => {
    const a = deferred<string>(); const b = deferred<string>()
    mocks.audioLoadUrl.mockImplementationOnce(() => a.promise).mockImplementationOnce(() => b.promise)
    const store = usePlayerStore()
    store.playItem(first); await flush();
    store.playItem(second); await flush();
    expect(mocks.audioLoadUrl).toHaveBeenCalledTimes(2)
    b.resolve('C:/fake/second.mp3'); await flush()
    nativePlaying(store, second); await flush()
    expect(store.current?.id).toBe(second.id)
    expect(store.loading).toBe(false); expect(store.playing).toBe(true)
    // The old native command was invalidated at its await and returns this error after the newer request has completed.
    a.reject(new Error('播放请求已被更新的操作取代')); await flush()
    expect(store.current?.id).toBe(second.id)
    expect(store.loading).toBe(false); expect(store.playing).toBe(true)
    expect(store.toasts.filter(t => t.kind === 'error')).toEqual([])
  })
  it('does not let an older missing-URL failure overwrite the newer track after success', async () => {
    const a = deferred<{ url: string; trial: boolean }>(); const b = deferred<{ url: string; trial: boolean }>()
    mocks.neSongUrl.mockImplementationOnce(() => a.promise).mockImplementationOnce(() => b.promise)
    mocks.audioLoadUrl.mockResolvedValue('C:/fake/second.mp3')
    const store = usePlayerStore()
    store.playItem(first); await flush();
    store.playItem(second); await flush();
    b.resolve({ url: 'https://example.test/second.mp3', trial: false }); await flush(12)
    nativePlaying(store, second); await flush()
    expect(store.playing).toBe(true); expect(store.loading).toBe(false)
    a.reject(new Error('content unavailable: song first is gone')); await flush()
    expect(store.current?.id).toBe(second.id); expect(store.playing).toBe(true); expect(store.loading).toBe(false)
    expect(store.toasts.filter(t => t.kind === 'error')).toEqual([])
  })
  it('keeps a late older success from changing the newer track state or emitting its stale trial toast', async () => {
    const a = deferred<string>(); const b = deferred<string>()
    mocks.neSongUrl.mockImplementation((...args: unknown[]) => { const id=Number(args[0]); return Promise.resolve({ url: `https://example.test/${id}.mp3`, trial: String(id) === first.nativeId }); })
    mocks.audioLoadUrl.mockImplementationOnce(() => a.promise).mockImplementationOnce(() => b.promise)
    const store = usePlayerStore()
    store.playItem(first); await flush();
    store.playItem(second); await flush();
    b.resolve('C:/fake/second.mp3'); await flush()
    nativePlaying(store, second); await flush()
    const before = { loading: store.loading, playing: store.playing, title: store.current?.title, duration: store.durationMs, engine: store.engineState, position: store.positionMs }
    expect(before).toMatchObject({ loading: false, playing: true, title: second.title, duration: second.durationMs, engine: 'playing' })
    const volumeCallsBefore = mocks.audioSetVolume.mock.calls.length; const notesBefore = mocks.historyNotePlayback.mock.calls.filter(c => c[0] === first.id).length
    a.resolve('C:/fake/first.mp3'); await flush(12)
    expect({ loading: store.loading, playing: store.playing, title: store.current?.title, duration: store.durationMs, engine: store.engineState, position: store.positionMs }).toEqual(before)
    // A response whose caller has already been superseded must not perform stale follow-up actions for track one.
    expect(mocks.historyNotePlayback.mock.calls.filter(c => c[0] === first.id).length).toBe(notesBefore)
    expect(mocks.audioSetVolume.mock.calls.length).toBe(volumeCallsBefore)
  })
  it('keeps real current-request failure feedback and clears its loading state', async () => {
    mocks.audioLoadUrl.mockRejectedValueOnce(new Error('content unavailable: all mirrors failed'))
    const store = usePlayerStore()
    await store.playItem(first)
    expect(store.loading).toBe(false); expect(store.playing).toBe(false)
    expect(store.toasts.filter(t => t.kind === 'error').map(t => t.text)).toEqual(['all mirrors failed'])
  })
  it('a superseded cached-load rejection does not fail the newer cached playback', async () => {
    const a=deferred<void>(); const b=deferred<void>()
    mocks.audioCacheGet.mockResolvedValue('C:/fake/cache.mp3')
    mocks.audioLoad.mockImplementationOnce(() => a.promise).mockImplementationOnce(() => b.promise)
    const store=usePlayerStore()
    store.playItem(first); await flush(14);
    // First cached request is now awaiting the native load.
    store.playItem(second); await flush(14);
    b.resolve(); await flush(16); nativePlaying(store, second); await flush();
    a.reject(new Error('audio load superseded')); await flush();
    expect(store.current?.id).toBe(second.id); expect(store.loading).toBe(false); expect(store.playing).toBe(true)
    expect(store.toasts.filter(t => t.kind === 'error')).toEqual([])
  })
  it('a superseded local file load rejection does not clear a newer local audio item', async () => {
    const a=deferred<void>(); const b=deferred<void>()
    const one: MediaItem = { id: 'local:one', source:'local', kind:'audio', title:'one', subtitle:'artist', durationMs:1000, badges:[], localPath:'C:/fake/one.wav' }
    const two: MediaItem = { id: 'local:two', source:'local', kind:'audio', title:'two', subtitle:'artist', durationMs:2000, badges:[], localPath:'C:/fake/two.wav' }
    mocks.audioLoad.mockImplementationOnce(() => a.promise).mockImplementationOnce(() => b.promise)
    const store=usePlayerStore()
    store.playItem(one); await flush(); store.playItem(two); await flush();
    b.resolve(); await flush(14); nativePlaying(store, two, 2000); await flush();
    a.reject(new Error('old local load superseded')); await flush();
    expect(store.current?.id).toBe(two.id); expect(store.loading).toBe(false); expect(store.playing).toBe(true); expect(store.toasts.filter(t=>t.kind==='error')).toEqual([])
  })
 it('pending native audio seek keeps the committed target across old playing/paused statuses, then follows real positions once native reaches it', async () => {
  mocks.audioSeek.mockResolvedValue(undefined); const store=usePlayerStore(); await store.playItem(first); await flush(); nativePlaying(store, first); expect(store.positionMs).toBe(640); expect(store.playing).toBe(true);
  const seeking=store.seek(45000); expect(store.positionMs).toBe(45000); await seeking; await flush(); expect(mocks.audioSeek).toHaveBeenCalledWith(45000);
  // Host ticker can deliver statuses computed before the queued seek was applied. A paused status still updates playback state without snapping the slider back.
  store.onAudioStatus({state:'paused',positionMs:680,durationMs:180000,volume:0.8,trackId:first.id}); expect(store.positionMs).toBe(45000); expect(store.playing).toBe(false);
  store.onAudioStatus({state:'playing',positionMs:720,durationMs:180000,volume:0.8,trackId:first.id}); expect(store.positionMs).toBe(45000); expect(store.playing).toBe(true);
  store.onAudioStatus({state:'playing',positionMs:1120,durationMs:180000,volume:0.8,trackId:first.id}); expect(store.positionMs).toBe(45000);
  // Native reaches the requested area: the guard releases and subsequent real playback positions drive the UI/lyrics.
  store.onAudioStatus({state:'playing',positionMs:44720,durationMs:180000,volume:0.8,trackId:first.id}); expect(store.positionMs).toBe(44720);
  store.onAudioStatus({state:'playing',positionMs:45120,durationMs:180000,volume:0.8,trackId:first.id}); expect(store.positionMs).toBe(45120); expect(store.playing).toBe(true); expect(store.toasts.filter(t=>t.kind==='error')).toEqual([]);
 })
 it('pending native audio seek gives up its preview at the bounded deadline, returns to the real engine position, and accepts a late acknowledgement', async () => {
  mocks.audioSeek.mockResolvedValue(undefined); const store=usePlayerStore(); await store.playItem(first); await flush(); nativePlaying(store, first);
  const clock=vi.spyOn(Date,'now').mockReturnValue(1_000_000); try {
    await store.seek(90000); expect(store.positionMs).toBe(90000);
    store.onAudioStatus({state:'playing',positionMs:900,durationMs:180000,volume:0.8,trackId:first.id}); expect(store.positionMs).toBe(90000);
    clock.mockReturnValue(1_000_000+1801); store.onAudioStatus({state:'playing',positionMs:1900,durationMs:180000,volume:0.8,trackId:first.id}); expect(store.positionMs).toBe(1900);
    // A native seek that actually completes later is still followed normally once the guard has expired.
    store.onAudioStatus({state:'playing',positionMs:90240,durationMs:180000,volume:0.8,trackId:first.id}); expect(store.positionMs).toBe(90240);
    expect(store.toasts.filter(t=>t.kind==='error')).toEqual([]);
  } finally { clock.mockRestore(); }
 })
 it('audio seek rejection rolls back only when still the latest choice; an older late rejection cannot undo a newer target', async () => {
  const older=deferred<void>(); const newer=deferred<void>(); mocks.audioSeek.mockImplementationOnce(()=>older.promise).mockImplementationOnce(()=>newer.promise);
  const store=usePlayerStore(); await store.playItem(first); await flush(); nativePlaying(store, first); expect(store.positionMs).toBe(640);
  const firstSeek=store.seek(30000); await flush(); expect(store.positionMs).toBe(30000);
  const secondSeek=store.seek(60000); await flush(); expect(store.positionMs).toBe(60000);
  newer.resolve(); await secondSeek; older.reject(new Error('older native seek failed')); await firstSeek; await flush();
  expect(store.positionMs).toBe(60000); expect(store.toasts.filter(t=>t.kind==='error')).toEqual([]);
  // The latest native rejection restores the previous real position and reports the failure.
  const gate=deferred<void>(); mocks.audioSeek.mockImplementationOnce(()=>gate.promise); const latest=store.seek(20000); await flush(); expect(store.positionMs).toBe(20000); gate.reject(new Error('native seek failed')); await latest; await flush();
  expect(store.positionMs).toBe(60000); expect(store.toasts.filter(t=>t.kind==='error').map(t=>t.text)).toEqual(['设置歌曲播放进度失败：native seek failed']);
  store.onAudioStatus({state:'playing',positionMs:60320,durationMs:180000,volume:0.8,trackId:first.id}); expect(store.positionMs).toBe(60320);
 })
 it('audio seek from a naturally ended/stopped track reloads the current audio at the requested position instead of seeking the emptied native player', async () => {
  mocks.audioLoad.mockResolvedValue(undefined); mocks.audioLoadUrl.mockResolvedValue('C:/fake/replay.mp3'); mocks.audioSeek.mockResolvedValue(undefined);
  // Local cached/offline item exercises the synthetic resume path without external network dependency.
  const local: MediaItem = { id:'local:ended-seek', source:'local', kind:'audio', title:'ended-track', subtitle:'artist', durationMs:26000, badges:[], localPath:'C:/fake/ended.wav' };
  const store=usePlayerStore(); store.queue=[local]; store.index=0; store.repeat='one';
  store.engineState='ended'; store.positionMs=0; store.playing=false; store.durationMs=26000;
  mocks.audioLoad.mockImplementationOnce(async () => { store.onAudioStatus({ state: 'playing', positionMs: 10400, durationMs: 26000, volume: 0.8, trackId: local.id }) });
  await store.seek(10400); await flush(16);
  expect(mocks.audioSeek).not.toHaveBeenCalled(); expect(mocks.audioLoad).toHaveBeenCalledTimes(1); expect(mocks.audioLoad.mock.calls.at(-1)?.slice(1,4)).toEqual([local.id,true,10400]); expect(store.positionMs).toBeGreaterThanOrEqual(10400); expect(store.positionMs).toBeLessThan(11000); expect(store.playing).toBe(true); expect(store.engineState).toBe('playing');
  store.onAudioStatus({state:'playing',positionMs:10600,durationMs:26000,volume:0.8,trackId:local.id}); expect(store.positionMs).toBe(10600); expect(store.playing).toBe(true);
 })
 it('normal playing and paused audio seeks keep using native seek without reloading the source', async () => {
  mocks.audioSeek.mockResolvedValue(undefined); const store=usePlayerStore(); await store.playItem(first); await flush(16); nativePlaying(store, first);
  const playingCalls=mocks.audioLoad.mock.calls.length; await store.seek(30000); await flush(6); expect(mocks.audioLoad.mock.calls.length).toBe(playingCalls); expect(mocks.audioSeek).toHaveBeenLastCalledWith(30000);
  store.onAudioStatus({state:'paused',positionMs:30200,durationMs:180000,volume:0.8,trackId:first.id}); await store.seek(45000); await flush(6); expect(mocks.audioLoad.mock.calls.length).toBe(playingCalls); expect(mocks.audioSeek).toHaveBeenLastCalledWith(45000); expect(store.playing).toBe(false);
 })
})

describe('cached NetEase previews keep explaining their trial restriction', () => {
  let timers: Array<() => void> = []
  const expireToasts = () => { const pending = timers.splice(0); pending.forEach(fn => fn()) }
  beforeEach(() => {
    timers = []
    setActivePinia(createPinia())
    const storage = new Map<string, string>()
    vi.stubGlobal('localStorage', { getItem: (k: string) => storage.get(k) ?? null, setItem: (k: string, v: string) => { storage.set(k, String(v)) }, removeItem: (k: string) => { storage.delete(k) } })
    // Keep toast expiry controllable rather than running it before the replay assertion.
    vi.stubGlobal('window', { setTimeout: (fn: () => void) => { timers.push(fn); return timers.length }, clearTimeout: vi.fn() })
    for (const fn of Object.values(mocks)) fn.mockReset()
    mocks.audioCacheGet.mockResolvedValue(null)
    mocks.audioLoadUrl.mockResolvedValue('C:/fake/trial.mp3')
    mocks.audioLoad.mockResolvedValue(undefined)
    mocks.audioSeek.mockResolvedValue(undefined)
    mocks.neLyric.mockResolvedValue({ synced: false, lines: [] })
    mocks.audioSetVolume.mockResolvedValue(undefined)
    mocks.historyNotePlayback.mockResolvedValue(undefined)
    mocks.neSongUrl.mockResolvedValue({ url: 'https://example.test/trial.mp3', trial: false })
  })
  it('first trial download records its exact cache key only after success and does not mark a failed download', async () => {
    const store = usePlayerStore()
    mocks.neSongUrl.mockResolvedValueOnce({ url: 'https://example.test/fail.mp3', trial: true })
    mocks.audioLoadUrl.mockRejectedValueOnce(new Error('download failed'))
    await store.playItem(first); await flush(14)
    expect(localStorage.getItem('wplayer.neteaseTrialCacheKeys')).toBeNull()
    mocks.neSongUrl.mockResolvedValueOnce({ url: 'https://example.test/trial.mp3', trial: true })
    await store.playItem(first); await flush(18)
    expect(localStorage.getItem('wplayer.neteaseTrialCacheKeys')).toBe(JSON.stringify([`${first.id}@exhigh@u0`]))
    expect(mocks.audioLoadUrl).toHaveBeenLastCalledWith('https://example.test/trial.mp3', first.id, true, 0, first.durationMs, 'mp3', `${first.id}@exhigh@u0`)
  })
  it('replaying a cached preview shows the trial notice again while ordinary songs and other qualities stay silent', async () => {
    const store = usePlayerStore()
    // First fetch stores a trial clip and shows the first notice; it then expires before the replay.
    mocks.neSongUrl.mockResolvedValueOnce({ url: 'https://example.test/trial.mp3', trial: true })
    await store.playItem(first); await flush(20)
    expect(store.toasts.map(t => t.text)).toEqual(['当前账号仅可试听该歌曲片段'])
    expireToasts()
    expect(store.toasts).toEqual([])
    // Second playback hits the native cache; no new URL resolution is attempted, yet the trial remains disclosed.
    mocks.audioCacheGet.mockResolvedValue('C:/fake/trial.mp3')
    store.queue = [first, second]; store.index = 0
    await store.playItem(first); await flush(20)
    expect(mocks.neSongUrl).toHaveBeenCalledTimes(1)
    expect(store.toasts.map(t => t.text)).toEqual(['当前账号仅可试听该歌曲片段'])
    // A full track in the same account/quality never inherits the preview notice.
    expireToasts(); expect(store.toasts).toEqual([])
    store.toasts = []
    await store.playItem(second); await flush(20)
    expect(store.current?.id).toBe(second.id)
    expect(store.toasts).toEqual([])
    // The same preview at a different quality has its own cache scope and must not be flagged until that stream is known.
    expireToasts(); store.toasts = []
    store.neteaseQuality = 'lossless'; mocks.audioCacheGet.mockResolvedValue(null)
    await store.playItem(first); await flush(20)
    expect(mocks.neSongUrl).toHaveBeenCalledTimes(2)
    expect(store.toasts).toEqual([])
    expect(localStorage.getItem('wplayer.neteaseTrialCacheKeys')).toBe(JSON.stringify([`${first.id}@exhigh@u0`]))
    // A lossless trial adds only its own flag, and replaying its cached clip shows the notice without resolving again.
    mocks.neSongUrl.mockResolvedValueOnce({ url: 'https://example.test/lossless-trial.mp3', trial: true })
    await store.playItem(first); await flush(20)
    expect(store.toasts.map(t => t.text)).toEqual(['当前账号仅可试听该歌曲片段'])
    expect(JSON.parse(localStorage.getItem('wplayer.neteaseTrialCacheKeys')!)).toEqual([`${first.id}@exhigh@u0`, `${first.id}@lossless@u0`])
    expireToasts(); mocks.audioCacheGet.mockResolvedValue('C:/fake/lossless-trial.mp3')
    await store.playItem(first); await flush(20)
    expect(mocks.neSongUrl).toHaveBeenCalledTimes(3)
    expect(store.toasts.map(t => t.text)).toEqual(['当前账号仅可试听该歌曲片段'])
    // A later full stream in the same lossless scope clears only that quality's remembered trial flag.
    expireToasts(); mocks.audioCacheGet.mockResolvedValue(null)
    mocks.neSongUrl.mockResolvedValueOnce({ url: 'https://example.test/lossless-full.mp3', trial: false })
    await store.playItem(first); await flush(20)
    expect(mocks.neSongUrl).toHaveBeenCalledTimes(4)
    expect(localStorage.getItem('wplayer.neteaseTrialCacheKeys')).toBe(JSON.stringify([`${first.id}@exhigh@u0`]))
  })
  it('ignores a superseded trial download result when recording cache flags', async () => {
    const a = deferred<string>(); const b = deferred<string>()
    mocks.audioLoadUrl.mockImplementationOnce(() => a.promise).mockImplementationOnce(() => b.promise)
    mocks.neSongUrl.mockResolvedValueOnce({ url: 'https://example.test/first.mp3', trial: true }).mockResolvedValueOnce({ url: 'https://example.test/second.mp3', trial: false })
    const store = usePlayerStore()
    store.playItem(first); await flush(12)
    store.playItem(second); await flush(12)
    b.resolve('C:/fake/second.mp3'); await flush(16)
    expect(localStorage.getItem('wplayer.neteaseTrialCacheKeys')).toBeNull()
    a.resolve('C:/fake/first.mp3'); await flush(14)
    expect(localStorage.getItem('wplayer.neteaseTrialCacheKeys')).toBeNull()
    expect(store.current?.id).toBe(second.id)
  })
})
