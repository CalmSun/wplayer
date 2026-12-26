import type { MediaItem } from '@/api'

export interface NetEaseSearchCursor { offset: number; done: boolean }

/** First page size and subsequent page size used by NetEaseView song search. */
export const NE_SEARCH_FIRST_PAGE = 40
export const NE_SEARCH_MORE_PAGE = 30

export function initialSearchCursor(): NetEaseSearchCursor { return { offset: 0, done: true } }

/** Merge a server page into the visible list, returning how many genuinely new IDs were added. */
export function mergeNetEaseSearch(existing: MediaItem[], incoming: MediaItem[]): { rows: MediaItem[]; added: number } {
  const validId = (item: MediaItem | null | undefined): string => typeof item?.id === 'string' ? item.id.trim() : ''
  const seen = new Set<string>()
  const rows: MediaItem[] = []
  for (const item of existing || []) {
    const id = validId(item)
    if (!id || seen.has(id)) continue
    seen.add(id); rows.push(item)
  }
  let added = 0
  for (const item of incoming || []) {
    const id = validId(item)
    if (!id || seen.has(id)) continue
    seen.add(id); rows.push(item); added += 1
  }
  return { rows, added }
}

/** Advance the server offset by the number of raw rows the server returned, not by the deduped
 * visible count. Stop on an empty page, a short page, or a page that added no new IDs (otherwise
 * a server repeating the same page would loop forever). */
export function advanceSearchCursor(offset: number, requested: number, rawCount: number, added: number): NetEaseSearchCursor {
  const next = Math.max(0, Math.trunc(offset)) + Math.max(0, Math.trunc(rawCount))
  if (rawCount <= 0 || rawCount < requested || added <= 0) return { offset: next, done: true }
  return { offset: next, done: false }
}
