/** NetEase audio quality preferences shared by playback, downloads, the NetEase page and Settings. */
export const NETEASE_QUALITY_OPTIONS = [
  { v: 'standard', l: '标准 128k' },
  { v: 'higher', l: '较高 192k' },
  { v: 'exhigh', l: '极高 320k' },
  { v: 'lossless', l: '无损 SQ' },
  { v: 'hires', l: 'Hi-Res' },
] as const
export type NeteaseQuality = typeof NETEASE_QUALITY_OPTIONS[number]['v']
export const DEFAULT_NETEASE_QUALITY: NeteaseQuality = 'exhigh'
export const NETEASE_QUALITY_STORAGE_KEY = 'wplayer.neteaseQuality'

/** Accept only known quality ids (trimmed, case-insensitive); missing or unknown values restore the 320k default. */
export function normalizeNeteaseQuality(value: unknown): NeteaseQuality {
  const text = typeof value === 'string' ? value.trim().toLowerCase() : ''
  return NETEASE_QUALITY_OPTIONS.some((o) => o.v === text) ? text as NeteaseQuality : DEFAULT_NETEASE_QUALITY
}

/** Read the persisted preference defensively; unavailable storage falls back to exhigh. */
export function readNeteaseQuality(storage?: Pick<Storage, 'getItem'>): NeteaseQuality {
  try { return normalizeNeteaseQuality((storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined))?.getItem(NETEASE_QUALITY_STORAGE_KEY)) } catch { return DEFAULT_NETEASE_QUALITY }
}

/** Normalise and persist a new preference, returning the value actually stored. */
export function writeNeteaseQuality(value: unknown, storage?: Pick<Storage, 'setItem'>): NeteaseQuality {
  const next = normalizeNeteaseQuality(value)
  try { (storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined))?.setItem(NETEASE_QUALITY_STORAGE_KEY, next) } catch { /* storage unavailable: keep the in-memory choice */ }
  return next
}
