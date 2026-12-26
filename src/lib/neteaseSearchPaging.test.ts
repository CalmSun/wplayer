import { describe, expect, it } from 'vitest'
import { advanceSearchCursor, mergeNetEaseSearch, NE_SEARCH_FIRST_PAGE, NE_SEARCH_MORE_PAGE } from './neteaseSearchPaging'
import type { MediaItem } from '../api'
const song = (id: number): MediaItem => ({ id: 'ne:' + id, source: 'netease', kind: 'audio', title: 'song ' + id, subtitle: 'artist', durationMs: 1, badges: [] })
describe('NetEase song search pagination', () => {
  it('deduplicates appended pages and reports how many new IDs were added', () => {
    const r = mergeNetEaseSearch([song(1), song(2)], [song(2), song(3), song(3)])
    expect(r.rows.map((x) => x.id)).toEqual(['ne:1', 'ne:2', 'ne:3'])
    expect(r.added).toBe(1)
    expect(mergeNetEaseSearch([], [song(1)]).added).toBe(1)
  })
  it('advances offset by raw returned rows even when duplicates were filtered from the visible list', () => {
    // Requested 30 rows at offset 40, server returned 30 but 2 were duplicates: next offset is 70, not 68.
    const c = advanceSearchCursor(40, NE_SEARCH_MORE_PAGE, 30, 28)
    expect(c).toEqual({ offset: 70, done: false })
    expect(advanceSearchCursor(0, NE_SEARCH_FIRST_PAGE, 40, 40)).toEqual({ offset: 40, done: false })
  })
  it('stops on an empty page, a short page, or a page with no new IDs', () => {
    expect(advanceSearchCursor(280, NE_SEARCH_MORE_PAGE, 0, 0).done).toBe(true)
    expect(advanceSearchCursor(280, NE_SEARCH_MORE_PAGE, 12, 12)).toEqual({ offset: 292, done: true })
    expect(advanceSearchCursor(70, NE_SEARCH_MORE_PAGE, 30, 0).done).toBe(true)
    expect(advanceSearchCursor(0, NE_SEARCH_FIRST_PAGE, 40, 0).done).toBe(true)
  })
})

describe('NetEase search merge edge cases', () => {
  it('skips padded or empty ids in existing rows and does not mutate inputs', () => {
    const existing: any[] = [{ id: '  ', title: 'blank' }, { id: 'ne:1', title: 'a' }]
    const incoming: any[] = [{ id: ' ne:1 ', title: 'dup' }, { id: 'ne:2', title: 'b' }]
    const r = mergeNetEaseSearch(existing, incoming)
    expect(r.rows.map((x) => x.id)).toEqual(['ne:1', 'ne:2'])
    expect(r.added).toBe(1)
    expect(existing).toHaveLength(2)
  })
})
