<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { usePlayerStore } from '@/stores/player'

const player = usePlayerStore()
// While the video stage is visible the aurora canvas is hidden behind an opaque video layer:
// skip the heavy per-frame painting to leave the GPU/compositor to the video.
const canvas = ref<HTMLCanvasElement | null>(null)
let raf = 0
let t = 0
let mouse = { x: 0.5, y: 0.4 }
let sm = { x: 0.5, y: 0.4 }
let running = true
let lastDraw = 0

function onMove(e: PointerEvent) { mouse = { x: e.clientX / window.innerWidth, y: e.clientY / window.innerHeight } }

function parseColor(c: string): [number, number, number] {
  // Accepts hex or hsl() strings from palette.ts
  if (c.startsWith('#')) { const n = parseInt(c.slice(1), 16); return [(n >> 16) & 255, (n >> 8) & 255, n & 255] }
  const m = c.match(/hsla?\(([\d.]+)[ ,]+([\d.]+)%[ ,]+([\d.]+)%/)
  if (!m) return [62, 240, 200]
  const h = Number(m[1]) / 360, s = Number(m[2]) / 100, l = Number(m[3]) / 100
  const f = (n: number) => { const k = (n + h * 12) % 12; const a = s * Math.min(l, 1 - l); return 255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1))) }
  return [f(0), f(8), f(4)]
}

function draw(now = 0) {
  if (!running) return
  raf = requestAnimationFrame(draw)
  if (now - lastDraw < 30) return
  lastDraw = now
  const cv = canvas.value
  if (!cv) return
  if (player.stage === 'video' || document.documentElement.dataset.theme === 'light' && false) { return }
  const ctx = cv.getContext('2d', { alpha: false })
  if (!ctx) return
  const dpr = Math.min(window.devicePixelRatio || 1, 1.5)
  const w = window.innerWidth, h = window.innerHeight
  if (cv.width !== Math.floor(w * dpr) || cv.height !== Math.floor(h * dpr)) { cv.width = Math.floor(w * dpr); cv.height = Math.floor(h * dpr) }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
  t += 0.006
  sm.x += (mouse.x - sm.x) * 0.03; sm.y += (mouse.y - sm.y) * 0.03

  const isLight = document.documentElement.dataset.theme === 'light'
  // Deep ink base with subtle vertical gradient
  const base = ctx.createLinearGradient(0, 0, 0, h)
  if (isLight) { base.addColorStop(0, '#eef2fc'); base.addColorStop(1, '#e4e9fa') } else { base.addColorStop(0, '#05070f'); base.addColorStop(1, '#090c1c') }
  ctx.fillStyle = base; ctx.fillRect(0, 0, w, h)

  // Energy from spectrum drives the aurora glow
  const energy = Math.min(1, player.spectrum.reduce((a, b) => a + b, 0) / 14)
  const pal = player.palette
  const cols = [parseColor(pal.a), parseColor(pal.b), parseColor(pal.c)]
  const blobs = [
    { x: 0.22 + sm.x * 0.08 + Math.sin(t * 0.7) * 0.06, y: 0.30 + sm.y * 0.06 + Math.cos(t * 0.9) * 0.05, r: 0.46 + energy * 0.08, c: cols[0] },
    { x: 0.78 - sm.x * 0.06 + Math.cos(t * 0.6 + 1) * 0.07, y: 0.26 + sm.y * 0.05 + Math.sin(t * 0.8) * 0.06, r: 0.50 + energy * 0.1, c: cols[1] },
    { x: 0.52 + sm.x * 0.05 + Math.sin(t * 0.5 + 2) * 0.08, y: 0.86 - sm.y * 0.04 + Math.cos(t * 0.7 + 1) * 0.05, r: 0.52 + energy * 0.08, c: cols[2] },
  ]
  ctx.globalCompositeOperation = isLight ? 'source-over' : 'lighter'
  for (const b of blobs) {
    const R = Math.max(w, h) * b.r
    const g = ctx.createRadialGradient(b.x * w, b.y * h, 0, b.x * w, b.y * h, R)
    const alpha = isLight ? 0.20 : 0.42 + energy * 0.16
    g.addColorStop(0, `rgba(${b.c[0]},${b.c[1]},${b.c[2]},${alpha})`)
    g.addColorStop(0.35, `rgba(${b.c[0]},${b.c[1]},${b.c[2]},${alpha * 0.45})`)
    g.addColorStop(1, `rgba(${b.c[0]},${b.c[1]},${b.c[2]},0)`)
    ctx.fillStyle = g; ctx.fillRect(0, 0, w, h)
  }
  ctx.globalCompositeOperation = 'source-over'

  // Flowing aurora ribbons (additive light curves)
  if (!isLight) {
    ctx.globalCompositeOperation = 'lighter'
    for (let k = 0; k < 3; k++) {
      const c = cols[k]
      const grad = ctx.createLinearGradient(0, 0, w, 0)
      grad.addColorStop(0, `rgba(${c[0]},${c[1]},${c[2]},0)`)
      grad.addColorStop(0.3 + k * 0.12, `rgba(${c[0]},${c[1]},${c[2]},${0.11 + energy * 0.07})`)
      grad.addColorStop(0.7 - k * 0.1, `rgba(${c[0]},${c[1]},${c[2]},${0.09 + energy * 0.06})`)
      grad.addColorStop(1, `rgba(${c[0]},${c[1]},${c[2]},0)`)
      ctx.strokeStyle = grad
      ctx.lineWidth = 90 + k * 55 + energy * 60
      ctx.filter = 'blur(46px)'
      ctx.beginPath()
      for (let x = -40; x <= w + 40; x += 36) {
        const u = x / w
        const y = h * (0.30 + k * 0.17) + Math.sin(u * 5.2 + t * (1.1 + k * 0.3) + k * 1.9) * (52 + energy * 30) + Math.sin(u * 11 + t * 1.7 + k) * 20
        if (x === -40) ctx.moveTo(x, y); else ctx.lineTo(x, y)
      }
      ctx.stroke()
      ctx.filter = 'none'
    }
    ctx.globalCompositeOperation = 'source-over'
  }

  // Fine film grain overlay for depth (sparse dots, cheap)
  ctx.globalAlpha = isLight ? 0.025 : 0.05
  for (let i = 0; i < 90; i++) {
    const x = (Math.sin(i * 91.7 + t * 3) * 0.5 + 0.5) * w, y = (Math.cos(i * 37.3 + t * 2) * 0.5 + 0.5) * h
    ctx.fillStyle = '#fff'; ctx.fillRect(x, y, 1.4, 1.4)
  }
  ctx.globalAlpha = 1

  // Vignette to keep edges calm
  const vig = ctx.createRadialGradient(w * 0.5, h * 0.45, Math.min(w, h) * 0.25, w * 0.5, h * 0.5, Math.max(w, h) * 0.78)
  vig.addColorStop(0, 'rgba(0,0,0,0)'); vig.addColorStop(1, isLight ? 'rgba(120,130,190,0.18)' : 'rgba(0,0,0,0.55)')
  ctx.fillStyle = vig; ctx.fillRect(0, 0, w, h)
}

function onVis() { running = !document.hidden; if (running) raf = requestAnimationFrame(draw) }
watch(() => player.stage, (st) => { if (st !== 'video' && running) { lastDraw = 0 } })
onMounted(() => { window.addEventListener('pointermove', onMove, { passive: true }); document.addEventListener('visibilitychange', onVis); raf = requestAnimationFrame(draw) })
onBeforeUnmount(() => { running = false; cancelAnimationFrame(raf); window.removeEventListener('pointermove', onMove); document.removeEventListener('visibilitychange', onVis) })
</script>

<template>
  <canvas ref="canvas" class="aurora-bg" aria-hidden="true"></canvas>
  <div class="aurora-noise" aria-hidden="true"></div>
</template>

<style scoped>
.aurora-bg { position: fixed; inset: 0; width: 100%; height: 100%; z-index: 0; pointer-events: none; }
.aurora-noise { position: fixed; inset: 0; z-index: 1; pointer-events: none; opacity: 0.5; background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='160' height='160'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='0.9' numOctaves='2' stitchTiles='stitch'/%3E%3CfeColorMatrix values='0 0 0 0 1 0 0 0 0 1 0 0 0 0 1 0 0 0 0.045 0'/%3E%3C/filter%3E%3Crect width='100%25' height='100%25' filter='url(%23n)'/%3E%3C/svg%3E"); mix-blend-mode: overlay; }
</style>