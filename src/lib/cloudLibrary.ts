import type { CloudSong } from '@/api'

/** Page size used by the official cloud listing and the progressive loader. */
export const CLOUD_PAGE_SIZE = 200
/** Same safety ceiling as the old ne_cloud_all command (100 pages). */
export const CLOUD_MAX_PAGES = 100

export type CloudFilter = 'all' | 'sq' | 'mv' | 'vip'
export type CloudSort = 'recent' | 'oldest' | 'title' | 'artist' | 'largest'

export const CLOUD_SORT_OPTIONS: { value: CloudSort; label: string }[] = [
  { value: 'recent', label: '最近添加' },
  { value: 'oldest', label: '最早添加' },
  { value: 'title', label: '歌名 A→Z' },
  { value: 'artist', label: '歌手 A→Z' },
  { value: 'largest', label: '文件从大到小' },
]

/** Append a page while keeping each cloud song once (pages can overlap if the library changes mid-scan). */
export function mergeCloudPage(current: CloudSong[], incoming: CloudSong[]): CloudSong[] {
  const valid = (row: CloudSong | null | undefined): row is CloudSong => !!row && Number.isFinite(row.songId) && row.songId > 0
  // Existing rows are validated too: a malformed row already in the list must not be kept or block a valid later row.
  const seen = new Set<number>()
  const next: CloudSong[] = []
  for (const row of current || []) {
    if (!valid(row) || seen.has(row.songId)) continue
    seen.add(row.songId); next.push(row)
  }
  for (const row of incoming || []) {
    if (!valid(row) || seen.has(row.songId)) continue
    seen.add(row.songId); next.push(row)
  }
  return next
}

function badgeSet(row: CloudSong): Set<string> {
  return new Set((row.item.badges ?? []).map((b) => b.toUpperCase()))
}

export function cloudFilterCounts(rows: CloudSong[]): Record<CloudFilter, number> {
  const counts: Record<CloudFilter, number> = { all: rows.length, sq: 0, mv: 0, vip: 0 }
  for (const row of rows) {
    const badges = badgeSet(row)
    if (badges.has('SQ')) counts.sq += 1
    if (badges.has('MV')) counts.mv += 1
    if (badges.has('VIP')) counts.vip += 1
  }
  return counts
}

function searchText(row: CloudSong): string {
  return [row.item.title, row.item.subtitle, row.item.album ?? ''].join('\n').toLocaleLowerCase()
}

/** Filter the loaded cloud songs by badge and every whitespace-separated keyword (title, artist or album). */
export function filterCloudSongs(rows: CloudSong[], query: string, filter: CloudFilter): CloudSong[] {
  const tokens = String(query ?? '').trim().toLocaleLowerCase().split(/\s+/).filter(Boolean)
  return (rows || []).filter((row) => {
    if (!row || !row.item) return false
    if (filter !== 'all' && !badgeSet(row).has(filter.toUpperCase())) return false
    if (!tokens.length) return true
    const haystack = searchText(row)
    return tokens.every((token) => haystack.includes(token))
  })
}

/** Normalise seconds and milliseconds; missing / non-positive / impossible timestamps are unknown. */
export function cloudAddedMs(row: CloudSong): number | null {
  const raw = Number(row.addedAt)
  if (!Number.isFinite(raw) || raw <= 0) return null
  const ms = raw < 100_000_000_000 ? raw * 1000 : raw
  const date = new Date(ms)
  return Number.isNaN(date.getTime()) ? null : ms
}

const collator = new Intl.Collator('zh-CN', { numeric: true, sensitivity: 'base' })
function byText(a: string, b: string): number { return collator.compare(a || '', b || '') }
function byId(a: CloudSong, b: CloudSong): number { return a.songId - b.songId }

/** Return a sorted copy; unknown add-times always sort after known ones, regardless of direction. */
export function sortCloudSongs(rows: CloudSong[], sort: CloudSort): CloudSong[] {
  const copy = rows.slice()
  if (sort === 'recent' || sort === 'oldest') {
    const direction = sort === 'recent' ? -1 : 1
    copy.sort((a, b) => {
      const ta = cloudAddedMs(a); const tb = cloudAddedMs(b)
      if (ta === null && tb === null) return byId(a, b)
      if (ta === null) return 1
      if (tb === null) return -1
      return ta === tb ? byId(a, b) : (ta - tb) * direction
    })
  } else if (sort === 'title') {
    copy.sort((a, b) => byText(a.item.title, b.item.title) || byText(a.item.subtitle, b.item.subtitle) || byId(a, b))
  } else if (sort === 'artist') {
    copy.sort((a, b) => byText(a.item.subtitle, b.item.subtitle) || byText(a.item.title, b.item.title) || byId(a, b))
  } else if (sort === 'largest') {
    copy.sort((a, b) => (b.fileSize || 0) - (a.fileSize || 0) || byText(a.item.title, b.item.title) || byId(a, b))
  }
  return copy
}

export function formatCloudSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '—'
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let value = bytes; let unit = 0
  while (value >= 1024 && unit < units.length - 1) { value /= 1024; unit += 1 }
  if (unit === 0) return Math.round(value) + ' B'
  const decimals = value >= 100 ? 0 : value >= 10 ? 1 : 2
  return value.toFixed(decimals) + ' ' + units[unit]
}

/** Chinese local calendar date for the add timestamp; avoids locale-dependent slashes and invalid dates. */
export function formatCloudAdded(addedAt: number): string {
  if (!Number.isFinite(addedAt) || addedAt <= 0) return '—'
  const ms = addedAt < 100_000_000_000 ? addedAt * 1000 : addedAt
  const date = new Date(ms + 8 * 60 * 60 * 1000)
  if (Number.isNaN(date.getTime())) return '—'
  const pad = (n: number) => String(n).padStart(2, '0')
  return date.getUTCFullYear() + '-' + pad(date.getUTCMonth() + 1) + '-' + pad(date.getUTCDate())
}

export interface CloudStats { count: number; totalBytes: number; latestAdded: number; sq: number; mv: number; vip: number }
export function cloudStats(rows: CloudSong[]): CloudStats {
  const counts = cloudFilterCounts(rows)
  let totalBytes = 0; let latestAdded = 0
  for (const row of rows) {
    if (Number.isFinite(row.fileSize) && row.fileSize > 0) totalBytes += row.fileSize
    const added = cloudAddedMs(row)
    if (added !== null && added > latestAdded) latestAdded = added
  }
  return { count: rows.length, totalBytes, latestAdded, sq: counts.sq, mv: counts.mv, vip: counts.vip }
}
