import type { MediaItem } from '@/api'

export const NE_SEARCH_PAGE_SIZE = 30
export const BILI_SEARCH_PAGE_SIZE = 24

export function searchItemKey(item: Pick<MediaItem, 'source' | 'id'>): string {
  const id = String(item?.id ?? '').trim()
  return id ? `${item.source}:${id}` : ''
}

/** Merge search pages by source-scoped id (two providers can reuse the same bare numeric id). */
export function mergeSearchItems(existing: MediaItem[], incoming: MediaItem[]): MediaItem[] {
  const seen = new Set(existing.map(searchItemKey).filter(Boolean))
  const out = [...existing]
  for (const item of incoming) {
    const key = searchItemKey(item)
    if (!key || seen.has(key)) continue
    seen.add(key); out.push(item)
  }
  return out
}

/// Advance a NetEase offset by the number of items the server actually returned, not by the
/// requested page size. Stop when the server returns an empty page, fewer rows than requested,
/// or only rows already present on earlier pages (otherwise a server that repeats page 1 would
/// loop forever).
export function nextNetEaseOffset(currentOffset: number, rawCount: number, pageSize: number, addedCount: number): number | null {
  if (rawCount <= 0 || addedCount <= 0) return null
  const next = Math.max(0, Math.trunc(currentOffset)) + Math.trunc(rawCount)
  return rawCount < pageSize ? null : next
}

/// Append error into only the requested source while preserving the other source's error/result.
export function sourceError<T>(results: T[], failed: boolean, message: string): { results: T[]; error: string } {
  return failed ? { results, error: message } : { results, error: '' }
}

export interface GlobalPageCursor {
  neOffset: number | null
  biliNextPage: number | null
  biliTotal: number
  biliTotalPages: number
}
export function initialGlobalCursor(): GlobalPageCursor {
  return { neOffset: null, biliNextPage: null, biliTotal: 0, biliTotalPages: 0 }
}

/// Advance the NetEase cursor after a page. `prev.neOffset` is the offset we just read;
/// null means this was the first page (read at offset 0). A short first page means no more
/// pages; a full page with at least one new ID earns the next offset.
export function nextCursorAfterNetEase(prev: GlobalPageCursor, rawCount: number, addedCount: number): GlobalPageCursor {
  const readOffset = prev.neOffset ?? 0
  return { ...prev, neOffset: nextNetEaseOffset(readOffset, rawCount, 30, addedCount) }
}
export function nextCursorAfterBili(prev: GlobalPageCursor, nextPage: number | null, total: number, totalPages: number): GlobalPageCursor {
  return { ...prev, biliNextPage: nextPage, biliTotal: total, biliTotalPages: totalPages }
}
