import type { MediaItem } from '@/api'

/** NetEase playlist recommendations/owned lists are rendered as cards but are containers, not playable tracks. */
export function isNeteasePlaylistContainer(item: Pick<MediaItem, 'id' | 'source'> | null | undefined): boolean {
  return !!item && item.source === 'netease' && item.id.startsWith('ne:pl:')
}
