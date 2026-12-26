import type { BiliViewPoint } from '@/api'

export interface VideoChapter { fromSec: number; toSec: number; content: string }

/** Keep only real chapters (kind 2, positive duration), ordered by start time. */
export function extractChapters(points: BiliViewPoint[]): VideoChapter[] {
  return (Array.isArray(points) ? points : [])
    .filter((p) => p && p.kind === 2 && Number.isFinite(p.fromSec) && Number.isFinite(p.toSec) && p.toSec > p.fromSec && p.fromSec >= 0 && typeof p.content === 'string' && p.content.trim().length > 0)
    .map((p) => ({ fromSec: p.fromSec, toSec: p.toSec, content: p.content.trim() }))
    .sort((a, b) => a.fromSec - b.fromSec)
}

/** Percentage position (0..100) of a time on the progress bar; 0 when duration is unknown. */
export function progressPercent(sec: number, durationMs: number): number {
  if (!(durationMs > 0) || !Number.isFinite(sec)) return 0
  return Math.min(100, Math.max(0, (sec * 1000 / durationMs) * 100))
}

/** Left offset and width (percent) of a chapter's bar segment on the timeline. */
export function chapterSpanPercent(ch: { fromSec: number; toSec: number; content?: string }, durationMs: number): { left: number; width: number } {
  if (!(Number.isFinite(durationMs) && durationMs > 0) || !ch || !Number.isFinite(ch.fromSec) || !Number.isFinite(ch.toSec)) return { left: 0, width: 0 }
  const totalSec = durationMs / 1000
  const left = Math.min(100, Math.max(0, (ch.fromSec / totalSec) * 100))
  const right = Math.min(100, Math.max(0, (ch.toSec / totalSec) * 100))
  return { left, width: Math.max(0, right - left) }
}

/** Index of the chapter containing positionMs, or -1 when outside every chapter. */
export function activeChapterIndex(chapters: VideoChapter[], positionMs: number): number {
  if (!Number.isFinite(positionMs)) return -1
  const t = Math.max(0, positionMs) / 1000
  return chapters.findIndex((c) => t >= c.fromSec && t < c.toSec)
}

export function fmtChapterTime(sec: number): string {
  const s = Math.max(0, Math.floor(sec))
  const h = Math.floor(s / 3600); const m = Math.floor((s % 3600) / 60); const ss = String(s % 60).padStart(2, '0')
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${ss}` : `${m}:${ss}`
}

export type ChapterNavigationDirection = 'previous' | 'next'

/**
 * Resolve the nearest meaningful chapter target on the timeline from local playhead state.
 * - `]` moves to the first chapter starting strictly after the playhead; null means already at/after the last chapter.
 * - `[` replays the current chapter when more than the opening tolerance has elapsed; within the opening seconds it goes to the previous chapter (null for the first chapter).
 * Chapters are sorted by start time; duplicate boundaries collapse so a key press always makes progress. Invalid rows are ignored.
 */
export function chapterNavigationTarget(chapters: readonly { fromSec: number; toSec?: number }[], positionMs: number, direction: ChapterNavigationDirection, restartToleranceMs = 3000): number | null {
  const valid = (Array.isArray(chapters) ? chapters : []).filter((ch) => ch && Number.isFinite(ch.fromSec) && ch.fromSec >= 0).slice().sort((a, b) => a.fromSec - b.fromSec)
  if (!valid.length) return null
  const starts: number[] = []
  for (const ch of valid) { const ms = Math.round(ch.fromSec * 1000); if (!starts.length || starts[starts.length - 1] !== ms) starts.push(ms) }
  const pos = positionMs === Number.POSITIVE_INFINITY ? Number.POSITIVE_INFINITY : Number.isFinite(positionMs) ? Math.max(0, Math.round(positionMs)) : 0
  if (direction === 'next') {
    const next = starts.find((ms) => ms > pos)
    return next === undefined ? null : next
  }
  if (direction !== 'previous') return null
  const tolerance = Number.isFinite(restartToleranceMs) ? Math.max(0, Math.min(9000, restartToleranceMs)) : 3000
  let current = -1
  for (let i = 0; i < starts.length; i++) { if (starts[i] <= pos) current = i; else break }
  if (current < 0) return starts[0] > 0 ? starts[0] : null
  if (pos - starts[current] >= tolerance) return starts[current]
  return current > 0 ? starts[current - 1] : null
}
