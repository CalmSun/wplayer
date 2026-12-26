import { ref } from 'vue'
import type { MediaItem } from '@/api'
import { isNeteasePlaylistContainer } from '@/lib/mediaContainers'

// Shared selection for lists that can contain NetEase songs mixed with local/Bilibili items.
// Only selectable (NetEase) IDs are retained, so navigating between pages never marks the wrong row.
export const dlPick = ref<Set<string>>(new Set())
// Keep the actual song objects for checked rows, including rows on other lists/tabs.
// IDs alone cannot be turned into downloadable items once the user leaves that list.
export const dlPickedItems = ref<Map<string, MediaItem>>(new Map())
export function dlKey(item: MediaItem): string { return String(item.nativeId ?? item.id.replace(/^ne:/, '')) }
export function dlSelectable(item: MediaItem): boolean {
  // Recommended-playlist cards also carry source 'netease' and a numeric nativeId, but they are
  // containers (id `ne:pl:<id>`), not downloadable songs. Never let them into the download selection.
  if (item.source !== 'netease' || item.kind !== 'audio' || isNeteasePlaylistContainer(item)) return false
  return Number(dlKey(item)) > 0
}
export function dlToggle(item: MediaItem): boolean {
  if (!dlSelectable(item)) return false
  const next = new Set(dlPick.value); const k = dlKey(item)
  if (next.has(k)) { next.delete(k); dlPickedItems.value.delete(k) } else { next.add(k); dlPickedItems.value.set(k, item) }
  dlPick.value = next; return true
}
export function dlClear() { dlPick.value = new Set(); dlPickedItems.value = new Map() }
export function dlPicked(): MediaItem[] { return Array.from(dlPickedItems.value.values()).filter(dlSelectable) }
export function dlSelected(items: MediaItem[]): MediaItem[] {
  const ids = dlPick.value
  return Array.from(new Map(items.filter((it) => dlSelectable(it) && ids.has(dlKey(it))).map((it) => [dlKey(it), it])).values())
}
