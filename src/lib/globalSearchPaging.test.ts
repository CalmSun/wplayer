import { describe, expect, it } from 'vitest'
import { initialGlobalCursor, mergeSearchItems, nextCursorAfterBili, nextCursorAfterNetEase, nextNetEaseOffset, sourceError } from './globalSearchPaging'
import type { MediaItem } from '../api'
const item = (id: string): MediaItem => ({ id, source: id.startsWith('ne:') ? 'netease' : 'bilibili', kind: id.startsWith('bili:') ? 'video' : 'audio', title: id, subtitle: '', durationMs: 0, badges: [] })
describe('global search pagination helpers', () => {
  it('deduplicates appended items while keeping prior rows and order', () => {
    const a = mergeSearchItems([item('ne:1'), item('ne:2')], [item('ne:2'), item('ne:3'), item('ne:3')])
    expect(a.map((x) => x.id)).toEqual(['ne:1', 'ne:2', 'ne:3'])
    expect(mergeSearchItems([], [item('')]).length).toBe(0)
  })
  it('advances NetEase offset by raw returned rows and stops on short or duplicate pages', () => {
    expect(nextNetEaseOffset(0, 30, 30, 28)).toBe(30)
    expect(nextNetEaseOffset(30, 30, 30, 1)).toBe(60)
    expect(nextNetEaseOffset(60, 12, 30, 12)).toBe(null)
    expect(nextNetEaseOffset(60, 0, 30, 0)).toBe(null)
    expect(nextNetEaseOffset(60, 30, 30, 0)).toBe(null)
  })
  it('keeps one provider error independent from the other', () => {
    const keep = [item('bili:BV1')]
    expect(sourceError(keep, false, '')).toEqual({ results: keep, error: '' })
    expect(sourceError(keep, true, 'B 站搜索失败')).toEqual({ results: keep, error: 'B 站搜索失败' })
  })
  it('tracks independent first-page and subsequent cursors per provider', () => {
    let c = initialGlobalCursor()
    c = nextCursorAfterNetEase(c, 30, 30)
    expect(c.neOffset).toBe(30)
    c = nextCursorAfterNetEase(c, 8, 8)
    expect(c.neOffset).toBe(null)
    expect(c.biliNextPage).toBe(null)
    const b = nextCursorAfterBili(initialGlobalCursor(), 2, 240, 10)
    expect(b).toEqual({ neOffset: null, biliNextPage: 2, biliTotal: 240, biliTotalPages: 10 })
  })
})

describe('source-scoped search identity', () => {
  it('keeps an identical bare id from two different sources', () => {
    const ne: any = { id: '123', source: 'netease', title: '网易云歌曲' }
    const bili: any = { id: '123', source: 'bilibili', title: 'B站视频' }
    const merged = mergeSearchItems([ne], [ne, bili])
    expect(merged.map((x) => x.source)).toEqual(['netease', 'bilibili'])
    expect(mergeSearchItems(merged, [bili])).toHaveLength(2)
  })
})
