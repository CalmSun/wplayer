/**
 * Pick the best DASH video variant within the already resolved Bilibili quality tier.
 *
 * The playurl backend may return several encodings for one qn (AVC/HEVC/AV1, 30/60 fps).
 * Requirement: clarity and frame rate first. Within the same tier: higher frame rate wins, then
 * larger geometry, then higher bandwidth. Unknown/invalid entries are ignored; input is not mutated.
 */
export interface BiliDashVideoCandidate { url: string; width?: number; height?: number; bandwidth?: number; frameRate?: string | number; codecs?: string }

export function parseBiliFrameRate(raw: string | number | undefined | null): number {
  if (typeof raw === 'number') return Number.isFinite(raw) && raw > 0 ? raw : 0
  const text = String(raw ?? '').trim()
  if (!text) return 0
  const ratio = text.match(/^(\d+(?:\.\d+)?)\s*\/\s*(\d+(?:\.\d+)?)$/)
  if (ratio) { const a = Number(ratio[1]), b = Number(ratio[2]); return Number.isFinite(a) && Number.isFinite(b) && b > 0 ? a / b : 0 }
  const n = Number.parseFloat(text)
  return Number.isFinite(n) && n > 0 ? n : 0
}

function finitePositive(v: unknown): number { const n = Number(v); return Number.isFinite(n) && n > 0 ? n : 0 }

export function pickBestDashVideo<T extends BiliDashVideoCandidate>(videos: readonly T[]): T | null {
  let best: T | null = null
  let bestKey: [number, number, number] = [-1, -1, -1]
  for (const v of videos) {
    if (!v || typeof v.url !== 'string' || !v.url.trim()) continue
    const key: [number, number, number] = [parseBiliFrameRate(v.frameRate), finitePositive(v.width) * finitePositive(v.height), finitePositive(v.bandwidth)]
    if (key[0] > bestKey[0] || (key[0] === bestKey[0] && (key[1] > bestKey[1] || (key[1] === bestKey[1] && key[2] > bestKey[2])))) { best = v; bestKey = key }
  }
  return best
}
