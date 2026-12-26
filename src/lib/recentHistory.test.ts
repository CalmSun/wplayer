import { describe, expect, it } from 'vitest'
import type { MediaItem } from '@/api'
import { parseRecentHistory, rememberRecentItem } from './recentHistory'

const item = (id: string, extra: Partial<MediaItem> = {}): MediaItem => ({ id, source: 'local', kind: 'audio', title: id, subtitle: '', durationMs: 1000, badges: [], ...extra })

describe('recent playback history sanitisation', () => {
  it('returns an empty list for malformed JSON, non-array JSON and empty input', () => {
    expect(parseRecentHistory(null)).toEqual([])
    expect(parseRecentHistory('')).toEqual([])
    expect(parseRecentHistory('{broken')).toEqual([])
    expect(parseRecentHistory('{"broken":true}')).toEqual([])
    expect(parseRecentHistory('"text"')).toEqual([])
    expect(parseRecentHistory('42')).toEqual([])
  })

  it('drops invalid rows and duplicates while filling safe defaults', () => {
    const raw = JSON.stringify([
      { id: ' local:1 ', source: 'local', kind: 'audio', title: ' Tone ', durationMs: '1200', badges: ['WAV', 7], localPath: 'C:/tone.wav' },
      { id: 'local:1', source: 'local', kind: 'audio', title: 'duplicate', durationMs: 1, badges: [] },
      null, 5, 'x', { id: '', source: 'local', kind: 'audio' }, { id: 'bad-source', source: 'radio', kind: 'audio' }, { id: 'bad-kind', source: 'netease', kind: 'image' },
      { id: 'ne:2', source: 'netease', kind: 'audio', title: '', subtitle: 9, durationMs: 'NaN', badges: 'none' },
    ])
    const out = parseRecentHistory(raw)
    expect(out.map((x) => x.id)).toEqual(['local:1', 'ne:2'])
    expect(out[0]).toMatchObject({ title: ' Tone ', subtitle: '', durationMs: 1200, badges: ['WAV'], localPath: 'C:/tone.wav' })
    expect(out[1]).toMatchObject({ title: 'ne:2', subtitle: '', durationMs: 0, badges: [] })
  })

  it('recovers in-memory history from non-array data and keeps the newest unique entries', () => {
    const a = item('a'); const b = item('b', { source: 'netease' }); const old = item('c', { title: 'old copy' }); const fresh = item('c', { title: 'fresh copy' })
    expect(rememberRecentItem({ broken: true }, fresh)).toEqual([fresh])
    expect(rememberRecentItem(null, fresh)).toEqual([fresh])
    expect(rememberRecentItem([a, null, old, { id: 'bad', source: 'x', kind: 'audio' }, b, a], fresh).map((x) => x.id)).toEqual(['c', 'a', 'b'])
    expect(rememberRecentItem([a, old, b], fresh, 2).map((x) => x.id)).toEqual(['c', 'a'])
    expect(rememberRecentItem([a], fresh, 1).map((x) => x.id)).toEqual(['c'])
  })
})
