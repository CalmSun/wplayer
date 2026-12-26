/** Pure optimistic like-state transitions shared by comment like handlers, with exact rollback values. */
export interface OptimisticLike { liked: boolean; count: number }
export function nextOptimisticLike(current: OptimisticLike, next: boolean): OptimisticLike {
  const count = Math.max(0, Number.isFinite(Number(current.count)) ? Math.trunc(Number(current.count)) : 0)
  const target = Boolean(next)
  if (target === Boolean(current.liked)) return { liked: target, count }
  return { liked: target, count: Math.max(0, count + (target ? 1 : -1)) }
}
export function toggleOptimisticLike(current: OptimisticLike): OptimisticLike {
  return nextOptimisticLike(current, !current.liked)
}
