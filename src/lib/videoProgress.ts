/**
 * Resume bookmarks for videos (local files and Bilibili archive/bangumi episodes).
 *
 * Stored in localStorage under a versioned key, kept small and sanitised on every read/write.
 * A bookmark only resumes when it is far enough from the start (>= 10 s) and not within the last
 * 30 s / last 2% of the video. Finished or nearly-finished videos therefore always restart cleanly.
 * Pure functions here make the policy unit-testable; player.ts owns throttled persistence.
 */
export interface VideoProgressEntry { positionMs: number; durationMs: number; updatedAt: number }
export type VideoProgressMap = Record<string, VideoProgressEntry>
export const VIDEO_PROGRESS_KEY = 'wplayer.videoProgress.v1'
export const VIDEO_RESUME_MIN_MS = 10_000
export const VIDEO_RESUME_TAIL_MS = 30_000
export const VIDEO_PROGRESS_MAX_ENTRIES = 120

function finiteNonNeg(v: unknown): number | null { const n = Number(v); return Number.isFinite(n) && n >= 0 ? n : null }

function normalizeEntry(raw: any): VideoProgressEntry | null {
  if (!raw || typeof raw !== 'object') return null
  const pos = finiteNonNeg(raw.positionMs)
  if (pos === null || pos <= 0) return null
  const dur = finiteNonNeg(raw.durationMs) ?? 0
  const at = finiteNonNeg(raw.updatedAt) ?? 0
  return { positionMs: Math.round(pos), durationMs: Math.round(dur), updatedAt: Math.round(at) }
}

/** Parse and sanitise a persisted map; malformed JSON or rows are dropped instead of throwing. */
export function parseVideoProgress(raw: string | null | undefined): VideoProgressMap {
  if (!raw) return {}
  let data: any
  try { data = JSON.parse(raw) } catch { return {} }
  if (!data || typeof data !== 'object' || Array.isArray(data)) return {}
  const rows: [string, VideoProgressEntry][] = []
  for (const [id, val] of Object.entries(data)) {
    if (!id || id.length > 300) continue
    const e = normalizeEntry(val)
    if (e) rows.push([id, e])
  }
  rows.sort((a, b) => b[1].updatedAt - a[1].updatedAt)
  const out: VideoProgressMap = {}
  for (const [id, e] of rows.slice(0, VIDEO_PROGRESS_MAX_ENTRIES)) out[id] = e
  return out
}

export function readVideoProgress(storage?: Pick<Storage, 'getItem'>): VideoProgressMap {
  try { return parseVideoProgress((storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined))?.getItem(VIDEO_PROGRESS_KEY)) } catch { return {} }
}

/** Persist a parsed, sorted, size-capped map so stale/invalid rows cannot accumulate in storage. */
export function saveVideoProgress(map: VideoProgressMap, storage?: Pick<Storage, 'setItem'>): void {
  try { (storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined))?.setItem(VIDEO_PROGRESS_KEY, JSON.stringify(parseVideoProgress(JSON.stringify(map)))) } catch { /* quota / unavailable storage: keep in-memory map */ }
}

/** Milliseconds to resume from, or 0 to start from the beginning. */
export function videoResumePositionMs(entry: VideoProgressEntry | null | undefined, fallbackDurationMs = 0): number {
  if (!entry) return 0
  const pos = finiteNonNeg(entry.positionMs) ?? 0
  const dur = (finiteNonNeg(entry.durationMs) && entry.durationMs > 0 ? entry.durationMs : finiteNonNeg(fallbackDurationMs)) ?? 0
  if (pos < VIDEO_RESUME_MIN_MS) return 0
  if (dur > 0) {
    if (pos >= dur) return 0
    if (pos >= dur - VIDEO_RESUME_TAIL_MS) return 0
    if (pos / dur >= 0.98) return 0
    return Math.round(pos)
  }
  return Math.round(pos)
}

/** Return a new map with this video's bookmark updated; removes it once playback reaches the end zone. */
export function applyVideoProgress(map: VideoProgressMap, id: string, positionMs: number, durationMs: number, now = Date.now()): VideoProgressMap {
  if (!id) return map
  const posRaw = finiteNonNeg(positionMs)
  if (posRaw === null || posRaw <= 0) return map
  const pos = Math.round(posRaw)
  const prev = map[id]
  let dur = finiteNonNeg(durationMs) ?? 0
  if (!(dur > 0) && prev && prev.durationMs > 0) dur = prev.durationMs
  dur = Math.round(dur)
  const nearEnd = dur > 0 && (pos >= dur - VIDEO_RESUME_TAIL_MS || pos / dur >= 0.98)
  if (nearEnd) {
    if (!prev) return map
    const copy = { ...map }; delete copy[id]; return copy
  }
  if (prev && prev.positionMs === pos && prev.durationMs === dur) return map
  let next: VideoProgressMap = { ...map, [id]: { positionMs: pos, durationMs: dur, updatedAt: Math.round(now) } }
  const keys = Object.keys(next)
  if (keys.length > VIDEO_PROGRESS_MAX_ENTRIES) {
    keys.sort((a, b) => next[b].updatedAt - next[a].updatedAt)
    const kept: VideoProgressMap = {}
    for (const k of keys.slice(0, VIDEO_PROGRESS_MAX_ENTRIES)) kept[k] = next[k]
    next = kept
  }
  return next
}

export function clearVideoProgressMap(): VideoProgressMap { return {} }

export function removeVideoProgress(map: VideoProgressMap, id: string): VideoProgressMap {
  if (!id || !(id in map)) return map
  const copy = { ...map }; delete copy[id]; return copy
}

/** Compact h:mm:ss / m:ss label for resume feedback. */
export function formatVideoResumeTime(ms: number): string {
  const total = Math.max(0, Math.floor((Number.isFinite(ms) ? ms : 0) / 1000))
  const h = Math.floor(total / 3600), m = Math.floor((total % 3600) / 60), s = total % 60
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}` : `${m}:${String(s).padStart(2, '0')}`
}
