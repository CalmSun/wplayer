import { describe, expect, it } from 'vitest'
import type { ListeningEntry, MediaItem } from '@/api'
import { countedListening, listeningNativeId, listeningToMedia, listeningPlayable, listeningDayLabel, listeningTime, listeningSummary, uniqueListeningMedia } from './listeningHistory'

const entry = (id: number, itemId: string, playedAt: number, extra: Partial<ListeningEntry> = {}): ListeningEntry => ({ id, itemId, title: 'Song ' + id, subtitle: 'Artist', album: 'Album', source: 'netease', kind: 'audio', durationMs: 180000, positionMs: 30000, playedAt, counted: true, ...extra })

describe('listening history helpers', () => {
  it('keeps only counted entries sorted newest first with deterministic id tie breaks', () => {
    const rows = [entry(1, 'ne:1', 1000), entry(2, 'ne:2', 0), entry(3, 'ne:3', 5000, { counted: false }), entry(4, 'ne:4', 1000), entry(5, 'ne:5', 2000)]
    expect(countedListening(rows).map((r) => r.id)).toEqual([5, 4, 1])
  })
  it('builds playable online snapshots but never invents a local file path', () => {
    const remote = listeningToMedia(entry(1, 'ne:123', 1000, { title: '两 难', subtitle: '加木', source: 'netease' }))
    expect(remote.id).toBe('ne:123'); expect(remote.title).toBe('两 难'); expect(remote.source).toBe('netease'); expect(remote.localPath).toBeUndefined()
    expect(remote.nativeId).toBe('123')
    const bili = listeningToMedia(entry(2, 'bili:BV1abc', 1000, { source: 'bilibili', kind: 'video' }))
    expect(bili.kind).toBe('video'); expect(bili.source).toBe('bilibili'); expect(bili.nativeId).toBe('BV1abc')
    const local = entry(3, 'local:0123abcd', 1000, { source: 'local' })
    const current = listeningToMedia(local)
    expect(current.localPath).toBeUndefined()
    expect(listeningPlayable(local, () => null)).toBeNull()
    const real: MediaItem = { ...current, localPath: 'D:\\Music\\song.flac' }
    expect(listeningPlayable(local, () => real)?.localPath).toBe('D:\\Music\\song.flac')
  })
  it('summarises qualified local sessions and most frequent track without double counting', () => {
    const rows = [entry(1, 'ne:1', 1000, { title: 'A' }), entry(2, 'ne:1', 2000, { title: 'A' }), entry(3, 'ne:2', 3000, { title: 'B' }), entry(4, 'ne:3', 4000, { counted: false })]
    const s = listeningSummary(rows)
    expect(s.sessions).toBe(3); expect(s.unique).toBe(2); expect(s.topTrack?.title).toBe('A')
    expect(listeningSummary([])).toEqual({ sessions: 0, unique: 0, days: 0, topTrack: null })
  })
  it('builds a deduplicated replay queue and skips missing local files', () => {
    const local: ListeningEntry = entry(3, 'local:missing', 4000, { source: 'local' })
    const rows = [entry(1, 'ne:1', 1000), entry(2, 'ne:1', 3000), local, entry(4, 'ne:2', 2500)]
    const list = uniqueListeningMedia(rows, () => null)
    expect(list.map((x) => x.id)).toEqual(['ne:1', 'ne:2'])
  })
  it('formats day labels and clock times without guessing invalid values', () => {
    const now = new Date(2026, 11, 22, 20, 30, 0).getTime()
    const today = new Date(2026, 11, 22, 9, 5, 0).getTime(); const yesterday = new Date(2026, 11, 21, 23, 59, 0).getTime()
    expect(listeningDayLabel(today, now)).toBe('今天'); expect(listeningDayLabel(yesterday, now)).toBe('昨天')
    expect(listeningDayLabel(new Date(2026, 11, 20, 12, 0, 0).getTime(), now)).toBe('12月20日')
    expect(listeningDayLabel(new Date(2025, 11, 20, 12, 0, 0).getTime(), now)).toBe('2025-12-20')
    expect(listeningDayLabel(0, now)).toBe('时间未知'); expect(listeningTime(NaN)).toBe('--:--'); expect(listeningTime(today)).toBe('09:05')
  })
})

describe('listening history native ids', () => {
  it('strips provider prefixes without touching local ids or empty values', () => {
    expect(listeningNativeId({ itemId: 'ne:123', source: 'netease' })).toBe('123')
    expect(listeningNativeId({ itemId: 'bili:BV1abc', source: 'bilibili' })).toBe('BV1abc')
    expect(listeningNativeId({ itemId: 'local:0123', source: 'local' })).toBe('local:0123')
    expect(listeningNativeId({ itemId: 'ne:', source: 'netease' })).toBe('')
    expect(listeningNativeId({ itemId: '', source: 'netease' })).toBe('')
  })
})
