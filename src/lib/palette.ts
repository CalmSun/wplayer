// Extract a vivid, harmonious accent trio from an image (cover or video frame).
// Pure canvas pixel sampling — no dependencies, works with data URIs and CORS-enabled URLs.

export interface Palette { a: string; b: string; c: string; dominant: string }

const FALLBACK: Palette = { a: '#3ef0c8', b: '#9d7bff', c: '#ff6fa8', dominant: '#10162e' }

/** Sanitise a persisted or externally supplied palette to valid CSS colors with the fallback for missing slots. */
export function normalizePalette(raw: unknown): Palette {
  const r = raw && typeof raw === 'object' ? raw as Record<string, unknown> : {}
  const color = (v: unknown, fallback: string): string => {
    const t = typeof v === 'string' ? v.trim() : ''
    return /^#[0-9a-fA-F]{3,8}$/.test(t) || /^hsla?\(\s*[\d.]+\s*[°,]?\s*[\d.]+%?\s*[°,]?\s*[\d.]+%?\s*(?:,\s*[\d.]+\s*)?\)$/.test(t) ? t : fallback
  }
  return { a: color(r.a, FALLBACK.a), b: color(r.b, FALLBACK.b), c: color(r.c, FALLBACK.c), dominant: color(r.dominant, FALLBACK.dominant) }
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  r /= 255; g /= 255; b /= 255
  const max = Math.max(r, g, b), min = Math.min(r, g, b)
  let h = 0, s = 0; const l = (max + min) / 2
  if (max !== min) {
    const d = max - min
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min)
    switch (max) { case r: h = (g - b) / d + (g < b ? 6 : 0); break; case g: h = (b - r) / d + 2; break; default: h = (r - g) / d + 4 }
    h *= 60
  }
  return [h, s, l]
}
function hslToCss(h: number, s: number, l: number, a = 1): string {
  h = ((h % 360) + 360) % 360
  return a >= 1 ? `hsl(${h.toFixed(0)} ${(s * 100).toFixed(0)}% ${(l * 100).toFixed(0)}%)` : `hsla(${h.toFixed(0)}, ${(s * 100).toFixed(0)}%, ${(l * 100).toFixed(0)}%, ${a})`
}

export function paletteFromImage(src: string): Promise<Palette> {
  return new Promise((resolve) => {
    if (!src) return resolve(FALLBACK)
    const img = new Image()
    img.crossOrigin = 'anonymous'
    img.onload = () => {
      try {
        const size = 36
        const c = document.createElement('canvas'); c.width = size; c.height = size
        const ctx = c.getContext('2d', { willReadFrequently: true })
        if (!ctx) return resolve(FALLBACK)
        ctx.drawImage(img, 0, 0, size, size)
        const data = ctx.getImageData(0, 0, size, size).data
        // Collect saturated, non-extreme pixels and bucket by hue.
        const buckets: { h: number; s: number; l: number; w: number }[] = new Array(24).fill(null).map(() => ({ h: 0, s: 0, l: 0, w: 0 }))
        let avgR = 0, avgG = 0, avgB = 0, n = 0
        for (let i = 0; i < data.length; i += 4) {
          const [h, s, l] = rgbToHsl(data[i], data[i + 1], data[i + 2])
          avgR += data[i]; avgG += data[i + 1]; avgB += data[i + 2]; n++
          if (s < 0.18 || l < 0.08 || l > 0.94) continue
          const b = Math.floor(h / 15) % 24
          const w = s * (1 - Math.abs(l - 0.5) * 1.1)
          buckets[b].h += h * w; buckets[b].s += s * w; buckets[b].l += l * w; buckets[b].w += w
        }
        const top = buckets.map((b) => ({ ...b, h: b.w ? b.h / b.w : 0, s: b.w ? b.s / b.w : 0, l: b.w ? b.l / b.w : 0 })).sort((a, b) => b.w - a.w)
        if (!top.length || top[0].w < 0.01) {
          const [h, s, l] = rgbToHsl(avgR / Math.max(n, 1), avgG / Math.max(n, 1), avgB / Math.max(n, 1))
          return resolve({ a: hslToCss(h, Math.max(s, 0.4), 0.62), b: hslToCss(h + 42, 0.7, 0.64), c: hslToCss(h - 48, 0.75, 0.66), dominant: hslToCss(h, Math.min(s + 0.1, 0.6), 0.16) })
        }
        const primary = top[0]
        // Prefer a second hue that is at least 30° away for the complementary accent.
        const second = top.slice(1).find((t) => t.w > primary.w * 0.12 && Math.abs(((t.h - primary.h + 540) % 360) - 180) > 25 && Math.abs(t.h - primary.h) > 28) ?? { h: primary.h + 46, s: primary.s, l: primary.l, w: 0 }
        const third = top.slice(1).find((t) => t.w > primary.w * 0.08 && t !== second && Math.abs(t.h - primary.h) > 40 && Math.abs(t.h - second.h) > 30) ?? { h: primary.h - 52, s: primary.s, l: primary.l, w: 0 }
        const vivid = (h: number, s: number, l: number) => hslToCss(h, Math.min(Math.max(s, 0.55), 0.95), Math.min(Math.max(l, 0.56), 0.7))
        resolve({
          a: vivid(primary.h, primary.s, primary.l),
          b: vivid(second.h, Math.max(second.s, primary.s * 0.85), Math.max(second.l, 0.6)),
          c: vivid(third.h, Math.max(third.s, 0.62), Math.max(third.l, 0.62)),
          dominant: hslToCss(primary.h, Math.min(Math.max(primary.s * 0.8, 0.35), 0.7), 0.16),
        })
      } catch { resolve(FALLBACK) }
    }
    img.onerror = () => resolve(FALLBACK)
    img.src = src
  })
}

export { FALLBACK as FALLBACK_PALETTE }
