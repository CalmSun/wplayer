import { describe, expect, it } from 'vitest'
import type { CloudSong, MediaItem } from '@/api'
import { CLOUD_PAGE_SIZE, mergeCloudPage, filterCloudSongs, sortCloudSongs, cloudFilterCounts, cloudStats, cloudAddedMs, formatCloudSize, formatCloudAdded } from './cloudLibrary'

function row(id: number, title: string, artist: string, extra: Partial<CloudSong> = {}, item: Partial<MediaItem> = {}): CloudSong {
  return { songId: id, fileName: 'song_' + id + '.flac', fileSize: 20 * 1024 * 1024, addedAt: 1_780_000_000_000 + id, ...extra, item: { id: 'ne:' + id, source: 'netease', kind: 'audio', title, subtitle: artist, album: '', durationMs: 180000, badges: ['云盘'], ...item } }
}

describe('cloud library helpers', () => {
  it('merges pages by song id, preserves first occurrence and ignores malformed/duplicate rows', () => {
    const a = row(1, '果实', '陈粒'); const b = row(2, '两难', '加木')
    const merged = mergeCloudPage([a], [a, b, { ...b, item: { ...b.item, title: '重复的旧标题' } }, { ...b, songId: 0 }, { ...b, songId: Number.NaN }])
    expect(merged.map((r) => r.songId)).toEqual([1, 2]); expect(merged[1].item.title).toBe('两难')
    expect(CLOUD_PAGE_SIZE).toBe(200)
  })
  it('counts badge filters from real badge lists and combines with case-insensitive multi-token search across title, artist and album', () => {
    const rows = [row(1, '果实', '陈粒', {}, { badges: ['云盘', 'SQ'] }), row(2, 'Live 现场', '张碧晨 / 徐佳莹', {}, { badges: ['SQ', 'VIP', 'MV', '云盘'], album: '天赐的声音 第六季' }), row(3, '江南游记', '双笙', {}, { badges: ['云盘'] })]
    expect(cloudFilterCounts(rows)).toEqual({ all: 3, sq: 2, mv: 1, vip: 1 })
    // 'sq' is a quality filter, not a song/artist/album keyword; the search box has no hidden badge terms.
    expect(filterCloudSongs(rows, '  sq ', 'sq')).toEqual([])
    expect(filterCloudSongs(rows, '天赐 徐佳莹', 'all').map((r) => r.songId)).toEqual([2])
    expect(filterCloudSongs(rows, '天赐 徐佳莹', 'sq').map((r) => r.songId)).toEqual([2])
    expect(filterCloudSongs(rows, '天赐 徐佳莹', 'vip').map((r) => r.songId)).toEqual([2])
    expect(filterCloudSongs(rows, '天赐', 'mv').map((r) => r.songId)).toEqual([2])
    expect(filterCloudSongs(rows, '不存在的关键词', 'all')).toEqual([])
    expect(filterCloudSongs(rows, '', 'all').map((r) => r.songId)).toEqual([1, 2, 3])
  })
  it('sorts by add time both ways with unknown timestamps always last, then deterministically by id', () => {
    const rows = [row(3, 'C', 'c', { addedAt: 0 }), row(1, 'A', 'a', { addedAt: 1700000000 }), row(2, 'B', 'b', { addedAt: 1700000001 }), row(4, 'D', 'd', { addedAt: 0 }), row(5, 'E', 'e', { addedAt: 1700000001 })]
    expect(sortCloudSongs(rows, 'recent').map((r) => r.songId)).toEqual([2, 5, 1, 3, 4])
    expect(sortCloudSongs(rows, 'oldest').map((r) => r.songId)).toEqual([1, 2, 5, 3, 4])
    expect(rows.map((r) => r.songId)).toEqual([3, 1, 2, 4, 5])
    expect(sortCloudSongs([row(2, 'Track 10', '乙'), row(1, 'Track 2', '甲')], 'title').map((r) => r.songId)).toEqual([1, 2])
  })
  it('sorts artist and largest file size with tie breakers', () => {
    const rows = [row(1, 'b', '甲', { fileSize: 100 }), row(2, 'a', '乙', { fileSize: 300 }), row(3, 'c', '甲', { fileSize: 300 }), row(4, 'a', '丙', { fileSize: 0 })]
    expect(sortCloudSongs(rows, 'largest').map((r) => r.songId)).toEqual([2, 3, 1, 4])
    // Verify ordering with the actual locale collator instead of assuming codepoint order for Chinese names.
    const expected = ['甲', '乙', '丙'].sort(new Intl.Collator('zh-CN', { numeric: true, sensitivity: 'base' }).compare).flatMap((name) => rows.filter((r) => r.item.subtitle === name).sort((a, b) => a.item.title.localeCompare(b.item.title)).map((r) => r.songId))
    expect(sortCloudSongs(rows, 'artist').map((r) => r.songId)).toEqual(expected)
    expect(sortCloudSongs(rows, 'artist').map((r) => r.songId)).not.toEqual(sortCloudSongs(rows, 'largest').map((r) => r.songId))
  })
  it('handles seconds, milliseconds and invalid dates; formats byte sizes and dates', () => {
    expect(cloudAddedMs(row(1, 'a', 'b', { addedAt: 1700000000 }))).toBe(1700000000000)
    expect(cloudAddedMs(row(1, 'a', 'b', { addedAt: 0 }))).toBeNull()
    expect(cloudAddedMs(row(1, 'a', 'b', { addedAt: -1 }))).toBeNull()
    expect(cloudAddedMs(row(1, 'a', 'b', { addedAt: Number.NaN }))).toBeNull()
    expect(formatCloudSize(0)).toBe('—'); expect(formatCloudSize(1024)).toBe('1.00 KB'); expect(formatCloudSize(52_428_800)).toBe('50.0 MB'); expect(formatCloudSize(1024 ** 3)).toBe('1.00 GB')
    expect(formatCloudAdded(0)).toBe('—'); expect(formatCloudAdded(1700000000)).toBe('2023-11-15')
    const stats = cloudStats([row(1, 'a', 'b', { fileSize: 1000, addedAt: 1700000000 }, { badges: ['SQ'] }), row(2, 'c', 'd', { fileSize: 0, addedAt: 1700000500000 }, { badges: ['VIP'] })])
    expect(stats).toEqual({ count: 2, totalBytes: 1000, latestAdded: 1700000500000, sq: 1, mv: 0, vip: 1 })
  })
})

describe('cloud library defensive merge and filter', () => {
  it('drops malformed existing rows and tolerates null queries', () => {
    const good = row(2, '两难', '加木')
    const bad = { ...good, songId: NaN, item: { ...good.item, title: 'bad' } }
    const merged = mergeCloudPage([bad as any, good], [good, { ...good, item: { ...good.item, title: 'dup' } }])
    expect(merged.map((r) => r.songId)).toEqual([2])
    expect(merged[0].item.title).toBe('两难')
    expect(filterCloudSongs([good], null as any, 'all')).toHaveLength(1)
    expect(filterCloudSongs([good, { songId: 3 } as any], '', 'all')).toHaveLength(1)
  })
})
