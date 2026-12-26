import { describe, expect, it } from 'vitest'
import { nextOptimisticLike, toggleOptimisticLike } from './commentLikeState'
describe('optimistic comment like state', () => {
  it('toggles like state and clamps counts at zero', () => {
    expect(toggleOptimisticLike({ liked: false, count: 10 })).toEqual({ liked: true, count: 11 })
    expect(toggleOptimisticLike({ liked: true, count: 10 })).toEqual({ liked: false, count: 9 })
    expect(toggleOptimisticLike({ liked: true, count: 0 })).toEqual({ liked: false, count: 0 })
    expect(nextOptimisticLike({ liked: false, count: 0 }, false)).toEqual({ liked: false, count: 0 })
    expect(nextOptimisticLike({ liked: false, count: NaN }, true)).toEqual({ liked: true, count: 1 })
  })
})

describe('idempotent optimistic like transitions', () => {
  it('does not change the count when setting the same like state twice', () => {
    expect(nextOptimisticLike({ liked: true, count: 10 }, true)).toEqual({ liked: true, count: 10 })
    expect(nextOptimisticLike({ liked: false, count: 10 }, false)).toEqual({ liked: false, count: 10 })
    expect(nextOptimisticLike({ liked: true, count: 0 }, true)).toEqual({ liked: true, count: 0 })
  })
})
