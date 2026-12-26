import { describe, expect, it } from 'vitest'
import { activeChapterIndex, chapterNavigationTarget, chapterSpanPercent, extractChapters, fmtChapterTime, progressPercent } from './chapters'
import type { BiliViewPoint } from '../api'
const pt = (kind: number, fromSec: number, toSec: number, content: string): BiliViewPoint => ({ kind, fromSec, toSec, content, imgUrl: '' })
describe('Bilibili video chapters', () => {
  it('extracts only valid chapters ordered by start time', () => {
    const rows = extractChapters([pt(2, 62, 149, '一个童星'), pt(1, 10, 20, '高能看点'), pt(2, 0, 62, '一个草根'), pt(2, 100, 100, '零时长'), pt(2, 5, 9, '   ')])
    expect(rows.map((r) => r.content)).toEqual(['一个草根', '一个童星'])
    expect(extractChapters([])).toEqual([])
  })
  it('maps chapter times to bounded percentages', () => {
    expect(progressPercent(0, 100_000)).toBe(0)
    expect(progressPercent(50, 100_000)).toBe(50)
    expect(progressPercent(200, 100_000)).toBe(100)
    expect(progressPercent(5, 0)).toBe(0)
    expect(chapterSpanPercent({ fromSec: 10, toSec: 20, content: 'x' }, 100_000)).toEqual({ left: 10, width: 10 })
    expect(chapterSpanPercent({ fromSec: 10, toSec: 20, content: 'x' }, 0)).toEqual({ left: 0, width: 0 })
  })
  it('finds the active chapter with half-open intervals and formats times', () => {
    const ch = extractChapters([pt(2, 0, 62, 'A'), pt(2, 62, 149, 'B')])
    expect(activeChapterIndex(ch, 0)).toBe(0)
    expect(activeChapterIndex(ch, 61_999)).toBe(0)
    expect(activeChapterIndex(ch, 62_000)).toBe(1)
    expect(activeChapterIndex(ch, 149_000)).toBe(-1)
    expect(fmtChapterTime(0)).toBe('0:00')
    expect(fmtChapterTime(62)).toBe('1:02')
    expect(fmtChapterTime(3661)).toBe('1:01:01')
  })
})

describe('chapter helpers non-finite guards', () => {
  it('drops chapters with non-finite times and clamps invalid spans', () => {
    const pts: any[] = [
      { kind:2, fromSec:0, toSec:NaN, content:'bad' },
      { kind:2, fromSec:Infinity, toSec:30, content:'bad2' },
      { kind:2, fromSec:10, toSec:20, content:'ok' },
    ]
    expect(extractChapters(pts).map((c) => c.content)).toEqual(['ok'])
    expect(chapterSpanPercent({ fromSec:NaN, toSec:10 }, 60_000)).toEqual({ left:0, width:0 })
    expect(activeChapterIndex(extractChapters(pts), NaN)).toBe(-1)
  })
})

describe('chapter keyboard navigation targets', () => {
  const rows = [{ fromSec: 12, toSec: 40 }, { fromSec: 0, toSec: 12 }, { fromSec: 40, toSec: 75 }, { fromSec: 90, toSec: 120 }]
  const ms = (sec: number) => Math.round(sec * 1000)
  it('moves forward to the next chapter start even across gaps and returns null at the last chapter or after it', () => {
    expect(chapterNavigationTarget(rows, 0, 'next')).toBe(ms(12))
    expect(chapterNavigationTarget(rows, 5_000, 'next')).toBe(ms(12))
    expect(chapterNavigationTarget(rows, 12_100, 'next')).toBe(ms(40))
    expect(chapterNavigationTarget(rows, 79_000, 'next')).toBe(ms(90))
    expect(chapterNavigationTarget(rows, 90_000, 'next')).toBeNull()
    expect(chapterNavigationTarget(rows, 130_000, 'next')).toBeNull()
  })
  it('replays the current chapter after its opening tolerance and jumps back one chapter within the opening window', () => {
    expect(chapterNavigationTarget(rows, 12_000, 'previous')).toBe(0)
    expect(chapterNavigationTarget(rows, 14_999, 'previous')).toBe(0)
    expect(chapterNavigationTarget(rows, 15_000, 'previous')).toBe(ms(12))
    expect(chapterNavigationTarget(rows, 39_800, 'previous')).toBe(ms(12))
    expect(chapterNavigationTarget(rows, 78_000, 'previous')).toBe(ms(40))
    expect(chapterNavigationTarget(rows, 90_000, 'previous')).toBe(ms(40))
    expect(chapterNavigationTarget(rows, 32_000, 'previous', 0)).toBe(ms(12))
    expect(chapterNavigationTarget(rows, 12_001, 'previous', 0)).toBe(ms(12))
    expect(chapterNavigationTarget(rows, 12_000, 'previous', 0)).toBe(ms(12))
    expect(chapterNavigationTarget(rows, 0, 'previous', 0)).toBe(0)
  })
  it('handles a first chapter starting later, non-finite playheads and empty or duplicate chapter lists without losing progress', () => {
    const late = [{ fromSec: 20, toSec: 40 }, { fromSec: 30, toSec: 35 }]
    expect(chapterNavigationTarget(late, 5_000, 'next')).toBe(ms(20))
    expect(chapterNavigationTarget(late, 5_000, 'previous')).toBe(ms(20))
    expect(chapterNavigationTarget(late, 20_000, 'previous')).toBeNull()
    expect(chapterNavigationTarget([{ fromSec: 10, toSec: 20 }, { fromSec: 10, toSec: 25 }, { fromSec: 25, toSec: 30 }], 10_500, 'previous')).toBeNull()
    expect(chapterNavigationTarget([{ fromSec: 10, toSec: 20 }, { fromSec: 10, toSec: 25 }, { fromSec: 25, toSec: 30 }], 19_000, 'previous')).toBe(ms(10))
    expect(chapterNavigationTarget([{ fromSec: 10, toSec: 20 }, { fromSec: 10, toSec: 25 }, { fromSec: 25, toSec: 30 }], 10_500, 'next')).toBe(ms(25))
    expect(chapterNavigationTarget([], 1_000, 'next')).toBeNull()
    expect(chapterNavigationTarget([{ fromSec: Number.NaN, toSec: 20 }, { fromSec: -1, toSec: 5 }], 1_000, 'previous')).toBeNull()
    expect(chapterNavigationTarget(rows, Number.NaN, 'next')).toBe(ms(12))
    expect(chapterNavigationTarget(rows, -10_000, 'next')).toBe(ms(12))
    expect(chapterNavigationTarget(rows, Number.POSITIVE_INFINITY, 'next')).toBeNull()
    expect(chapterNavigationTarget(rows, 50_000, 'previous', Number.NaN)).toBe(ms(40))
  })
})
