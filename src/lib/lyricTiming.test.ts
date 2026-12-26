import { describe, expect, it } from 'vitest'
import { MAX_ESTIMATE_SPAN_MS, withEstimatedWords, withKaraokeFallback, desktopLyricLines, desktopLrcSweepRange, loadLocalLyricsWithFallback } from './lyricTiming'
import type { LyricLine, Lyrics } from '@/api'
const line = (startMs: number, text: string, extra: Partial<LyricLine> = {}): LyricLine => ({ startMs, text, words: [], ...extra })
describe('LRC estimated karaoke timings', () => {
  it('spans each line exactly once from its start to the next timestamp', () => {
    const out = withEstimatedWords([line(1000, 'Hello world'), line(4000, '再见')])
    expect(out[0].startMs).toBe(1000); expect(out[0].endMs).toBe(4000)
    expect(out[0].words.map((w) => w.text).join('')).toBe('Hello world')
    expect(out[0].words[0].startMs).toBe(1000)
    expect(out[0].words.at(-1)?.endMs).toBe(4000)
    // Every character has a positive span and starts where the previous one ended.
    for (let i = 0; i < out[0].words.length; i++) { const w = out[0].words[i]; expect(w.endMs).toBeGreaterThan(w.startMs); if (i) expect(w.startMs).toBe(out[0].words[i - 1].endMs) }
    // Spaces get less duration than visible characters, not zero.
    const h = out[0].words[0]; const space = out[0].words.find((w) => w.text === ' ')!; const o = out[0].words[1]
    expect(space.endMs - space.startMs).toBeGreaterThan(0)
    expect(h.endMs - h.startMs).toBeGreaterThan(space.endMs - space.startMs)
    expect(space.endMs - space.startMs).toBeLessThan(o.endMs - o.startMs)
  })
  it('keeps real YRC words and explicit line end timestamps untouched', () => {
    const real = [{ startMs: 1100, endMs: 1500, text: '真实' }]
    const original = [line(1000, '真实歌词', { words: real }), line(2500, '下一句')]
    const out = withEstimatedWords(original)
    expect(out[0]).toBe(original[0]); expect(out[0].words).toBe(real)
    expect(original[1].words).toEqual([]) // pure function: no in-place mutation
    expect(out[1].words.length).toBe(3)
    expect(out[0].wordsEstimated).toBeUndefined()
    expect(out[1].wordsEstimated).toBe(true)
  })
  it('bounds the last line and skips empty or instrumental lines', () => {
    const out = withEstimatedWords([line(1000, ''), line(5000, '这是一句比较长的尾句歌词用于测试'), line(100000, '   ')])
    expect(out[0].words).toEqual([]); expect(out[2].words).toEqual([])
    const last = out[1]; expect(last.endMs).toBeLessThanOrEqual(5000 + 8000); expect(last.endMs).toBeGreaterThan(5000)
    expect(last.words.at(-1)?.endMs).toBe(last.endMs)
    // A short line followed by a huge instrumental gap is bounded by its natural reading duration.
    const short = withEstimatedWords([line(0, '啊'), line(120000, '下一段')])[0]
    expect(short.endMs).toBe(2000); expect(short.words[0].endMs).toBe(2000)
    // An explicit end earlier than the next line is respected.
    const explicit = withEstimatedWords([line(1000, 'abc', { endMs: 1800 }), line(5000, 'next')])[0]
    expect(explicit.endMs).toBe(1800); expect(explicit.words.at(-1)?.endMs).toBe(1800)
  })
  it('leaves unsynchronised lyrics static and clones synced results without sharing word arrays', () => {
    const plain: Lyrics = { synced: false, lines: [line(0, 'no timestamps')], instrumental: false }
    expect(withKaraokeFallback(plain)).toBe(plain)
    const synced: Lyrics = { synced: true, lines: [line(1000, 'one'), line(3000, 'two')], instrumental: false }
    const decorated = withKaraokeFallback(synced)
    expect(synced.lines[0].words).toEqual([]); expect(decorated.lines[0].words.length).toBe(3); expect(decorated.lines[1].words.length).toBe(3)
    expect(decorated).not.toBe(synced)
  })
  it('keeps estimated words for Now Playing but sends only real word timings to the desktop window', () => {
    const synced: Lyrics = { synced: true, lines: [line(1000, 'one two'), line(3000, 'two'), line(5000, '三')], instrumental: false }
    const decorated = withKaraokeFallback(synced)
    expect(decorated.lines.every((l) => l.wordsEstimated === true)).toBe(true)
    const desktop = desktopLyricLines(decorated)
    expect(desktop.every((l) => l.words?.length === 0)).toBe(true)
    expect(desktop.map((l) => l.endMs)).toEqual([3000, 5000, decorated.lines[2].endMs])
    expect(desktop[0].wordsEstimated).toBeUndefined()
    // Real YRC timings survive for the desktop window alongside an estimated LRC line.
    const mixed: Lyrics = { synced: true, lines: [line(1000, '真实', { words: [{ startMs: 1100, endMs: 1500, text: '真实' }] }), line(3000, '估算')], instrumental: false }
    const out = desktopLyricLines(withKaraokeFallback(mixed))
    expect(out[0].words).toEqual([{ startMs: 1100, endMs: 1500, text: '真实' }])
    expect(out[1].words).toEqual([])
  })
})

describe('desktop LRC whole-line sweep range', () => {
  it('sweeps a plain timestamp line starting exactly at 00:00.00 until its estimated end', () => {
    const decorated = withEstimatedWords([line(0, '从零开始的第一句'), line(8000, '第二句测试歌词')])
    const desktop = desktopLyricLines({ synced: true, lines: decorated, instrumental: false })
    expect(desktop[0].startMs).toBe(0)
    expect(desktop[0].endMs).toBe(8000)
    expect(desktop[0].words).toEqual([])
    expect(desktopLrcSweepRange(desktop[0], true)).toEqual({ startMs: 0, endMs: 8000 })
  })
  it('rejects missing lyrics, negative or non-finite starts, real word timings and invalid ranges', () => {
    expect(desktopLrcSweepRange(line(0, 'no lyrics', { endMs: 8000 }), false)).toBeNull()
    expect(desktopLrcSweepRange(null, true)).toBeNull()
    expect(desktopLrcSweepRange(line(-1, 'negative', { endMs: 8000 }), true)).toBeNull()
    expect(desktopLrcSweepRange(line(Number.NaN, 'nan', { endMs: 8000 }), true)).toBeNull()
    expect(desktopLrcSweepRange(line(0, 'real words', { endMs: 8000, words: [{ startMs: 0, endMs: 300, text: '真' }] }), true)).toBeNull()
    for (const endMs of [undefined, null, 0, -5, 1000, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(desktopLrcSweepRange({ startMs: 1000, endMs, words: [] }, true)).toBeNull()
    }
    expect(desktopLrcSweepRange(line(1000, 'normal', { endMs: 3000 }), true)).toEqual({ startMs: 1000, endMs: 3000 })
  })
})

describe('local lyrics sidecar then embedded tag precedence', () => {
  const parse = (text: string): Lyrics => {
    const lines: LyricLine[] = []
    for (const raw of text.split(/\r?\n/)) {
      const tags = [...raw.matchAll(/\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]/g)]
      if (!tags.length) continue
      const content = raw.replace(/\[[^\]]+\]/g, '').trim()
      if (!content) continue
      for (const m of tags) lines.push(line(Number(m[1]) * 60000 + Number(m[2]) * 1000 + (m[3] ? Number(m[3].padEnd(3, '0').slice(0, 3)) : 0), content))
    }
    lines.sort((a, b) => a.startMs - b.startMs)
    return { synced: lines.some((l) => l.startMs > 0), lines, instrumental: false, provider: 'local' }
  }
  const embeddedPlain: Lyrics = { synced: false, lines: [line(0, '内嵌第一句'), line(0, '内嵌第二句')], provider: 'embedded', instrumental: false }
  it('prefers a same-name sidecar with real timed lines and never reads embedded tags in that case', async () => {
    const reads: string[] = []; let embeddedReads = 0
    const result = await loadLocalLyricsWithFallback({ readSidecar: async (ext) => { reads.push(ext); return ext === 'LRC' ? '[00:01.00]外置歌词' : null }, readEmbedded: async () => { embeddedReads += 1; return embeddedPlain }, parse })
    expect(result?.provider).toBe('local'); expect(result?.lines.map((l) => l.text)).toEqual(['外置歌词']); expect(result?.synced).toBe(true)
    expect(reads).toEqual(['lrc', 'LRC']); expect(embeddedReads).toBe(0)
  })
  it('skips failed, empty or line-less sidecars and falls back to static embedded lyrics without adding fake timing', async () => {
    const reads: string[] = []; let embeddedReads = 0
    const result = await loadLocalLyricsWithFallback({ readSidecar: async (ext) => { reads.push(ext); if (ext === 'lrc') throw new Error('asset missing'); if (ext === 'LRC') return '[ar:Only metadata]'; return '' }, readEmbedded: async () => { embeddedReads += 1; return embeddedPlain }, parse })
    expect(reads).toEqual(['lrc', 'LRC', 'yrc']); expect(embeddedReads).toBe(1)
    expect(result).toEqual(embeddedPlain); expect(withKaraokeFallback(result!).lines.every((l) => l.words.length === 0)).toBe(true)
    expect(desktopLyricLines(result)).toEqual([])
  })
  it('keeps real embedded timing for synced tags and gives desktop lyrics cloned word timings', async () => {
    const synced: Lyrics = { synced: true, lines: [line(1200, '内嵌计时', { words: [{ startMs: 1200, endMs: 1800, text: '内嵌' }] })], provider: 'embedded', instrumental: false }
    const result = await loadLocalLyricsWithFallback({ readSidecar: async () => null, readEmbedded: async () => synced, parse })
    expect(result).toEqual(synced); expect(result!.synced).toBe(true)
    const payload = desktopLyricLines(result)
    expect(payload[0].words?.[0]).toEqual({ startMs: 1200, endMs: 1800, text: '内嵌' })
    expect(payload[0].words).not.toBe(synced.lines[0].words); expect(payload[0].words?.[0]).not.toBe(synced.lines[0].words[0])
  })
  it('returns null when all sidecars miss and the embedded tag is unavailable or empty', async () => {
    for (const embedded of [async () => null, async () => { throw new Error('tag unavailable') }, async () => ({ ...embeddedPlain, lines: [] })]) {
      const result = await loadLocalLyricsWithFallback({ readSidecar: async () => null, readEmbedded: embedded, parse })
      expect(result).toBeNull()
    }
  })
})

describe('karaoke timing with unsorted source lines', () => {
  it('uses the next chronological line rather than the next input row', () => {
    const lines: any[] = [
      { startMs: 4000, text: '第二句', endMs: null, translation: null, words: [] },
      { startMs: 0, text: '第一句', endMs: null, translation: null, words: [] },
    ]
    const result = withEstimatedWords(lines)
    expect(result.map((l) => l.text)).toEqual(['第一句', '第二句'])
    expect(result[0].endMs).toBe(4000)
    expect(result[0].words?.length).toBe(3)
    expect(result[1].endMs).toBeLessThanOrEqual(4000 + MAX_ESTIMATE_SPAN_MS)
    expect(lines[0].words).toEqual([])
  })
})
