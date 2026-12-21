// High-performance Canvas danmaku engine: lane-based anti-overlap scrolling comments,
// top/bottom pinned comments and a lightweight rAF loop driven by the video clock.

export interface DanmakuItem { timeMs: number; mode: number; color: number; fontSize: number; text: string }
export interface DanmakuOptions {
  /** Overall opacity 0.2..1 */
  opacity: number
  /** Font scale 0.7..1.4 */
  scale: number
  /** Max fraction of the stage height that scrolling lanes may use (0.35..1) */
  area: number
  /** Max simultaneous scrolling comments */
  density: number
  /** Speed factor 0.6..1.6 (higher = faster) */
  speed: number
  /** Hide scrolling comments (keep pinned ones) */
  blockScroll: boolean
  /** Hide top comments */
  blockTop: boolean
  /** Hide bottom comments */
  blockBottom: boolean
}

export const DEFAULT_DANMAKU_OPTIONS: DanmakuOptions = { opacity: 0.92, scale: 1, area: 0.72, density: 26, speed: 1, blockScroll: false, blockTop: false, blockBottom: false }

interface ActiveItem { text: string; color: string; fontPx: number; mode: number; lane: number; startT: number; width: number; speed: number; duration: number; pinned: boolean }

const SCROLL_DURATION_BASE = 8.2
const PIN_DURATION = 4.2

function colorCss(n: number): string {
  if (!Number.isFinite(n) || n < 0 || n > 0xffffff) return '#ffffff'
  // Very dark colors are unreadable on dark video: lift them.
  const r = (n >> 16) & 255, g = (n >> 8) & 255, b = n & 255
  // Lift colors that are too dark to read over video (dark blue / purple are common in Bilibili danmaku).
  const lum = 0.2126 * r + 0.7152 * g + 0.0722 * b
  if (lum < 96) return '#f4f6ff'
  return '#' + n.toString(16).padStart(6, '0')
}

export class DanmakuRenderer {
  private canvas: HTMLCanvasElement
  private ctx: CanvasRenderingContext2D
  private video: HTMLVideoElement | null = null
  private list: DanmakuItem[] = []
  private active: ActiveItem[] = []
  private nextIndex = 0
  private raf = 0
  private running = false
  private lastT = -1
  private lastFrame = 0
  private opts: DanmakuOptions = { ...DEFAULT_DANMAKU_OPTIONS }
  private lanes: { freeAt: number; lastStart: number; lastWidth: number; lastSpeed: number; pinnedUntil: number }[] = []
  private laneHeight = 32
  private cssW = 0
  private cssH = 0
  private fpsSamples: number[] = []
  private lowFpsStreak = 0
  private onFps?: (fps: number, dropped: boolean) => void
  private widthCache = new Map<string, number>()

  constructor(canvas: HTMLCanvasElement, onFps?: (fps: number, low: boolean) => void) {
    this.canvas = canvas
    const ctx = canvas.getContext('2d', { alpha: true, desynchronized: true })
    if (!ctx) throw new Error('canvas 2d context unavailable')
    this.ctx = ctx
    this.onFps = onFps
  }

  setOptions(partial: Partial<DanmakuOptions>) { this.opts = { ...this.opts, ...partial }; this.layoutLanes() }

  setData(items: DanmakuItem[]) {
    // Only keep classic scrolling (1,2,3) and pinned (4 bottom, 5 top) comments; drop empty/advanced.
    this.list = items.filter((d) => d.text && d.text.trim() && d.mode >= 1 && d.mode <= 5).sort((a, b) => a.timeMs - b.timeMs)
    this.reset()
  }

  attach(video: HTMLVideoElement | null) {
    this.video = video
    this.reset()
    if (video) { this.resize() }
  }

  resize() {
    const rect = this.canvas.getBoundingClientRect()
    const w = Math.max(1, rect.width), h = Math.max(1, rect.height)
    const dpr = Math.min(window.devicePixelRatio || 1, 1.5)
    this.cssW = w; this.cssH = h
    const pw = Math.round(w * dpr), ph = Math.round(h * dpr)
    if (this.canvas.width !== pw || this.canvas.height !== ph) { this.canvas.width = pw; this.canvas.height = ph }
    this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    this.layoutLanes()
  }

  private layoutLanes() {
    const baseFont = 24 * this.opts.scale
    this.laneHeight = Math.round(baseFont * 1.42)
    const rows = Math.max(3, Math.floor((this.cssH * this.opts.area) / this.laneHeight))
    while (this.lanes.length < rows) this.lanes.push({ freeAt: 0, lastStart: -1e9, lastWidth: 0, lastSpeed: 1, pinnedUntil: -1e9 })
    if (this.lanes.length > rows) this.lanes.length = rows
  }

  private reset() { this.active = []; this.nextIndex = 0; this.lastT = -1; for (const l of this.lanes) { l.lastStart = -1e9; l.lastWidth = 0; l.lastSpeed = 1; l.freeAt = 0; l.pinnedUntil = -1e9 } }

  start() { if (this.running) return; this.running = true; this.lastFrame = performance.now(); this.raf = requestAnimationFrame(this.tick) }
  stop() { this.running = false; cancelAnimationFrame(this.raf) }
  clear() { this.active = []; this.ctx.clearRect(0, 0, this.cssW, this.cssH) }

  private tick = (now: number) => {
    if (!this.running) return
    this.raf = requestAnimationFrame(this.tick)
    const dt = now - this.lastFrame; this.lastFrame = now
    if (dt > 0 && dt < 500) {
      const fps = 1000 / dt
      this.fpsSamples.push(fps); if (this.fpsSamples.length > 20) this.fpsSamples.shift()
    }
    this.render(now)
  }

  /** Draw one frame for the current video time. Exposed for deterministic tests. */
  render(now = performance.now()) {
    // Skip all work while the stage is hidden behind other pages (v-show keeps the video playing).
    if (this.canvas.offsetParent === null) return
    const ctx = this.ctx
    if (this.cssW <= 0 || this.cssH <= 0) this.resize()
    const video = this.video
    const t = video ? video.currentTime : 0
    // Seek detection: reset lanes when time jumps backwards or far forward.
    if (this.lastT >= 0 && (t < this.lastT - 0.4 || t > this.lastT + 1.6)) this.reset()
    this.lastT = t
    const playing = !!video && !video.paused && !video.ended
    // Adaptive density: if frame rate is low, draw fewer comments by tightening the lane availability.
    const avgFps = this.fpsSamples.length ? this.fpsSamples.reduce((a, b) => a + b, 0) / this.fpsSamples.length : 60
    const low = avgFps < 24
    if (low) this.lowFpsStreak++ ; else this.lowFpsStreak = 0
    if (this.lowFpsStreak === 45 && this.onFps) this.onFps(Math.round(avgFps), true)

    ctx.clearRect(0, 0, this.cssW, this.cssH)
    if (!video || !playing) { this.drawActive(ctx, t, false); return }

    // Spawn new comments due at this time.
    const list = this.list
    while (this.nextIndex < list.length && list[this.nextIndex].timeMs / 1000 <= t + 0.02) {
      const d = list[this.nextIndex++]
      if (t - d.timeMs / 1000 > 1.2) continue // stale after a stall: skip
      this.spawn(d, t, low)
    }
    this.drawActive(ctx, t, true)
  }

  private measure(text: string, font: string): number {
    const key = font + '|' + text
    const hit = this.widthCache.get(key)
    if (hit !== undefined) return hit
    this.ctx.font = font
    const w = this.ctx.measureText(text).width
    if (this.widthCache.size > 4000) this.widthCache.clear()
    this.widthCache.set(key, w)
    return w
  }

  private spawn(d: DanmakuItem, t: number, low: boolean) {
    const opts = this.opts
    const mode = d.mode
    const scrolling = mode <= 3
    if (scrolling && opts.blockScroll) return
    if (mode === 5 && opts.blockTop) return
    if (mode === 4 && opts.blockBottom) return
    // Dynamic font size: respect source size a bit but normalise extremes.
    const base = d.fontSize && d.fontSize > 0 ? Math.min(36, Math.max(18, d.fontSize)) : 25
    const fontPx = Math.round(base * opts.scale * 0.92)
    const weight = 700
    const font = weight + ' ' + fontPx + 'px "Microsoft YaHei UI", "Segoe UI", "PingFang SC", sans-serif'
    const width = Math.ceil(this.measure(d.text, font))
    const color = colorCss(d.color)
    if (this.active.length >= (low ? Math.floor(opts.density * 0.5) : opts.density)) return
    if (scrolling) {
      const rows = this.lanes.length
      let best = -1; let bestGap = -1e9
      // Choose the freest lane: the one whose previous comment has travelled furthest past the right edge.
      for (let i = 0; i < rows; i++) {
        const l = this.lanes[i]
        if (l.pinnedUntil > t) continue
        const elapsed = t - l.lastStart
        const gap = elapsed > 12 ? 1e6 : this.cssW - (this.cssW - elapsed * l.lastSpeed + l.lastWidth)
        if (gap > bestGap) { bestGap = gap; best = i }
      }
      if (best < 0 || bestGap < width + 44) return
      const l = this.lanes[best]
      // Constant px/s speed for every scrolling comment on this stage: comments can never overtake each other,
      // so the lane gap enforced below stays valid for the whole flight.
      const speed = (this.cssW + 320) / (SCROLL_DURATION_BASE / Math.max(0.4, opts.speed))
      const dur = (this.cssW + width) / speed
      l.lastStart = t; l.lastWidth = width; l.lastSpeed = speed
      this.active.push({ text: d.text, color, fontPx, mode, lane: best, startT: t, width, speed, duration: dur, pinned: false })
    } else {
      // Pinned comments: choose a lane from the top (mode 5) or bottom (mode 4) whose pin time expired.
      const rows = this.lanes.length
      let lane = -1
      const startRow = mode === 5 ? 0 : rows - 1
      for (let k = 0; k < rows; k++) {
        const i = mode === 5 ? k : rows - 1 - k
        if (this.lanes[i].pinnedUntil <= t) { lane = i; break }
      }
      if (lane < 0) return
      this.lanes[lane].pinnedUntil = t + PIN_DURATION
      // keep lastStart as-is: when the pin expires the lane is free again
      this.active.push({ text: d.text, color, fontPx, mode, lane, startT: t, width, speed: 0, duration: PIN_DURATION, pinned: true })
    }
  }

  private drawActive(ctx: CanvasRenderingContext2D, t: number, playing: boolean) {
    const opts = this.opts
    const padTop = 4
    ctx.globalAlpha = Math.max(0.15, Math.min(1, opts.opacity))
    ctx.textBaseline = 'middle'
    ctx.lineJoin = 'round'
    ctx.lineWidth = 3.2
    ctx.strokeStyle = 'rgba(0,0,0,0.78)'
    const keep: ActiveItem[] = []
    for (const it of this.active) {
      const age = t - it.startT
      let x: number; let alpha = 1
      const y = padTop + it.lane * this.laneHeight + this.laneHeight / 2
      if (it.pinned) {
        if (age < 0 || age > it.duration) continue
        if (age < 0.18) alpha = age / 0.18
        else if (age > it.duration - 0.35) alpha = Math.max(0, (it.duration - age) / 0.35)
        x = Math.round((this.cssW - it.width) / 2)
      } else {
        x = this.cssW - age * it.speed
        if (x + it.width < -8 || age < 0) continue
      }
      ctx.globalAlpha = Math.max(0.15, Math.min(1, opts.opacity)) * alpha
      this.drawOne(ctx, it, x, y)
      keep.push(it)
    }
    ctx.globalAlpha = 1
    this.active = keep
  }

  private drawOne(ctx: CanvasRenderingContext2D, it: ActiveItem, x: number, y: number) {
    const font = '700 ' + it.fontPx + 'px "Microsoft YaHei UI", "Segoe UI", "PingFang SC", sans-serif'
    if (ctx.font !== font) ctx.font = font
    ctx.strokeText(it.text, x, y)
    ctx.fillStyle = it.color
    ctx.fillText(it.text, x, y)
  }
}