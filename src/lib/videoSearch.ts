import type { MediaItem } from '@/api'

/** Append newly returned video cards without duplicating IDs across pages or inside one page. */
export function mergeVideoResults(existing: MediaItem[], incoming: MediaItem[]): MediaItem[] {
  const validId = (item: MediaItem | null | undefined): string => {
    const id = typeof item?.id === 'string' ? item.id.trim() : ''
    return !id || id.endsWith(':') ? '' : id
  }
  const seen = new Set((existing || []).map(validId).filter(Boolean))
  const merged: MediaItem[] = []
  for (const item of existing || []) { if (validId(item)) merged.push(item) }
  for (const item of incoming || []) {
    const id = validId(item)
    if (!id || seen.has(id)) continue
    seen.add(id)
    merged.push(item)
  }
  return merged
}
