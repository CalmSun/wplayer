// Pure presentation/state helpers for NetEase audio downloads. Kept independent of Vue/Tauri
// so outcome wording and stale-event handling can be verified without a live network account.
import type { BatchDownloadResult, DownloadLyricsStatus, DownloadProgress, SavedDownload } from '@/api'

export interface DownloadOutcomeCopy { text: string; kind: 'success' | 'info' | 'error' }
export interface BatchProgressState {
  done: number; total: number; ok: number; failed: number; current: string; cancelled?: boolean; interrupted?: boolean;
  lyricsSaved: number; lyricsNone: number; lyricsFailed: number;
}
export function emptyBatchState(total = 0, current = ''): BatchProgressState {
  return { done: 0, total, ok: 0, failed: 0, current, lyricsSaved: 0, lyricsNone: 0, lyricsFailed: 0, cancelled: false, interrupted: false }
}
/** Status-bar wording from actual per-item outcomes; never assumes lyrics were saved. */
export function batchStateLabel(state: BatchProgressState, busy: boolean): string {
  if (busy) return '正在下载 ' + state.done + ' / ' + state.total + '：' + state.current
  if (state.interrupted) return '下载未能完成，结果未确认；已保留原勾选，请先检查下载目录'
  const parts: string[] = ['音频已保存 ' + state.ok + ' 首']
  if (state.lyricsSaved) parts.push('歌词已保存 ' + state.lyricsSaved + ' 首')
  if (state.lyricsNone) parts.push('未提供歌词 ' + state.lyricsNone + ' 首')
  if (state.lyricsFailed) parts.push('歌词保存失败 ' + state.lyricsFailed + ' 首')
  if (state.failed) parts.push('音频下载失败 ' + state.failed + ' 首')
  const skipped = state.cancelled ? Math.max(0, state.total - state.done) : 0
  if (skipped) parts.push('取消后未处理 ' + skipped + ' 首')
  return parts.join('；')
}
export function lyricsLabel(status: DownloadLyricsStatus): string {
  return status === 'saved' ? '歌词已同时保存' : status === 'none' ? '未提供歌词，仅保存了音频' : '歌词保存失败，音频已保存'
}
export function singleDownloadOutcome(title: string, saved: SavedDownload): DownloadOutcomeCopy {
  if (saved.lyricsStatus === 'failed') return { text: '音频已保存：' + title + '（歌词保存失败' + (saved.lyricsWarning ? ' · ' + saved.lyricsWarning : '') + '）', kind: 'error' }
  const base = '音频已保存：' + title + '（' + lyricsLabel(saved.lyricsStatus) + '）'
  return { text: base, kind: saved.lyricsStatus === 'saved' ? 'success' : 'info' }
}
export function batchSummary(res: BatchDownloadResult): { text: string; kind: DownloadOutcomeCopy['kind']; allOk: boolean } {
  const cancelled = Boolean(res.cancelled)
  const processed = res.processed ?? (res.ok + res.failed.length)
  const skipped = cancelled ? Math.max(0, (res.total ?? processed) - processed) : 0
  const pieces: string[] = []
  if (res.ok) {
    const ly = res.lyricsSaved ? '，歌词已保存 ' + res.lyricsSaved + ' 首' : ''
    const nl = res.lyricsNone ? '，未提供歌词 ' + res.lyricsNone + ' 首' : ''
    const lf = res.lyricsFailed ? '，歌词保存失败 ' + res.lyricsFailed + ' 首' : ''
    pieces.push('音频已保存 ' + res.ok + ' 首' + ly + nl + lf)
  }
  if (res.failed.length) pieces.push('音频下载失败 ' + res.failed.length + ' 首')
  if (skipped) pieces.push('因取消未处理 ' + skipped + ' 首')
  let text = pieces.join('；') || '没有处理任何歌曲'
  if (res.failed.length) text += '（' + res.failed[0].name + '：' + String(res.failed[0].error).slice(0, 60) + '）'
  else if (res.lyricsFailed && res.lyricsWarnings?.[0]) text += '（' + res.lyricsWarnings[0].name + '：' + res.lyricsWarnings[0].error.slice(0, 60) + '）'
  const allOk = res.ok > 0 && !res.failed.length && !res.lyricsFailed && !cancelled
  const kind: DownloadOutcomeCopy['kind'] = res.failed.length || res.lyricsFailed ? 'error' : allOk ? 'success' : 'info'
  return { text, kind, allOk }
}

// Only the owning batch invocation may apply backend progress events. The caller passes
// active=false for events from an earlier run or another command, so stale terminal events are
// ignored instead of incrementing the new batch's counters.
export function applyBatchProgress(state: BatchProgressState, p: DownloadProgress, active: boolean): BatchProgressState {
  if (!active) return state
  const next: BatchProgressState = { ...state }
  const total = Number(p.total) || state.total
  next.total = total
  next.done = Math.max(state.done, Math.min(Math.max(0, Number(p.done) || 0), total))
  next.current = p.name || state.current
  if (p.status === 'ok') {
    next.ok += 1
    if (p.lyricsStatus === 'saved') next.lyricsSaved += 1
    else if (p.lyricsStatus === 'failed') next.lyricsFailed += 1
    else if (p.lyricsStatus === 'none') next.lyricsNone += 1
  } else if (p.status === 'failed') next.failed += 1
  return next
}

/// Terminal result comes from the command return value, never from a guessed total. Cancelled or
/// partial runs may have processed fewer items than requested; don't show them as all processed.
export function finishBatchState(res: BatchDownloadResult): BatchProgressState {
  const processed = res.processed ?? (res.ok + res.failed.length)
  return { done: processed, total: res.total ?? processed, ok: res.ok, failed: res.failed.length, current: '', cancelled: Boolean(res.cancelled), interrupted: false, lyricsSaved: res.lyricsSaved ?? 0, lyricsNone: res.lyricsNone ?? 0, lyricsFailed: res.lyricsFailed ?? 0 }
}

// After a partial run, return items that still need attention: audio rows that failed (for an
// explicit retry) and the not-yet-processed tail after cancellation. The host processes the
// submitted array in order, so the first `processed` entries have all been attempted.
export function remainingAfterBatch<T>(items: T[], processed: number, retry: (item: T) => boolean = () => false): T[] {
  const finished = Math.max(0, Math.min(items.length, Math.trunc(processed)))
  return items.filter((item, index) => index >= finished || retry(item))
}
