import { describe, expect, it } from 'vitest'
import { adjustDestinationAfterRemoval, filterQueue, filteredDragDestination, moveAfterCurrent, movedCurrentIndex, moveQueueItem, moveQueueItemToPlayNext, playNextDestination, queueSourceLabel, removeFromQueueIndex, visibleRowToQueueIndex, visibleStepDestination } from './queueTools'
const q = [
  { id: 'a', title: '晴天', subtitle: '周杰伦', album: '叶惠美', source: 'netease', kind: 'audio' },
  { id: 'b', title: 'Aurora Overture', subtitle: '声场实验室', album: '极夜漫游', source: 'local', kind: 'audio' },
  { id: 'c', title: '电影里的菜', subtitle: '影视飓风', album: null, source: 'bilibili', kind: 'video' },
]
describe('queue tools', () => {
  it('labels sources and filters by title, subtitle, album or source label', () => {
    expect(queueSourceLabel('netease')).toBe('网易云')
    expect(queueSourceLabel('bilibili')).toBe('B站')
    expect(queueSourceLabel('local')).toBe('本地')
    expect(queueSourceLabel(undefined)).toBe('未知')
    expect(filterQueue(q, '').map((r) => r.index)).toEqual([0, 1, 2])
    expect(filterQueue(q, '   ').map((r) => r.index)).toEqual([0, 1, 2])
    expect(filterQueue(q, 'aurora').map((r) => r.item.id)).toEqual(['b'])
    expect(filterQueue(q, '周杰伦').map((r) => r.item.id)).toEqual(['a'])
    expect(filterQueue(q, '极夜').map((r) => r.item.id)).toEqual(['b'])
    expect(filterQueue(q, 'b站').map((r) => r.item.id)).toEqual(['c'])
    expect(filterQueue(q, '不存在')).toEqual([])
  })
  it('chooses a play-next destination before playback and when the current item is last', () => {
    expect(playNextDestination(4, 2, -1)).toBe(0) // idle queue: selected item becomes head
    expect(playNextDestination(4, 0, -1)).toBe(-1)
    expect(playNextDestination(4, 1, 0)).toBe(-1) // already next
    expect(playNextDestination(4, 3, 0)).toBe(1)
    expect(playNextDestination(4, 2, 3)).toBe(0) // current last: wrap to head so it is next
    expect(playNextDestination(4, 0, 3)).toBe(-1) // already head -> next after wrap
    expect(playNextDestination(4, 1, 1)).toBe(-1) // current itself
    expect(playNextDestination(1, 0, -1)).toBe(-1)
    expect(playNextDestination(4, 4, -1)).toBe(-1)
    expect(playNextDestination(4, -1, -1)).toBe(-1)
  })
  it('keeps the same playing item selected when it or a neighbour is moved', () => {
    // moving current down one: item lands at to, current follows it
    expect(movedCurrentIndex(0, 1, 0)).toBe(1)
    expect(movedCurrentIndex(0, 3, 0)).toBe(3)
    // moving current up
    expect(movedCurrentIndex(3, 1, 3)).toBe(1)
    // moving an item from after current to before current shifts current right
    expect(movedCurrentIndex(3, 0, 1)).toBe(2)
    // moving an item from before current to after current shifts current left
    expect(movedCurrentIndex(0, 3, 1)).toBe(0)
    // unrelated moves leave current index unchanged
    expect(movedCurrentIndex(3, 4, 1)).toBe(1)
    expect(movedCurrentIndex(0, 1, 3)).toBe(3)
    expect(movedCurrentIndex(0, 0, 0)).toBe(0)
    expect(movedCurrentIndex(0, 1, -1)).toBe(-1)
    expect(adjustDestinationAfterRemoval(1, 3)).toBe(2)
    expect(adjustDestinationAfterRemoval(3, 1)).toBe(1)
  })
  it('moves queue items while preserving exact current index even with duplicate ids', () => {
    const dup = [
      { id: 'same', title: 'A' }, { id: 'same', title: 'B' }, { id: 'same', title: 'C' }, { id: 'same', title: 'D' },
    ]
    const down = moveQueueItem(dup, 2, 3, 2)
    expect(down?.queue.map((x) => x.title)).toEqual(['A', 'B', 'D', 'C'])
    expect(down?.currentIndex).toBe(3)
    const before = moveQueueItem(dup, 3, 0, 2)
    expect(before?.queue.map((x) => x.title)).toEqual(['D', 'A', 'B', 'C'])
    expect(before?.currentIndex).toBe(3)
    expect(moveQueueItem(dup, 1, 1, 2)).toBeNull()
    expect(moveQueueItem(dup, -1, 0, 2)).toBeNull()
    expect(moveQueueItem(dup, 0, 4, 2)).toBeNull()
    // play-next before current with duplicate ids lands immediately after the exact playing item
    const next = moveQueueItemToPlayNext(dup, 0, 2)
    expect(next?.queue.map((x) => x.title)).toEqual(['B', 'C', 'A', 'D'])
    expect(next?.currentIndex).toBe(1)
    expect(moveQueueItemToPlayNext(dup, 3, 2)).toBeNull()
    expect(moveQueueItemToPlayNext(dup, 2, 2)).toBeNull()
    // wrap when current is last
    const wrap = moveQueueItemToPlayNext(dup, 1, 3)
    expect(wrap?.queue.map((x) => x.title)).toEqual(['B', 'A', 'C', 'D'])
    expect(wrap?.currentIndex).toBe(3)
    expect(dup.map((x) => x.title)).toEqual(['A', 'B', 'C', 'D'])
  })
  it('removes a queued row while preserving the exact playing item index with duplicate ids', () => {
    const dup = [
      { id: 'same', title: 'A' }, { id: 'same', title: 'B' }, { id: 'same', title: 'C' },
    ]
    const before = removeFromQueueIndex(dup, 0, 2)
    expect(before?.queue.map((x) => x.title)).toEqual(['B', 'C'])
    expect(before?.currentIndex).toBe(1)
    const after = removeFromQueueIndex(dup, 2, 1)
    expect(after?.queue.map((x) => x.title)).toEqual(['A', 'B'])
    expect(after?.currentIndex).toBe(1)
    const current = removeFromQueueIndex(dup, 1, 1)
    expect(current?.queue.map((x) => x.title)).toEqual(['A', 'C'])
    expect(current?.currentIndex).toBe(1)
    expect(removeFromQueueIndex(dup, 3, 1)).toBeNull()
    expect(removeFromQueueIndex(dup, -1, 1)).toBeNull()
    expect(removeFromQueueIndex([], 0, -1)).toBeNull()
    expect(dup.map((x) => x.title)).toEqual(['A', 'B', 'C'])
  })
  it('maps a filtered drag target to the real queue index that preserves visible order', () => {
    const q = [
      { id: 'a', title: 'alpha 1' }, { id: 'b', title: 'beta' }, { id: 'c', title: 'alpha 2' }, { id: 'd', title: 'gamma' }, { id: 'e', title: 'alpha 3' }, { id: 'f', title: 'delta' },
    ]
    const filtered = filterQueue(q, 'alpha')
    expect(filtered.map((r) => r.index)).toEqual([0, 2, 4])
    // drag visible row 2 onto visible row 0 -> real index 0, visible order becomes [4, 0, 2]
    expect(filteredDragDestination(filtered, 2, 0)).toBe(0)
    // drag visible row 0 onto visible row 2 -> real index 4
    expect(filteredDragDestination(filtered, 0, 2)).toBe(4)
    // drag visible row 0 onto visible row 1 -> real index 2
    expect(filteredDragDestination(filtered, 0, 1)).toBe(2)
    expect(filteredDragDestination(filtered, 1, 1)).toBe(-1)
    expect(filteredDragDestination(filtered, -1, 0)).toBe(-1)
    expect(filteredDragDestination(filtered, 0, 3)).toBe(-1)
    expect(filteredDragDestination([], 0, 0)).toBe(-1)
  })
  it('steps to the adjacent visible filtered row instead of a hidden neighbour', () => {
    const q = [
      { id: 'a', title: 'alpha' }, { id: 'b', title: 'beta' }, { id: 'c', title: 'alpha 2' }, { id: 'd', title: 'delta' }, { id: 'e', title: 'alpha 3' },
    ]
    const filtered = filterQueue(q, 'alpha')
    expect(filtered.map((r) => r.index)).toEqual([0, 2, 4])
    expect(visibleStepDestination(filtered, 0, 1)).toBe(2)
    expect(visibleStepDestination(filtered, 0, -1)).toBe(-1)
    expect(visibleStepDestination(filtered, 1, -1)).toBe(0)
    expect(visibleStepDestination(filtered, 1, 1)).toBe(4)
    expect(visibleStepDestination(filtered, 2, 1)).toBe(-1)
    expect(visibleStepDestination(filtered, -1, 1)).toBe(-1)
    expect(visibleStepDestination(filtered, 3, 1)).toBe(-1)
  })
  it('maps a visible filtered row position back to the real queue index for drag reorder', () => {
    const filtered = filterQueue(q, 'b站')
    expect(filtered.map((r) => r.index)).toEqual([2])
    expect(visibleRowToQueueIndex(filtered, 0)).toBe(2)
    expect(visibleRowToQueueIndex(filtered, 1)).toBe(-1)
    expect(visibleRowToQueueIndex(filtered, -1)).toBe(-1)
    expect(visibleRowToQueueIndex(filtered, 0.5)).toBe(-1)
    const all = filterQueue(q, '')
    expect(visibleRowToQueueIndex(all, 2)).toBe(2)
    expect(visibleRowToQueueIndex([], 0)).toBe(-1)
  })
  it('computes play-next destination after the current item and rejects invalid moves', () => {
    expect(moveAfterCurrent(q, 2, 0)).toBe(1)
    expect(moveAfterCurrent(q, 1, 0)).toBe(1)
    expect(moveAfterCurrent(q, 0, 0)).toBe(-1)
    expect(moveAfterCurrent(q, 0, 2)).toBe(-1) // current is last: no item after current; caller may choose end?
    expect(moveAfterCurrent(q, -1, 0)).toBe(-1)
    expect(moveAfterCurrent(q, 3, 0)).toBe(-1)
  })
})

describe('filtered drag destination bounds', () => {
  it('allows dropping at the final shortened-queue position when dragging to the last visible row', () => {
    const filtered = [{ item: { id: 'a', title: 'A' }, index: 0 }, { item: { id: 'b', title: 'B' }, index: 1 }, { item: { id: 'c', title: 'C' }, index: 2 }]
    expect(filteredDragDestination(filtered, 0, 2, 3)).toBe(2)
    expect(filteredDragDestination(filtered, 1, 2, 3)).toBe(2)
    expect(filteredDragDestination(filtered, 2, 0, 3)).toBe(0)
    expect(filteredDragDestination(filtered, 0, 0, 3)).toBe(-1)
  })

  it('actually moves items onto the last visible slot for full and sparse filtered queues', () => {
    const full = filterQueue([{ id: 'a', title: 'A' }, { id: 'b', title: 'B' }, { id: 'c', title: 'C' }, { id: 'd', title: 'D' }, { id: 'e', title: 'E' }], '')
    const fullSource = visibleRowToQueueIndex(full, 0)
    const fullTarget = filteredDragDestination(full, 0, 4, full.length)
    expect(fullTarget).toBe(4)
    expect(moveQueueItem(full.map((r) => r.item), fullSource, fullTarget, 0)?.queue.map((x) => x.title)).toEqual(['B', 'C', 'D', 'E', 'A'])
    const fullItems = ['H0', 'H1', 'H2', 'B', 'D'].map((title, index) => ({ id: 'q' + index, title }))
    const sparse = [{ item: fullItems[3], index: 3 }, { item: fullItems[4], index: 4 }]
    expect(filteredDragDestination(sparse, 0, 1, 5)).toBe(4)
    expect(filteredDragDestination(sparse, 1, 0, 5)).toBe(3)
    const down = moveQueueItem(fullItems, sparse[0].index, filteredDragDestination(sparse, 0, 1, 5), 1)
    expect(down?.queue.map((x) => x.title)).toEqual(['H0', 'H1', 'H2', 'D', 'B'])
    expect(down?.currentIndex).toBe(1)
  })
})
