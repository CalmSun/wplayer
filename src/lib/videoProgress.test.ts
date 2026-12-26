import { describe, expect, it } from 'vitest'
import { applyVideoProgress, clearVideoProgressMap, formatVideoResumeTime, parseVideoProgress, readVideoProgress, removeVideoProgress, saveVideoProgress, VIDEO_PROGRESS_KEY, VIDEO_PROGRESS_MAX_ENTRIES, videoResumePositionMs } from './videoProgress'
const entry = (positionMs: number, durationMs = 600_000, updatedAt = 1) => ({ positionMs, durationMs, updatedAt })
describe('video resume policy', () => {
  it('resumes only meaningful middle positions and restarts near the end or when finished', () => {
    expect(videoResumePositionMs(null)).toBe(0)
    expect(videoResumePositionMs(entry(0))).toBe(0)
    expect(videoResumePositionMs(entry(9_999))).toBe(0)
    expect(videoResumePositionMs(entry(10_000))).toBe(10_000)
    expect(videoResumePositionMs(entry(120_000))).toBe(120_000)
    // Within 30 s of the known duration, or in the last 2%: restart from the beginning.
    expect(videoResumePositionMs(entry(570_000, 600_000))).toBe(0)
    expect(videoResumePositionMs(entry(600_000, 600_000))).toBe(0)
    expect(videoResumePositionMs(entry(98_500_000, 100_000_000))).toBe(0) // >= 98% of a long video
    expect(videoResumePositionMs(entry(98_000_100, 100_000_000))).toBe(0) // 98.0% boundary is also treated as finished
    expect(videoResumePositionMs(entry(50_000_000, 100_000_000))).toBe(50_000_000)
    // Missing saved duration can fall back to the item's known duration.
    expect(videoResumePositionMs(entry(20_000, 0), 600_000)).toBe(20_000)
    expect(videoResumePositionMs(entry(20_000, 0), 30_000)).toBe(0) // 25s is within tail of a 30s clip
    // Duration unknown: resume middle positions once past the minimum.
    expect(videoResumePositionMs(entry(15_000, 0))).toBe(15_000)
  })
  it('stores progress, removes near-end bookmarks, and returns the same map for no-op updates', () => {
    const empty = {}
    expect(applyVideoProgress(empty, 'local:a', 0, 600_000)).toBe(empty)
    expect(applyVideoProgress(empty, 'local:a', -5, 600_000)).toBe(empty)
    const one = applyVideoProgress(empty, 'local:a', 35_000, 600_000, 100)
    expect(one['local:a']).toEqual({ positionMs: 35_000, durationMs: 600_000, updatedAt: 100 })
    expect(applyVideoProgress(one, 'local:a', 35_000, 600_000, 200)).toBe(one)
    const two = applyVideoProgress(one, 'local:a', 40_000, 600_000, 200)
    expect(two['local:a'].positionMs).toBe(40_000)
    // Reaching the tail removes the bookmark so the next open starts at zero.
    const ended = applyVideoProgress(two, 'local:a', 580_000, 600_000, 300)
    expect(ended['local:a']).toBeUndefined()
    // An existing bookmark keeps its stored duration when the new poll has not measured duration yet.
    const stillKnown = applyVideoProgress(two, 'local:a', 45_000, 0, 300)
    expect(stillKnown['local:a'].durationMs).toBe(600_000)
    expect(removeVideoProgress(two, 'local:a')).toEqual({})
    expect(removeVideoProgress(two, 'missing')).toBe(two)
  })
  it('caps stored entries keeping the newest ones and survives bad persisted data', () => {
    let map = {} as Record<string, ReturnType<typeof entry>>
    for (let i = 0; i < VIDEO_PROGRESS_MAX_ENTRIES + 5; i++) map = applyVideoProgress(map, 'v' + i, 20_000, 600_000, i + 1)
    expect(Object.keys(map)).toHaveLength(VIDEO_PROGRESS_MAX_ENTRIES)
    expect(map.v0).toBeUndefined()
    expect(map['v' + (VIDEO_PROGRESS_MAX_ENTRIES + 4)]).toBeDefined()
    expect(parseVideoProgress('not json')).toEqual({})
    expect(parseVideoProgress('[]')).toEqual({})
    expect(parseVideoProgress(JSON.stringify({ a: { positionMs: 50_000, durationMs: 600_000 }, bad: { positionMs: -1 }, nope: 'x' }))).toEqual({ a: { positionMs: 50_000, durationMs: 600_000, updatedAt: 0 } })
    const store = new Map<string, string>([[VIDEO_PROGRESS_KEY, '{bad']])
    expect(readVideoProgress({ getItem: (k) => store.get(k) ?? null })).toEqual({})
    const localStorageLike = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v) } }
    saveVideoProgress({ x: entry(20_000) }, localStorageLike)
    expect(readVideoProgress(localStorageLike)).toEqual({ x: entry(20_000) })
    expect(() => saveVideoProgress({ x: entry(20_000) }, { setItem: () => { throw new Error('quota') } })).not.toThrow()
  })
  it('clears all bookmarks with an empty map and leaves storage sanitised', () => {
    const cleared = clearVideoProgressMap()
    expect(cleared).toEqual({})
    const store = new Map<string, string>([[VIDEO_PROGRESS_KEY, JSON.stringify({ a: entry(20_000) })]])
    const fake = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v) } }
    saveVideoProgress(cleared, fake)
    expect(readVideoProgress(fake)).toEqual({})
  })
  it('formats resume time labels', () => {
    expect(formatVideoResumeTime(0)).toBe('0:00')
    expect(formatVideoResumeTime(62_000)).toBe('1:02')
    expect(formatVideoResumeTime(3_661_000)).toBe('1:01:01')
    expect(formatVideoResumeTime(NaN)).toBe('0:00')
  })
})
