import type { MediaItem, OpenedMedia } from '@/api'

/** Choose the first opened OS file to start playing. Videos win over audio; library order is preserved. */
export function firstOpenedItem(imported: OpenedMedia, videoToItem: (v: OpenedMedia['videos'][number]) => MediaItem, trackToItem: (t: OpenedMedia['tracks'][number]) => MediaItem): MediaItem | null {
  if (imported.videos.length) return videoToItem(imported.videos[0])
  if (imported.tracks.length) return trackToItem(imported.tracks[0])
  return null
}

/** Human-readable result after importing OS-opened files. */
export function openedFilesToast(imported: OpenedMedia): { text: string; kind: 'info' | 'success' | 'error' } {
  const videos = imported.videos.length, tracks = imported.tracks.length
  if (!videos && !tracks) return { text: '无法打开所选文件：仅支持常见音频与视频格式', kind: 'error' }
  if (videos + tracks > 1) return { text: `已打开 ${videos + tracks} 个媒体文件，先播放第 1 个`, kind: 'info' }
  return { text: '', kind: 'success' }
}
