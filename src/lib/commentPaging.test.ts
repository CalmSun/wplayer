import { describe, expect, it } from 'vitest'
import { advanceCommentOffset, concatUniqueCommentPage, mergeCommentPage } from './commentPaging'

describe('paginated comment merging', () => {
  it('appends only new rows and keeps server order stable', () => {
    const existing = [{ id: 'a' }, { id: 'b' }]
    const result = mergeCommentPage(existing, [{ id: 'b' }, { id: 'c' }, { id: 'd' }])
    expect(result.rows.map((c) => c.id)).toEqual(['a', 'b', 'c', 'd'])
    expect(result.fresh.map((c) => c.id)).toEqual(['c', 'd'])
    expect(existing.map((c) => c.id)).toEqual(['a', 'b'])
  })
  it('skips empty ids and repeated ids inside the same page', () => {
    const result = mergeCommentPage([], [{ id: '' }, { id: 'x' }, { id: 'x' }, { id: 'y' }])
    expect(result.rows.map((c) => c.id)).toEqual(['x', 'y'])
  })
  it('advances offsets by raw server rows, not deduplicated visible rows', () => {
    // The old implementation used list.length: pinned hot rows inflated it and shifted every page.
    expect(advanceCommentOffset(0, 20)).toBe(20)
    // Page 2 returned 1 already-seen row and 19 fresh rows. Visible rows = 39, but the next offset is 40.
    const merged = mergeCommentPage([{ id: 'a' }], [{ id: 'a' }, { id: 'b' }])
    expect(merged.rows).toHaveLength(2)
    expect(advanceCommentOffset(20, 2)).toBe(22)
    expect(advanceCommentOffset(22, 0)).toBe(22)
    expect(advanceCommentOffset(-5, -2)).toBe(0)
  })
})

describe('Bilibili comment page concatenation', () => {
  it('appends new replies in order and skips duplicates without mutating input', () => {
    const first = [{ id: 1, content: 'a' }, { id: 2, content: 'b' }]
    const second = [{ id: 2, content: 'b' }, { id: 3, content: 'c' }, { id: 0, content: 'invalid' }]
    expect(concatUniqueCommentPage(first, second)).toEqual([{ id: 1, content: 'a' }, { id: 2, content: 'b' }, { id: 3, content: 'c' }])
    expect(first).toHaveLength(2)
    expect(concatUniqueCommentPage([], [])).toEqual([])
  })
})
