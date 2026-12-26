import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import type { MediaItem, PlaylistInfo } from '@/api'

// Mock only the bridge module; keep the real Pinia store and its request generation logic under test.
const mocks = vi.hoisted(() => ({ nePlaylist: vi.fn(), neToplist: vi.fn() }))
vi.mock('@/api', () => ({ isTauri: () => true, api: mocks }))
import { useNeteaseStore } from './netease'

const info = (id: number, name: string, extra: Partial<PlaylistInfo> = {}): PlaylistInfo => ({ id, name, coverUrl: '', description: '', trackCount: 0, playCount: 0, creator: '', updateFrequency: '', ...extra })
const track = (id: number): MediaItem => ({ id: 'ne:' + id, source: 'netease', kind: 'audio', title: 'song ' + id, subtitle: 'artist', durationMs: 1, badges: [] })
function deferred<T>() { let resolve!: (value: T) => void; let reject!: (reason: Error) => void; const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej }); return { promise, resolve, reject } }

describe('NetEase chart and playlist detail loading', () => {
  beforeEach(() => { setActivePinia(createPinia()); mocks.nePlaylist.mockReset(); mocks.neToplist.mockReset() })

  it('ignores a slow older playlist detail after a newer chart is selected', async () => {
    const slowA = deferred<[PlaylistInfo, MediaItem[]]>(); const fastB = deferred<[PlaylistInfo, MediaItem[]]>()
    mocks.nePlaylist.mockReturnValueOnce(slowA.promise).mockReturnValueOnce(fastB.promise)
    const store = useNeteaseStore()
    const a = store.openPlaylist(1); const b = store.openPlaylist(2)
    expect(store.tracksLoading).toBe(true)
    fastB.resolve([info(2, '新歌榜'), [track(22)]]); await b
    expect(store.activePlaylist?.id).toBe(2); expect(store.activeTracks.map(t => t.id)).toEqual(['ne:22']); expect(store.tracksLoading).toBe(false)
    slowA.resolve([info(1, '飙升榜'), [track(11)]]); await a
    expect(store.activePlaylist?.id).toBe(2); expect(store.activeTracks.map(t => t.id)).toEqual(['ne:22']); expect(store.tracksLoading).toBe(false)
  })

  it('does not let a superseded failure clear the newer selection or stop its loading state', async () => {
    const slowA = deferred<[PlaylistInfo, MediaItem[]]>(); const fastB = deferred<[PlaylistInfo, MediaItem[]]>()
    mocks.nePlaylist.mockReturnValueOnce(slowA.promise).mockReturnValueOnce(fastB.promise)
    const store = useNeteaseStore()
    const a = store.openPlaylist(1); const b = store.openPlaylist(2)
    slowA.reject(new Error('old request failed')); await a
    expect(store.tracksLoading).toBe(true); expect(store.error).toBe('')
    fastB.resolve([info(2, '热歌榜'), [track(33)]]); await b
    expect(store.error).toBe(''); expect(store.activePlaylist?.id).toBe(2); expect(store.tracksLoading).toBe(false)
  })

  it('surfaces the latest detail failure while leaving the spinner stopped', async () => {
    mocks.nePlaylist.mockRejectedValueOnce(new Error('network unavailable'))
    const store = useNeteaseStore(); await store.openPlaylist(8)
    expect(store.error).toBe('network unavailable'); expect(store.tracksLoading).toBe(false)
  })

  it('refreshes official chart previews and keeps prior charts when refresh fails or returns empty', async () => {
    const store = useNeteaseStore(); store.toplists = [info(7, '旧榜单')]
    const fresh = info(19723756, '飙升榜', { updateFrequency: '刚刚更新', topTracks: [{ name: '落单恋人', artist: '冰城之子Moyu' }] })
    mocks.neToplist.mockResolvedValueOnce([fresh]); await store.refreshCharts()
    expect(store.toplists).toEqual([fresh]); expect(store.chartsError).toBe(''); expect(store.chartsLoading).toBe(false)
    mocks.neToplist.mockRejectedValueOnce(new Error('timeout')); await store.refreshCharts()
    expect(store.toplists).toEqual([fresh]); expect(store.chartsError).toBe('timeout'); expect(store.chartsLoading).toBe(false)
    mocks.neToplist.mockResolvedValueOnce([]); await store.refreshCharts()
    expect(store.toplists).toEqual([fresh]); expect(store.chartsError).toBe(''); expect(store.chartsLoading).toBe(false)
  })

  it('fills missing chart detail metadata from the loaded catalog without replacing detail values', async () => {
    const store = useNeteaseStore()
    store.toplists = [info(19723756, '飙升榜', { updateFrequency: '刚刚更新', description: '目录说明', topTracks: [{ name: '落单恋人', artist: '冰城之子Moyu' }] })]
    mocks.nePlaylist.mockResolvedValueOnce([info(19723756, '飙升榜', { creator: '网易云音乐' }), [track(1)]])
    await store.openPlaylist(19723756)
    expect(store.activePlaylist?.updateFrequency).toBe('刚刚更新')
    expect(store.activePlaylist?.description).toBe('目录说明')
    expect(store.activePlaylist?.topTracks?.[0].name).toBe('落单恋人')
    mocks.nePlaylist.mockResolvedValueOnce([info(19723756, '飙升榜', { updateFrequency: '详情更新', description: '详情说明', topTracks: [{ name: '详情曲目', artist: '详情歌手' }] }), [track(2)]])
    await store.openPlaylist(19723756)
    expect(store.activePlaylist?.updateFrequency).toBe('详情更新')
    expect(store.activePlaylist?.description).toBe('详情说明')
    expect(store.activePlaylist?.topTracks?.[0].name).toBe('详情曲目')
  })

})
