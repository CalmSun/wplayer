/** Display-sync (frame pacing) preferences accepted by the native mpv engine and exposed in the UI. */
export const VIDEO_SYNC_STORAGE_KEY = 'wplayer.videoSync'
export const VIDEO_SYNC_MODES = ['display-resample', 'display-resample-desync', 'audio'] as const
export type VideoSyncMode = typeof VIDEO_SYNC_MODES[number]
export const DEFAULT_VIDEO_SYNC: VideoSyncMode = 'display-resample'

/** Normalise stored or requested sync mode: known modes win (trimmed), everything else restores the high-frame-rate default. */
export function normalizeVideoSyncMode(value: unknown): VideoSyncMode {
  const text = typeof value === 'string' ? value.trim() : ''
  return (VIDEO_SYNC_MODES as readonly string[]).includes(text) ? text as VideoSyncMode : DEFAULT_VIDEO_SYNC
}

/** Read the persisted display-sync mode defensively so stale/unknown storage never reaches the store or native property call. */
export function readVideoSyncMode(storage?: Pick<Storage, 'getItem'>): VideoSyncMode {
  try { return normalizeVideoSyncMode((storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined))?.getItem(VIDEO_SYNC_STORAGE_KEY)) } catch { return DEFAULT_VIDEO_SYNC }
}
