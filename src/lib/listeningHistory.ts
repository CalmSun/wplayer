import type { ListeningEntry, MediaItem } from '@/api'

/** One row per completed listening session, newest first; checkpoint-only rows are not plays. */
export function countedListening(rows: ListeningEntry[]): ListeningEntry[] {
  return rows.filter((row) => row.counted && Number.isFinite(row.playedAt) && row.playedAt > 0).sort((a, b) => b.playedAt - a.playedAt || b.id - a.id)
}

export function listeningNativeId(row: Pick<ListeningEntry, 'itemId' | 'source'>): string {
  const id = String(row.itemId ?? '')
  if (!id) return ''
  if (row.source === 'netease' && id.startsWith('ne:')) return id.slice(3)
  if (row.source === 'bilibili' && id.startsWith('bili:')) return id.slice(5)
  return id
}

/** Convert a persisted snapshot into a playable media item without depending on today's library rows.
 *  `nativeId` is the bare provider id (e.g. `123`, `BV1abc`) so like/comment APIs never receive a `ne:`/`bili:` prefix. */
export function listeningToMedia(row: ListeningEntry): MediaItem {
  return {
    id: row.itemId, source: row.source, kind: row.kind, title: row.title, subtitle: row.subtitle, album: row.album ?? null,
    coverUrl: null, durationMs: row.durationMs, badges: row.source === 'local' ? ['播放记录'] : row.source === 'netease' ? ['网易云'] : ['哔哩哔哩'],
    nativeId: listeningNativeId(row), artists: row.subtitle ? [{ name: row.subtitle }] : [], localPath: undefined,
  }
}

/** Local items must resolve to a live library file: a journal snapshot never invents a local path. */
export function listeningPlayable(row: ListeningEntry, currentLocal: (id: string) => MediaItem | null | undefined): MediaItem | null {
  if (row.source === 'local') {
    const current = currentLocal(row.itemId)
    return current && current.kind === row.kind ? current : null
  }
  return listeningToMedia(row)
}

/** Compact local time for grouping; invalid/missing timestamps show an explicit placeholder. */
export function listeningDayLabel(ms: number, now = Date.now()): string {
  if (!Number.isFinite(ms) || ms <= 0) return '时间未知'
  const d = new Date(ms); if (Number.isNaN(d.getTime())) return '时间未知'
  const a = new Date(now); const day = (x: Date) => Date.UTC(x.getFullYear(), x.getMonth(), x.getDate()) / 86400000
  const delta = Math.floor(day(a) - day(d))
  if (delta === 0) return '今天'
  if (delta === 1) return '昨天'
  const pad = (n: number) => String(n).padStart(2, '0')
  return d.getFullYear() === a.getFullYear() ? (d.getMonth() + 1) + '月' + d.getDate() + '日' : d.getFullYear() + '-' + pad(d.getMonth() + 1) + '-' + pad(d.getDate())
}

export function listeningTime(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return '--:--'
  const d = new Date(ms); if (Number.isNaN(d.getTime())) return '--:--'
  return String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0')
}

export interface ListeningSummary { sessions: number; unique: number; days: number; topTrack: ListeningEntry | null }
/** Local-only listening stats, computed from the entries actually loaded; never called server history. */
export function listeningSummary(rows: ListeningEntry[]): ListeningSummary {
  const counted = countedListening(rows)
  const groups = new Map<string, { row: ListeningEntry; n: number }>()
  const days = new Set<string>()
  for (const row of counted) {
    const key = row.source + ':' + row.itemId
    const prev = groups.get(key); if (prev) prev.n += 1; else groups.set(key, { row, n: 1 })
    const d = new Date(row.playedAt); if (!Number.isNaN(d.getTime())) days.add(d.getFullYear() + '-' + d.getMonth() + '-' + d.getDate())
  }
  let topTrack: ListeningEntry | null = null; let max = 0
  for (const g of groups.values()) { if (g.n > max || (g.n === max && topTrack && g.row.playedAt > topTrack.playedAt)) { max = g.n; topTrack = g.row } }
  return { sessions: counted.length, unique: groups.size, days: days.size, topTrack }
}

/** Newest first with each item once (for replaying the recently played list). */
export function uniqueListeningMedia(rows: ListeningEntry[], currentLocal: (id: string) => MediaItem | null | undefined): MediaItem[] {
  const seen = new Set<string>(); const out: MediaItem[] = []
  for (const row of countedListening(rows)) {
    const key = row.source + ':' + row.itemId; if (seen.has(key)) continue
    const item = listeningPlayable(row, currentLocal); if (item) { seen.add(key); out.push(item) }
  }
  return out
}
