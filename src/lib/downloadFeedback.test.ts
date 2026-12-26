import { describe, expect, it } from 'vitest'
import { applyBatchProgress, batchStateLabel, batchSummary, emptyBatchState, finishBatchState, remainingAfterBatch, singleDownloadOutcome } from './downloadFeedback'
import type { BatchDownloadResult, SavedDownload } from '../api'

const okResult: BatchDownloadResult = { ok: 2, failed: [], paths: ['C:/a.flac', 'C:/b.mp3'], total: 2, processed: 2, lyricsSaved: 1, lyricsNone: 1, lyricsFailed: 0, lyricsWarnings: [] }
describe('download feedback', () => {
  it('reports audio saved separately from saved, absent, or failed lyrics', () => {
    const saved: SavedDownload = { path: 'C:/晴天.flac', lyricsStatus: 'saved', lyricsWarning: null }
    expect(singleDownloadOutcome('晴天', saved)).toEqual({ text: '音频已保存：晴天（歌词已同时保存）', kind: 'success' })
    expect(singleDownloadOutcome('晴天', { ...saved, lyricsStatus: 'none' })).toEqual({ text: '音频已保存：晴天（未提供歌词，仅保存了音频）', kind: 'info' })
    const failed = singleDownloadOutcome('晴天', { ...saved, lyricsStatus: 'failed', lyricsWarning: '歌词获取失败：timeout' })
    expect(failed.kind).toBe('error'); expect(failed.text).toContain('音频已保存：晴天'); expect(failed.text).toContain('歌词保存失败'); expect(failed.text).toContain('timeout')
  })
  it('does not claim all lyrics were saved or every song processed after a partial cancel', () => {
    const full = batchSummary(okResult); expect(full.allOk).toBe(true); expect(full.kind).toBe('success')
    expect(full.text).toContain('音频已保存 2 首'); expect(full.text).toContain('歌词已保存 1 首'); expect(full.text).toContain('未提供歌词 1 首')
    const cancelled: BatchDownloadResult = { ok: 1, failed: [], paths: ['C:/a.mp3'], cancelled: true, total: 3, processed: 1, lyricsSaved: 1, lyricsNone: 0, lyricsFailed: 0, lyricsWarnings: [] }
    const c = batchSummary(cancelled); expect(c.allOk).toBe(false); expect(c.kind).toBe('info'); expect(c.text).toContain('音频已保存 1 首'); expect(c.text).toContain('因取消未处理 2 首')
    expect(finishBatchState(cancelled)).toMatchObject({ done: 1, total: 3, ok: 1, failed: 0, cancelled: true })
    expect(remainingAfterBatch(['a', 'b', 'c'], 1)).toEqual(['b', 'c'])
    expect(remainingAfterBatch(['a', 'b', 'c'], 99)).toEqual([])
    // Failed audio rows stay selected for a retry, including before the unprocessed cancelled tail.
    expect(remainingAfterBatch(['a', 'b', 'c', 'd'], 3, (x) => x === 'a' || x === 'b')).toEqual(['a', 'b', 'd'])
    expect(remainingAfterBatch(['a', 'b'], 2, () => false)).toEqual([])
    expect(remainingAfterBatch(['a'], -1)).toEqual(['a'])
  })
  it('keeps lyric write failures visible without marking the saved audio as failed', () => {
    const lyricFailure: BatchDownloadResult = { ...okResult, ok: 1, paths: ['C:/a.mp3'], total: 1, processed: 1, lyricsSaved: 0, lyricsNone: 0, lyricsFailed: 1, lyricsWarnings: [{ name: '歌曲 - 歌手', error: '保存歌词失败：access denied' }] }
    const r = batchSummary(lyricFailure); expect(r.kind).toBe('error'); expect(r.allOk).toBe(false); expect(r.text).toContain('音频已保存 1 首'); expect(r.text).toContain('歌词保存失败 1 首'); expect(r.text).toContain('access denied')
    const mixed: BatchDownloadResult = { ...okResult, ok: 1, failed: [{ songId: 2, name: 'B', error: 'VIP' }], paths: ['C:/a.mp3'], total: 2, processed: 2, lyricsSaved: 1, lyricsNone: 0 }
    expect(batchSummary(mixed).kind).toBe('error'); expect(batchSummary(mixed).text).toContain('音频下载失败 1 首'); expect(batchSummary(mixed).text).not.toContain('因取消')
  })
  it('counts terminal events once, ignores late events from stale runs, and only uses command result as final truth', () => {
    let state = emptyBatchState(3, '准备下载…')
    state = applyBatchProgress(state, { done: 0, total: 3, name: 'A', status: 'downloading' }, true)
    expect(state).toMatchObject({ done: 0, total: 3, ok: 0, failed: 0, current: 'A' })
    state = applyBatchProgress(state, { done: 1, total: 3, name: 'A', status: 'ok', lyricsStatus: 'saved' }, true)
    expect(state).toMatchObject({ done: 1, ok: 1, lyricsSaved: 1, lyricsNone: 0, lyricsFailed: 0 })
    // A duplicate terminal event cannot inflate the success count; stale events are ignored completely.
    const duplicate = applyBatchProgress(state, { done: 1, total: 3, name: 'A', status: 'ok', lyricsStatus: 'saved' }, false)
    expect(duplicate).toBe(state)
    state = applyBatchProgress(state, { done: 2, total: 3, name: 'B', status: 'ok', lyricsStatus: 'none' }, true)
    expect(state).toMatchObject({ done: 2, ok: 2, lyricsSaved: 1, lyricsNone: 1 })
    state = applyBatchProgress(state, { done: 3, total: 3, name: 'C', status: 'failed' }, true)
    expect(state).toMatchObject({ done: 3, ok: 2, failed: 1 })
    expect(finishBatchState({ ok: 1, failed: [], paths: ['a'], cancelled: true, total: 3, processed: 1, lyricsSaved: 1, lyricsNone: 0, lyricsFailed: 0, lyricsWarnings: [] })).toMatchObject({ done: 1, total: 3, ok: 1, current: '' })
    expect(batchStateLabel(state, false)).toContain('音频已保存 2 首'); expect(batchStateLabel(state, false)).toContain('音频下载失败 1 首')
    expect(batchStateLabel({ ...emptyBatchState(3, '取消后'), cancelled: true, total: 3 }, false)).toContain('取消后未处理 3 首')
    expect(batchStateLabel({ ...emptyBatchState(2, ''), interrupted: true }, false)).toContain('下载未能完成'); expect(batchStateLabel({ ...emptyBatchState(2, ''), interrupted: true }, false)).toContain('已保留原勾选')
    expect(batchStateLabel(emptyBatchState(2, 'A'), true)).toContain('正在下载 0 / 2：A')
  })
})

describe('batch download progress clamping', () => {
  it('clamps done to the current total even when progress reports a smaller total', () => {
    const start = emptyBatchState(10, '')
    const next = applyBatchProgress(start, { done: 8, total: 4, name: 'song', status: 'ok' }, true)
    expect(next.total).toBe(4)
    expect(next.done).toBe(4)
    expect(batchStateLabel(next, false)).toContain('音频已保存 1 首')
  })
})
