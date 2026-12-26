/**
 * Merge one server page into an already visible comment list. Pagination offsets are tracked by
 * the raw rows consumed, never by visible row count, so duplicates or filtered entries cannot
 * cause later pages to be skipped.
 */
export function mergeCommentPage<T extends { id: string }>(existing: T[], incoming: T[]): { rows: T[]; fresh: T[] } {
  const seen = new Set(existing.map((c) => c.id))
  const fresh: T[] = []
  for (const c of incoming) {
    if (!c.id || seen.has(c.id)) continue
    seen.add(c.id)
    fresh.push(c)
  }
  return { rows: [...existing, ...fresh], fresh }
}

/** NetEase's offset is in raw server rows. Advance it by what the server returned, even when
 * some of those rows were already visible due to concurrent comment activity. */
export function advanceCommentOffset(current: number, rawPageLength: number): number {
  return Math.max(0, current) + Math.max(0, rawPageLength)
}

/** Append Bilibili reply/comment pages by numeric or string id, preserving order and skipping duplicates. */
export function concatUniqueCommentPage<T extends { id: number | string }>(existing: readonly T[], incoming: readonly T[]): T[] {
  const seen = new Set(existing.map((c) => String(c.id)))
  const out = [...existing]
  for (const c of incoming) {
    const key = String(c.id)
    if (!key || key === '0' || seen.has(key)) continue
    seen.add(key)
    out.push(c)
  }
  return out
}
