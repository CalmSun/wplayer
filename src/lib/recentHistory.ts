import type { MediaItem } from '@/api'

/** In-memory recent-play entries kept by the player store; only the newest 30 are persisted. */
export const RECENT_HISTORY_LIMIT = 60

function finiteNonNegative(value: unknown): number | null {
  const n = Number(value)
  return Number.isFinite(n) && n >= 0 ? n : null
}

/** Validate one persisted entry and fill optional display fields without discarding richer valid metadata. */
function normalizeRecentItem(raw: unknown): MediaItem | null {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null
  const r = raw as Record<string, unknown>
  const id = typeof r.id === 'string' ? r.id.trim() : ''
  const source = r.source
  const kind = r.kind
  if (!id || (source !== 'local' && source !== 'netease' && source !== 'bilibili') || (kind !== 'audio' && kind !== 'video')) return null
  const title = typeof r.title === 'string' && r.title.trim() ? r.title : id
  const subtitle = typeof r.subtitle === 'string' ? r.subtitle : ''
  const durationMs = finiteNonNegative(r.durationMs) ?? 0
  const badges = Array.isArray(r.badges) ? r.badges.filter((b): b is string => typeof b === 'string') : []
  return { ...r, id, source, kind, title, subtitle, durationMs, badges } as MediaItem
}

function sanitizeList(raw: unknown, limit: number): MediaItem[] {
  if (!Array.isArray(raw) || !(limit > 0)) return []
  const out: MediaItem[] = []
  const seen = new Set<string>()
  for (const row of raw) {
    if (out.length >= limit) break
    const item = normalizeRecentItem(row)
    if (!item || seen.has(item.id)) continue
    seen.add(item.id)
    out.push(item)
  }
  return out
}

/** Parse persisted recent history defensively: malformed JSON, non-arrays, invalid rows and duplicates never reach the store. */
export function parseRecentHistory(raw: string | null | undefined, limit = RECENT_HISTORY_LIMIT): MediaItem[] {
  if (typeof raw !== 'string' || !raw.trim()) return []
  let data: unknown
  try { data = JSON.parse(raw) } catch { return [] }
  return sanitizeList(data, Math.floor(limit))
}

/** Return a new recent list with `item` first, existing id replaced, invalid rows removed and length capped. */
export function rememberRecentItem(history: unknown, item: MediaItem, limit = RECENT_HISTORY_LIMIT): MediaItem[] {
  const max = Number.isFinite(limit) && limit >= 1 ? Math.floor(limit) : RECENT_HISTORY_LIMIT
  const current = normalizeRecentItem(item)
  const safe = sanitizeList(history, max)
  if (!current) return safe
  return [current, ...safe.filter((h) => h.id !== current.id)].slice(0, max)
}
