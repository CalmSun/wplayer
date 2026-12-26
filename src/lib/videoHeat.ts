import type { BiliViewPoint, Danmaku } from '@/api'
import type { VideoChapter } from './chapters'


/**
 * High-energy overlay helpers inspired by PiliPlus's public “高能进度条 / 高能看点” behaviour.
 * - The documented official PBP trend endpoints (bvc.bilivideo.com/pbp/data, api.bilibili.com/pbp/data)
 *   answered 404 HTML to our anonymous requests this round, so we never pretend to show official
 *   data: the curve is explicitly a LOCAL approximation from the already fetched public danmaku list.
 * - Official highlight moments (`view_points` type 1) ARE available on some videos; they are shown
 *   separately from chapters (`type 2`) and are never mixed into that list.
 */
export interface HeatPoint { /** 0..1 of the video duration. */ x: number; /** 0..1 relative density. */ y: number; count: number }
export interface HeatCurve { points: HeatPoint[]; bucketMs: number; bucketCount: number; maxCount: number; totalValid: number }
export interface HeatPeak { atMs: number; count: number; ratio: number }

export const HEAT_CURVE_BUCKETS = 72
/** Minimum peak share of all danmaku before a curve is drawn: a burst of 2 messages in an otherwise empty video is noise, not a heat map. */
export const HEAT_MIN_PEAK_SHARE = 0.02

/**
 * Group valid danmaku timestamps into fixed time buckets and normalise them to a 0..1 curve.
 * Returns null when the data cannot form a meaningful shape (no duration, fewer than two non-empty
 * buckets, or a peak too weak compared to the total) so the bar falls back to its plain track.
 */
export function buildDanmakuHeatCurve(danmaku: Pick<Danmaku, 'timeMs'>[], durationMs: number, buckets = HEAT_CURVE_BUCKETS): HeatCurve | null {
  if (!(durationMs > 0) || !Number.isFinite(durationMs) || !Array.isArray(danmaku)) return null
  const requested = Number.isFinite(buckets) ? Math.floor(buckets) : HEAT_CURVE_BUCKETS
  const n = Math.max(2, Math.min(240, requested))
  const counts = new Array<number>(n).fill(0)
  let valid = 0
  for (const d of danmaku) {
    const t = Number(d?.timeMs)
    if (!Number.isFinite(t) || t < 0 || t >= durationMs) continue
    const i = Math.min(n - 1, Math.floor((t / durationMs) * n))
    counts[i] += 1; valid += 1
  }
  if (valid < 2) return null
  const maxCount = Math.max(...counts)
  if (!(maxCount > 0) || counts.filter((c) => c > 0).length < 2) return null
  // A tiny peak among very sparse messages (e.g. 2 out of 100) is densely normalised noise; require a minimal share.
  if (valid >= 20 && maxCount / valid < HEAT_MIN_PEAK_SHARE) return null
  const points: HeatPoint[] = counts.map((count, i) => ({ x: i / (n - 1), y: count / maxCount, count }))
  return { points, bucketMs: durationMs / n, bucketCount: n, maxCount, totalValid: valid }
}

/** Closed SVG area path in a fixed viewBox from the heat curve. */
export function heatCurvePath(curve: HeatCurve | null, width = 100, height = 20): string {
  if (!curve || !curve.points.length) return ''
  const pts = curve.points.map((p) => `${(p.x * width).toFixed(2)} ${(height - p.y * height).toFixed(2)}`)
  return `M0 ${height} L${pts.join(' L')} L${width} ${height} Z`
}

/** Strongest non-empty buckets, returned in chronological order for the jump list. */
export function topHeatBuckets(curve: HeatCurve | null, limit = 5): HeatPeak[] {
  if (!curve) return []
  return curve.points
    .map((p, i) => ({ atMs: Math.round(i * curve.bucketMs), count: p.count, ratio: p.y }))
    .filter((p) => p.count > 0)
    .sort((a, b) => b.count - a.count || a.atMs - b.atMs)
    .slice(0, Math.max(1, Math.floor(limit)))
    .sort((a, b) => a.atMs - b.atMs)
}

/**
 * Extract Bilibili `view_points` rows with type 1 (high-energy highlight moments), sorted by time.
 * These are server-provided highlight snippets; they are distinct from type 2 chapters and never mixed in.
 * When a duration is given, rows starting at/after the end are dropped and the last range is clamped to it.
 */
export interface HighlightMoment extends VideoChapter { /** Safe https thumbnail URL from view_points.imgUrl, or '' when absent/unsafe. */ imgUrl: string }

/**
 * Only allow plain https image URLs for the optional highlight preview; protocol-relative URLs are
 * upgraded to https and anything else (javascript:, data:, relative, http) is dropped.
 */
export function safeHighlightImageUrl(raw: string | undefined | null): string {
  let s = String(raw ?? '').trim()
  if (!s) return ''
  if (s.startsWith('//')) s = 'https:' + s
  if (s.startsWith('http://')) s = 'https://' + s.slice(7)
  if (!/^https:\/\/[^\s"'<>]+$/i.test(s)) return ''
  return s
}

/**
 * Extract Bilibili `view_points` rows with type 1 (high-energy highlight moments), sorted by time.
 * These are server-provided highlight snippets; they are distinct from type 2 chapters and never mixed in.
 * When a duration is given, rows starting at/after the end are dropped and the last range is clamped to it.
 * The optional thumbnail URL is sanitised to https-only; callers fetch it through the existing image proxy.
 */
export function extractHighlights(points: BiliViewPoint[], durationMs = 0): HighlightMoment[] {
  const out = (Array.isArray(points) ? points : [])
    .filter((p) => p && p.kind === 1 && Number.isFinite(p.fromSec) && Number.isFinite(p.toSec) && p.fromSec >= 0 && p.toSec > p.fromSec && typeof p.content === 'string' && p.content.trim().length > 0)
    .map((p) => ({ fromSec: p.fromSec, toSec: p.toSec, content: p.content.trim(), imgUrl: safeHighlightImageUrl(p.imgUrl) }))
    .sort((a, b) => a.fromSec - b.fromSec)
  if (Number.isFinite(durationMs) && durationMs > 0) {
    const maxSec = durationMs / 1000
    return out.filter((p) => p.fromSec < maxSec).map((p) => ({ ...p, toSec: Math.max(p.fromSec, Math.min(p.toSec, maxSec)) }))
  }
  return out
}
