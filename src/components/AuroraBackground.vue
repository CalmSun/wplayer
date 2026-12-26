<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { usePlayerStore } from '@/stores/player'

const player = usePlayerStore()
const canvas = ref<HTMLCanvasElement | null>(null)
let raf = 0
let lastDraw = 0
let lastTs = 0
let time = 0
let running = true
let ctx: CanvasRenderingContext2D | null = null
let buf: HTMLCanvasElement | null = null
let bufCtx: CanvasRenderingContext2D | null = null
let W = 0, H = 0, DPR = 1
// A small, coherent palette: muted input is smoothed before it reaches the low-resolution field.
let mouse = { x: 0.5, y: 0.4 }
let sm = { x: 0.5, y: 0.4 }
let energy = 0
const cols = [{ r: 62, g: 240, b: 200 }, { r: 157, g: 123, b: 255 }, { r: 255, g: 111, b: 168 }]
const targetCols = [{ r: 62, g: 240, b: 200 }, { r: 157, g: 123, b: 255 }, { r: 255, g: 111, b: 168 }]

function onMove(e: PointerEvent) { mouse.x = e.clientX / Math.max(1, window.innerWidth); mouse.y = e.clientY / Math.max(1, window.innerHeight) }
function parseColor(c: string): { r: number; g: number; b: number } {
  if (!c) return { r: 62, g: 240, b: 200 }
  if (c.startsWith('#')) { const s = c.slice(1); const full = s.length === 3 ? s.split('').map((x) => x + x).join('') : s.slice(0, 6); const n = parseInt(full, 16); if (Number.isFinite(n)) return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 } }
  const m = c.match(/hsla?\(([\d.]+)[ ,]+([\d.]+)%[ ,]+([\d.]+)%/)
  if (m) { const h = Number(m[1]) / 360, s = Number(m[2]) / 100, l = Number(m[3]) / 100; const f = (n: number) => { const k = (n + h * 12) % 12; const a = s * Math.min(l, 1 - l); return 255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1))) }; return { r: f(0), g: f(8), b: f(4) } }
  const rgb = c.match(/rgba?\((\d+)[ ,]+(\d+)[ ,]+(\d+)/)
  if (rgb) return { r: Number(rgb[1]), g: Number(rgb[2]), b: Number(rgb[3]) }
  return { r: 62, g: 240, b: 200 }
}
function syncTargets() { const p = player.palette; targetCols[0] = parseColor(p.a); targetCols[1] = parseColor(p.b); targetCols[2] = parseColor(p.c) }

// One bloom colour per ribbon, softened toward ink so distinct cover colours never become a striped rainbow.
function blend(c: { r: number; g: number; b: number }, amount: number, r: number, g: number, b: number) { return { r: c.r * amount + r * (1 - amount), g: c.g * amount + g * (1 - amount), b: c.b * amount + b * (1 - amount) } }
function ensureBuffer(w: number, h: number) {
  const bw = Math.max(192, Math.round(w / 5)), bh = Math.max(120, Math.round(h / 5))
  if (!buf) { buf = document.createElement('canvas'); bufCtx = buf.getContext('2d', { alpha: false }) }
  if (buf.width !== bw || buf.height !== bh) { buf.width = bw; buf.height = bh }
  return { b: buf, bw, bh }
}

function draw(ts: number) {
  const cv = canvas.value
  if (!cv) return
  if (!ctx) ctx = cv.getContext('2d', { alpha: false })
  if (!ctx) return
  const dt = Math.min(64, Math.max(4, ts - lastTs || 16)); lastTs = ts
  time += dt / 1000
  const w = window.innerWidth, h = window.innerHeight
  if (W !== w || H !== h) { W = w; H = h; DPR = Math.min(window.devicePixelRatio || 1, 1.25); cv.width = Math.max(1, Math.round(w * DPR)); cv.height = Math.max(1, Math.round(h * DPR)) }
  const follow = 1 - Math.exp(-dt / 1000 * 1.7)
  sm.x += (mouse.x - sm.x) * follow; sm.y += (mouse.y - sm.y) * follow
  const cFollow = 1 - Math.exp(-dt / 1000 * 1.2)
  for (let i = 0; i < 3; i++) { cols[i].r += (targetCols[i].r - cols[i].r) * cFollow; cols[i].g += (targetCols[i].g - cols[i].g) * cFollow; cols[i].b += (targetCols[i].b - cols[i].b) * cFollow }
  const spectra = player.spectrum
  let sum = 0; for (let i = 0; i < spectra.length; i++) sum += Math.max(0, Math.min(1, spectra[i] || 0))
  const eTarget = Math.min(1, sum / Math.max(1, spectra.length) * 4)
  energy += (eTarget - energy) * (1 - Math.exp(-dt / 1000 * 2.2))
  const isLight = document.documentElement.dataset.theme === 'light'
  const { b, bw, bh } = ensureBuffer(w, h)
  if (!bufCtx) return
  const bx = bufCtx
  const t = time
  bx.setTransform(1, 0, 0, 1, 0, 0); bx.globalCompositeOperation = 'source-over'; bx.globalAlpha = 1; bx.lineCap = 'round'; bx.lineJoin = 'round'
  const base = bx.createLinearGradient(0, 0, bw, bh)
  if (isLight) { base.addColorStop(0, '#edf2fb'); base.addColorStop(1, '#f1effa') } else { base.addColorStop(0, '#05070f'); base.addColorStop(0.55, '#070b17'); base.addColorStop(1, '#090d1a') }
  bx.fillStyle = base; bx.fillRect(0, 0, bw, bh)
  // Broad and slow light pools create the main colour; only three fills, no additive stacking or per-frame blur.
  bx.globalCompositeOperation = isLight ? 'source-over' : 'screen'
  const pools = [
    { x: 0.20 + (sm.x - 0.5) * 0.06 + Math.sin(t * 0.085) * 0.035, y: 0.27 + (sm.y - 0.5) * 0.04 + Math.cos(t * 0.073) * 0.025, rx: bw * 0.46, ry: bh * 0.56, c: blend(cols[0], isLight ? 0.25 : 0.62, 9, 14, 28), a: isLight ? 0.13 : 0.24 },
    { x: 0.80 - (sm.x - 0.5) * 0.05 + Math.cos(t * 0.067 + 0.8) * 0.03, y: 0.30 + (sm.y - 0.5) * 0.04 + Math.sin(t * 0.089 + 1.4) * 0.025, rx: bw * 0.48, ry: bh * 0.54, c: blend(cols[1], isLight ? 0.22 : 0.58, 10, 12, 30), a: isLight ? 0.12 : 0.23 },
    { x: 0.54 + (sm.x - 0.5) * 0.04 + Math.sin(t * 0.061 + 2.4) * 0.035, y: 0.91 + Math.cos(t * 0.071 + 0.3) * 0.025, rx: bw * 0.58, ry: bh * 0.46, c: blend(cols[2], isLight ? 0.24 : 0.58, 12, 12, 28), a: isLight ? 0.09 : 0.19 },
  ]
  for (const p of pools) {
    bx.save(); bx.translate(p.x * bw, p.y * bh); bx.scale(1, p.ry / p.rx)
    const g = bx.createRadialGradient(0, 0, 0, 0, 0, p.rx)
    g.addColorStop(0, `rgba(${p.c.r | 0},${p.c.g | 0},${p.c.b | 0},${p.a})`)
    g.addColorStop(0.5, `rgba(${p.c.r | 0},${p.c.g | 0},${p.c.b | 0},${p.a * 0.42})`)
    g.addColorStop(1, `rgba(${p.c.r | 0},${p.c.g | 0},${p.c.b | 0},0)`)
    bx.fillStyle = g; bx.beginPath(); bx.arc(0, 0, p.rx, 0, Math.PI * 2); bx.fill(); bx.restore()
  }
  if (!isLight) {
    // Two long luminous curtains: coherent travelling waves, gentle beat response and a single blend per band.
    bx.globalCompositeOperation = 'lighter'
    const raise = 1 + energy * 0.16
    for (let band = 0; band < 2; band++) {
      const c = blend(cols[band], 0.8, 13, 20, 34)
      const grad = bx.createLinearGradient(0, 0, bw, 0)
      grad.addColorStop(0, 'rgba(0,0,0,0)'); grad.addColorStop(0.24, `rgba(${c.r | 0},${c.g | 0},${c.b | 0},${band === 0 ? 0.14 : 0.12})`)
      grad.addColorStop(0.68, `rgba(${c.r | 0},${c.g | 0},${c.b | 0},${band === 0 ? 0.19 : 0.15})`); grad.addColorStop(1, 'rgba(0,0,0,0)')
      bx.strokeStyle = grad
      const speed = band === 0 ? 0.12 : 0.095
      for (let layer = 0; layer < 3; layer++) {
        bx.beginPath()
        const width = (band === 0 ? 4.8 : 3.4) * raise * (1 + layer * 0.62)
        for (let px = -12; px <= bw + 12; px += 6) {
          const u = px / bw
          const envelope = 0.5 + 0.5 * Math.sin(Math.min(1, Math.max(0, u)) * Math.PI)
          const y = bh * (band === 0 ? 0.38 : 0.62) + Math.sin(u * Math.PI * 2 * 1.32 + t * speed + band * 1.5 + layer * 0.085) * bh * 0.075 * raise * envelope + Math.sin(u * Math.PI * 2 * 2.2 - t * speed * 0.57 + band * 0.9 + layer * 0.05) * bh * 0.022 * raise
          if (px <= -12) bx.moveTo(px, y); else bx.lineTo(px, y)
        }
        bx.lineWidth = width / (1 + layer * 0.55); bx.globalAlpha = 0.42 / (1 + layer * 0.85); bx.stroke()
      }
    }
  }
  // Upscale the tiny field once with hardware bilinear filtering; vignette keeps sidebar and lyrics readable.
  bx.globalAlpha = 1
  ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.globalCompositeOperation = 'source-over'; ctx.globalAlpha = 1; ctx.imageSmoothingEnabled = true; ctx.imageSmoothingQuality = 'high'
  ctx.drawImage(b, 0, 0, bw, bh, 0, 0, cv.width, cv.height)
  ctx.setTransform(DPR, 0, 0, DPR, 0, 0)
  const vig = ctx.createRadialGradient(w * 0.5, h * 0.44, Math.min(w, h) * 0.30, w * 0.5, h * 0.5, Math.max(w, h) * 0.78)
  vig.addColorStop(0, 'rgba(0,0,0,0)'); vig.addColorStop(1, isLight ? 'rgba(89,107,163,0.12)' : 'rgba(2,4,10,0.48)')
  ctx.fillStyle = vig; ctx.fillRect(0, 0, w, h)
}
function frame(ts: number) {
  if (!running) return
  raf = requestAnimationFrame(frame)
  // 30fps is enough for a slow field and cuts composition work in half; stages with their own ambience skip it.
  if (ts - lastDraw < 1000 / 30) return
  if (player.stage !== 'pages' || document.hidden) { lastTs = ts; return }
  lastDraw = ts; draw(ts)
}
function start() { if (!running) { running = true; lastTs = 0; lastDraw = 0; raf = requestAnimationFrame(frame) } }
function stop() { running = false; cancelAnimationFrame(raf) }
function onVis() { if (document.hidden) stop(); else start() }
function onResize() { W = 0; lastDraw = 0 }
onMounted(() => { syncTargets(); window.addEventListener('pointermove', onMove, { passive: true }); window.addEventListener('resize', onResize, { passive: true }); document.addEventListener('visibilitychange', onVis); raf = requestAnimationFrame(frame) })
watch(() => player.palette, syncTargets, { deep: false })
onBeforeUnmount(() => { stop(); window.removeEventListener('pointermove', onMove); window.removeEventListener('resize', onResize); document.removeEventListener('visibilitychange', onVis) })
</script>

<template>
  <canvas ref="canvas" class="aurora-bg" aria-hidden="true"></canvas>
  <div class="aurora-noise" aria-hidden="true"></div>
</template>

<style scoped>
.aurora-bg { position: fixed; inset: 0; width: 100%; height: 100%; z-index: 0; pointer-events: none; }
.aurora-noise { position: fixed; inset: 0; z-index: 1; pointer-events: none; opacity: 0.16; background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='160' height='160'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='0.9' numOctaves='2' stitchTiles='stitch'/%3E%3CfeColorMatrix values='0 0 0 0 1 0 0 0 0 1 0 0 0 0 1 0 0 0 0.045 0'/%3E%3C/filter%3E%3Crect width='100%25' height='100%25' filter='url(%23n)'/%3E%3C/svg%3E"); }
</style>