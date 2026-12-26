import { describe, expect, it, vi } from 'vitest'

// Keep the real player store parser under test; only the native bridge and library store are stubbed.
vi.mock('@/api', () => ({ isTauri: () => false, api: {}, listen: vi.fn(() => Promise.resolve(() => {})) }))
vi.mock('@/stores/library', () => ({ useLibraryStore: () => ({ neteaseAccount: null, biliNav: null }) }))
import { parseLrcText } from './player'
import { desktopLrcSweepRange, desktopLyricLines, withKaraokeFallback } from '@/lib/lyricTiming'

describe('local LRC timestamp detection', () => {
  it('treats a single line timestamped at exactly 00:00.00 as synced and delivers a sweepable desktop line', () => {
    const parsed = parseLrcText('[00:00.00]只有一句的定时歌词\n')
    expect(parsed.synced).toBe(true)
    expect(parsed.provider).toBe('local')
    expect(parsed.lines).toHaveLength(1)
    expect(parsed.lines[0]).toMatchObject({ startMs: 0, endMs: null, text: '只有一句的定时歌词' })
    const karaoke = withKaraokeFallback(parsed)
    expect(karaoke.lines[0].wordsEstimated).toBe(true)
    expect(karaoke.lines[0].words).toHaveLength(9)
    expect(karaoke.lines[0].endMs).toBeGreaterThan(0)
    const desktop = desktopLyricLines(karaoke)
    expect(desktop).toHaveLength(1)
    expect(desktop[0].words).toEqual([])
    expect(desktopLrcSweepRange(desktop[0], true)).toEqual({ startMs: 0, endMs: karaoke.lines[0].endMs })
  })

  it('keeps an LRC starting at zero and continuing with later timestamps synced', () => {
    const parsed = parseLrcText('[00:00.00]从零开始的第一句\n[00:08.00]第二句测试歌词\n')
    expect(parsed.synced).toBe(true)
    expect(parsed.lines.map((l) => [l.startMs, l.endMs, l.text])).toEqual([[0, 8000, '从零开始的第一句'], [8000, null, '第二句测试歌词']])
  })

  it('never marks metadata-only or untimed text as synced', () => {
    const parsed = parseLrcText('[ar:未知歌手]\n[ti:只有标题]\n没有时间戳的歌词\n')
    expect(parsed.synced).toBe(false)
    expect(parsed.lines).toEqual([])
    expect(desktopLyricLines(withKaraokeFallback(parsed))).toEqual([])
  })
})
