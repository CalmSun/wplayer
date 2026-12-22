<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { usePlayerStore } from '@/stores/player'

const player = usePlayerStore()
const canvas = ref<HTMLCanvasElement | null>(null)
let raf = 0
let lastTs = 0
let time = 0
// Smoothed inputs: pointer, palette colours, spectrum energy. Low-pass filtering keeps the aurora fluid instead of jumping on each palette or beat change.
let mouse = { x: 0.5, y: 0.4 }
let sm = { x: 0.5, y: 0.4 }
let running = true
let ctx: CanvasRenderingContext2D | null = null
let buf: HTMLCanvasElement | null = null
let W = 0, H = 0, DPR = 1
let energy = 0
const cols = [ { r: 62, g: 240, b: 200 }, { r: 157, g: 123, b: 255 }, { r: 255, g: 111, b: 168 } ]
const targetCols = [ { r: 62, g: 240, b: 200 }, { r: 157, g: 123, b: 255 }, { r: 255, g: 111, b: 168 } ]

function onMove(e: PointerEvent) { mouse.x = e.clientX / window.innerWidth; mouse.y = e.clientY / window.innerHeight }

function parseColor(c: string): { r: number; g: number; b: number } {
  if (!c) return { r: 62, g: 240, b: 200 }
  if (c.startsWith('#')) { const n = parseInt(c.length === 4 ? c.replace(/#(.)(.)(.)/, '#$1$1$2$2$3$3').slice(1) : c.slice(1), 16); return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 } }
  const m = c.match(/hsla?\(([\d.]+)[ ,]+([\d.]+)%[ ,]+([\d.]+)%/)
  if (!m) return { r: 62, g: 240, b: 200 }
  const h = Number(m[1]) / 360, s = Number(m[2]) / 100, l = Number(m[3]) / 100
  const f = (n: number) => { const k = (n + h * 12) % 12; const a = s * Math.min(l, 1 - l); return 255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1))) }
  return { r: f(0), g: f(8), b: f(4) }
}
function syncTargets() {
  const p = player.palette
  targetCols[0] = parseColor(p.a); targetCols[1] = parseColor(p.b); targetCols[2] = parseColor(p.c)
}

function ensureBuffer(w: number, h: number) {
  // Render the heavy blurred gradients into a low-resolution offscreen buffer and upscale it smoothly with the GPU: no per-frame ctx.filter (CPU blur), constant 60fps.
  const bw = Math.max(160, Math.round(w / 4)), bh = Math.max(100, Math.round(h / 4))
  if (!buf) buf = document.createElement('canvas')
  if (buf.width !== bw || buf.height !== bh) { buf.width = bw; buf.height = bh }
  return { b: buf, bw, bh }
}

function frame(ts: number) {
  if (!running) return
  raf = requestAnimationFrame(frame)
  const dt = Math.min(64, ts - lastTs || 16); lastTs = ts
  const cv = canvas.value
  if (!cv) return
  if (player.stage === 'video' || document.hidden) return
  if (!ctx) ctx = cv.getContext('2d', { alpha: false })
  if (!ctx) return
  // Only resize when needed (cheap check).
  DPR = Math.min(window.devicePixelRatio || 1, 1.5)
  const w = window.innerWidth, h = window.innerHeight
  if (W !== w || H !== h || cv.width !== Math.floor(w * DPR) || cv.height !== Math.floor(h * DPR)) { W = w; H = h; cv.width = Math.floor(w * DPR); cv.height = Math.floor(h * DPR) }
  time += dt / 1000
  const k = 1 - Math.exp(-dt / 1000 * 3.2)
  sm.x += (mouse.x - sm.x) * (1 - Math.exp(-dt / 1000 * 2.2)); sm.y += (mouse.y - sm.y) * (1 - Math.exp(-dt / 1000 * 2.2))
  for (let i = 0; i < 3; i++) { cols[i].r += (targetCols[i].r - cols[i].r) * k; cols[i].g += (targetCols[i].g - cols[i].g) * k; cols[i].b += (targetCols[i].b - cols[i].b) * k }
  const spectra = player.spectrum
  let sum = 0; for (let i = 0; i < spectra.length; i++) sum += spectra[i] || 0
  const eTarget = Math.min(1, (sum / Math.max(1, spectra.length)) * 6)
  energy += (eTarget - energy) * (1 - Math.exp(-dt / 1000 * 5))
  const isLight = document.documentElement.dataset.theme === 'light'
  const { b, bw, bh } = ensureBuffer(w, h)
  const bx = b.getContext('2d', { alpha: false })
  if (!bx) return
  const t = time
  const base = bx.createLinearGradient(0, 0, bw, bh)
  if (isLight) { base.addColorStop(0, '#eef2fc'); base.addColorStop(1, '#e4e9fa') } else { base.addColorStop(0, '#05070f'); base.addColorStop(1, '#090c1c') }
  bx.setTransform(1, 0, 0, 1, 0, 0)
  bx.globalCompositeOperation = 'source-over'; bx.fillStyle = base; bx.fillRect(0, 0, bw, bh)
  const blobs = [
    { x: 0.22 + (sm.x - 0.5) * 0.12 + Math.sin(t * 0.23) * 0.06 + Math.sin(t * 0.37 + 1.2) * 0.03, y: 0.30 + (sm.y - 0.5) * 0.10 + Math.cos(t * 0.29) * 0.05, r: 0.50 + energy * 0.10, c: cols[0] },
    { x: 0.78 - (sm.x - 0.5) * 0.10 + Math.cos(t * 0.21 + 1) * 0.07 + Math.sin(t * 0.31 + 0.6) * 0.03, y: 0.26 + (sm.y - 0.5) * 0.09 + Math.sin(t * 0.26 + 0.7) * 0.06, r: 0.54 + energy * 0.12, c: cols[1] },
    { x: 0.52 + (sm.x - 0.5) * 0.08 + Math.sin(t * 0.19 + 2) * 0.08 + Math.cos(t * 0.34 + 2.2) * 0.03, y: 0.86 - (sm.y - 0.5) * 0.07 + Math.cos(t * 0.24 + 1) * 0.05, r: 0.56 + energy * 0.10, c: cols[2] },
  ]
  bx.globalCompositeOperation = isLight ? 'source-over' : 'lighter'
  for (const blob of blobs) {
    const R = Math.max(bw, bh) * blob.r
    const g = bx.createRadialGradient(blob.x * bw, blob.y * bh, 0, blob.x * bw, blob.y * bh, R)
    const alpha = isLight ? 0.22 : 0.44 + energy * 0.20
    g.addColorStop(0, `rgba(${blob.c.r | 0},${blob.c.g | 0},${blob.c.b | 0},${alpha})`)
    g.addColorStop(0.38, `rgba(${blob.c.r | 0},${blob.c.g | 0},${blob.c.b | 0},${alpha * 0.46})`)
    g.addColorStop(0.72, `rgba(${blob.c.r | 0},${blob.c.g | 0},${blob.c.b | 0},${alpha * 0.14})`)
    g.addColorStop(1, `rgba(${blob.c.r | 0},${blob.c.g | 0},${blob.c.b | 0},0)`)
    bx.fillStyle = g; bx.fillRect(0, 0, bw, bh)
  }
  if (!isLight) {
    // Soft aurora ribbons: many thin layered strokes at low alpha in the small buffer; upscaling adds natural bloom without any per-frame blur filter.
    bx.globalCompositeOperation = 'lighter'
    bx.lineCap = 'round'; bx.lineJoin = 'round'
    for (let band = 0; band < 3; band++) {
      const c = cols[band]
      const layers = 5
      for (let l = 0; l < layers; l++) {
        const spread = 1 + l * 1.1
        bx.strokeStyle = `rgba(${c.r | 0},${c.g | 0},${c.b | 0},${0.035 + energy * 0.03})`
        bx.lineWidth = (6 + l * 4.2 + energy * 3) 
        bx.beginPath()
        for (let px = -8; px <= bw + 8; px += 4) {
          const u = px / bw
          const y = bh * (0.34 + band * 0.16) + Math.sin(u * 4.4 + t * (0.42 + band * 0.07) + band * 1.9 + l * 0.35) * (bh * (0.07 + energy * 0.035) * spread) + Math.sin(u * 9.5 + t * 0.63 + band * 0.8 + l * 0.5) * bh * 0.03
          if (px === -8) bx.moveTo(px, y); else bx.lineTo(px, y)
        }
        bx.stroke()
      }
    }
  }
  // Compose: draw the low-res buffer stretched to full size (GPU bilinear), then fine grain and vignette at CSS resolution.
  ctx.setTransform(DPR, 0, 0, DPR, 0, 0)
  ctx.globalCompositeOperation = 'source-over'; ctx.globalAlpha = 1
  ctx.imageSmoothingEnabled = true; ctx.imageSmoothingQuality = 'high'
  ctx.drawImage(b, 0, 0, bw, bh, 0, 0, w, h)
  ctx.globalAlpha = isLight ? 0.025 : 0.045
  for (let i = 0; i < 48; i++) { const x = (Math.sin(i * 91.7 + t * 1.7) * 0.5 + 0.5) * w, y = (Math.cos(i * 37.3 + t * 1.3) * 0.5 + 0.5) * h; ctx.fillStyle = '#fff'; ctx.fillRect(x, y, 1.3, 1.3) }
  ctx.globalAlpha = 1
  const vig = ctx.createRadialGradient(w * 0.5, h * 0.45, Math.min(w, h) * 0.28, w * 0.5, h * 0.5, Math.max(w, h) * 0.80)
  vig.addColorStop(0, 'rgba(0,0,0,0)'); vig.addColorStop(1, isLight ? 'rgba(120,130,190,0.16)' : 'rgba(0,0,0,0.5)')
  ctx.fillStyle = vig; ctx.fillRect(0, 0, w, h)
}

function onVis() { running = !document.hidden; lastTs = 0; if (running) raf = requestAnimationFrame(frame) }
onMounted(() => { syncTargets(); window.addEventListener('pointermove', onMove, { passive: true }); document.addEventListener('visibilitychange', onVis); raf = requestAnimationFrame(frame) })
onBeforeUnmount(() => { running = false; cancelAnimationFrame(raf); window.removeEventListener('pointermove', onMove); document.removeEventListener('visibilitychange', onVis) })
</script>

<template>
  <canvas ref="canvas" class="aurora-bg" aria-hidden="true"></canvas>
  <div class="aurora-noise" aria-hidden="true"></div>
</template>

<style scoped>
.aurora-bg { position: fixed; inset: 0; width: 100%; height: 100%; z-index: 0; pointer-events: none; }
.aurora-noise { position: fixed; inset: 0; z-index: 1; pointer-events: none; opacity: 0.42; background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='160' height='160'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='0.9' numOctaves='2' stitchTiles='stitch'/%3E%3CfeColorMatrix values='0 0 0 0 1 0 0 0 0 1 0 0 0 0 1 0 0 0 0.045 0'/%3E%3C/filter%3E%3Crect width='100%25' height='100%25' filter='url(%23n)'/%3E%3C/svg%3E"); mix-blend-mode: overlay; }
</style>
