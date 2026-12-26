/** Persistent bookkeeping for NetEase preview clips that the native audio cache already stores as plain files. */
export const NETEASE_TRIAL_CACHE_STORAGE_KEY = 'wplayer.neteaseTrialCacheKeys'
const MAX_REMEMBERED_KEYS = 200

/** Read only real cache keys (track@quality@account); recover from malformed/legacy storage without throwing. */
export function parseNeteaseTrialCacheKeys(raw: string | null): string[] {
  if (!raw) return []
  try {
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    const keys = parsed.filter((key): key is string => typeof key === 'string' && key.trim().length > 0)
    return [...new Set(keys)].slice(-MAX_REMEMBERED_KEYS)
  } catch { return [] }
}

export function isRememberedTrialAudio(raw: string | null, cacheKey: string): boolean {
  return !!cacheKey && parseNeteaseTrialCacheKeys(raw).includes(cacheKey)
}

/** Remember only a successful trial stream; a full stream never becomes a trial, even if an older flag existed. */
export function rememberTrialAudio(raw: string | null, cacheKey: string, trial: boolean): string | null {
  if (!cacheKey) return null
  const keys = parseNeteaseTrialCacheKeys(raw)
  if (!trial) return keys.includes(cacheKey) ? JSON.stringify(keys.filter(key => key !== cacheKey)) : raw
  return JSON.stringify([...keys.filter(key => key !== cacheKey), cacheKey].slice(-MAX_REMEMBERED_KEYS))
}

/** Store the complete latest set so a later eviction never resurrects stale trial flags from an old value. */
export function rememberTrialAudioInStorage(storage: Pick<Storage, 'getItem' | 'setItem'> | undefined, cacheKey: string, trial: boolean): void {
  try {
    if (!storage || !cacheKey) return
    const raw = storage.getItem(NETEASE_TRIAL_CACHE_STORAGE_KEY)
    const next = rememberTrialAudio(raw, cacheKey, trial)
    if (next !== null && next !== raw) storage.setItem(NETEASE_TRIAL_CACHE_STORAGE_KEY, next)
  } catch { /* storage unavailable; playback must still work */ }
}

export function isRememberedTrialAudioInStorage(storage: Pick<Storage, 'getItem'> | undefined, cacheKey: string): boolean {
  try { return !!storage && isRememberedTrialAudio(storage.getItem(NETEASE_TRIAL_CACHE_STORAGE_KEY), cacheKey) } catch { return false }
}
