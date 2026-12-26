// Estimated karaoke timing for line-synced LRC. Real word timings (YRC) always win;
// when only line timestamps exist, spread each line's duration across its characters
// using a slightly lower weight for whitespace, matching kaoyan-helper's fallback.
import type { LyricLine, Lyrics, LyricWord } from '@/api'

export const MAX_ESTIMATE_SPAN_MS = 8000
const MIN_ESTIMATE_SPAN_MS = 600

function weightsOf(text: string): number[] {
  return Array.from(text).map((ch) => (/\s/.test(ch) ? 0.35 : 1))
}

/**
 * Add estimated per-character spans to every synced line without real word timings.
 * Pure, returns new lines; explicit line end timestamps and real YRC words are preserved.
 * Lines with no following timestamp use a bounded duration so instrumental gaps don't stall.
 */
export function withEstimatedWords(lines: LyricLine[]): LyricLine[] {
  const sorted = [...lines].sort((a, b) => a.startMs - b.startMs)
  return sorted.map((line, index) => {
    if (line.words?.length || !line.text?.trim()) return line
    const chars = Array.from(line.text)
    const weights = weightsOf(line.text)
    const totalWeight = weights.reduce((a, b) => a + b, 0) || 1
    // Empty/whitespace-only rows carry no timestamps worth waiting for (interludes, credits gaps).
    const nextStart = sorted.slice(index + 1).find((n) => n.startMs > line.startMs && n.text.trim().length > 0)?.startMs
    const explicitEnd = line.endMs != null && line.endMs > line.startMs ? line.endMs : undefined
    const naturalMs = Math.min(MAX_ESTIMATE_SPAN_MS, Math.max(2000, chars.length * 250))
    // Normal lines span until the next timestamp. A huge instrumental gap should not leave one
    // short line crawling for many seconds; only then use a bounded reading-time estimate.
    const rawSpan = (explicitEnd ?? nextStart ?? line.startMs + naturalMs) - line.startMs
    const estimatedSpan = nextStart != null && rawSpan > MAX_ESTIMATE_SPAN_MS ? naturalMs : rawSpan
    const span = explicitEnd != null ? Math.max(1, rawSpan) : Math.max(MIN_ESTIMATE_SPAN_MS, Math.min(estimatedSpan, MAX_ESTIMATE_SPAN_MS))
    let cursor = line.startMs
    const words: LyricWord[] = chars.map((text, i) => {
      const startMs = Math.round(cursor)
      cursor += (weights[i] / totalWeight) * span
      return { startMs, endMs: Math.max(startMs + 1, Math.round(cursor)), text }
    })
    // Snap the final span exactly to the line's end so floating rounding never leaves a sliver.
    if (words.length) words[words.length - 1].endMs = Math.max(words[words.length - 1].startMs + 1, Math.round(line.startMs + span))
    return { ...line, endMs: line.endMs ?? Math.round(line.startMs + span), words, wordsEstimated: true }
  })
}

/** Decorate a fetched Lyrics object for both the Now Playing page and desktop lyrics. */
export function withKaraokeFallback(lyrics: Lyrics): Lyrics {
  if (!lyrics.synced) return lyrics
  return { ...lyrics, lines: withEstimatedWords(lyrics.lines) }
}

/** Desktop window gets real line timings only; plain embedded lyrics stay in Now Playing. Estimated per-character
 *  timings are for the embedded Now Playing view only: the desktop window renders LRC-only lines with its own
 *  continuous line sweep over `startMs..endMs`, which avoids exposing the estimate as word-by-word karaoke. */
export function desktopLyricLines(lyrics: Lyrics | null): LyricLine[] {
  if (!lyrics?.synced) return []
  return lyrics.lines.map((l) => ({ startMs: l.startMs, endMs: l.endMs ?? null, text: l.text, translation: l.translation ?? null, words: l.wordsEstimated ? [] : (l.words ?? []).map((w) => ({ startMs: w.startMs, endMs: w.endMs, text: w.text })) }))
}

export interface DesktopLrcSweep { startMs: number; endMs: number }

/**
 * Whole-line sweep range for a line-synced LRC line in the desktop lyrics window.
 * A line may legitimately start at 00:00.00 (startMs === 0) and still sweeps until its end;
 * negative/non-finite starts, real word-timed lines and empty or inverted ranges stay on their own render path.
 */
export function desktopLrcSweepRange(
  line: { startMs: number; endMs?: number | null; words?: readonly unknown[] } | null | undefined,
  hasLyrics: boolean,
): DesktopLrcSweep | null {
  if (!line || !hasLyrics || line.words?.length) return null
  const { startMs, endMs } = line
  if (!Number.isFinite(startMs) || startMs < 0) return null
  if (typeof endMs !== 'number' || !Number.isFinite(endMs) || endMs <= startMs) return null
  return { startMs, endMs }
}

/**
 * Read local lyrics with a clear precedence: external sidecar first, then the audio's embedded tags.
 * Sidecar transport errors are skipped (never invent a result); if no sidecar produced lines, the
 * injected embedded reader supplies the fallback. This is pure orchestration and unit-testable.
 */
export async function loadLocalLyricsWithFallback(options: {
  readSidecar: (ext: string) => Promise<string | null>
  readEmbedded: () => Promise<Lyrics | null>
  parse: (text: string) => Lyrics
  extensions?: string[]
}): Promise<Lyrics | null> {
  for (const ext of options.extensions ?? ['lrc', 'LRC', 'yrc']) {
    try {
      const text = await options.readSidecar(ext)
      if (!text) continue
      const parsed = options.parse(text)
      if (parsed.lines.length) return parsed
    } catch { /* try next sidecar / embedded */ }
  }
  try {
    const embedded = await options.readEmbedded()
    return embedded && embedded.lines.length ? embedded : null
  } catch { return null }
}
