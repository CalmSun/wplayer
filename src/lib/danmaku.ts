// High-performance Canvas danmaku engine: lane-based anti-overlap scrolling comments,
// top/bottom pinned comments and a lightweight rAF loop driven by a video clock.
//
// The same module also builds libass ASS scripts for the native libmpv surface. Both renderers
// share the option meanings (opacity / scale / area / density / speed / block flags) so that
// toggling danmaku or changing them in the settings popover behaves identically in the DOM
// <video> fallback and in the native mpv player.

import { isDanmakuBlocked, parseDanmakuBlockRules } from './danmakuBlock'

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
  /** Keyword rules (substring match, case-insensitive): matching comments are hidden in Canvas and ASS equally. */
  blockKeywords: string[]
}

export const DEFAULT_DANMAKU_OPTIONS: DanmakuOptions = { opacity: 0.92, scale: 1, area: 0.72, density: 26, speed: 1, blockScroll: false, blockTop: false, blockBottom: false, blockKeywords: [] }

/** Anything that can act as a playback clock (an HTMLVideoElement or the mpv state poller). */
export interface DanmakuClock { readonly currentTime: number; readonly paused: boolean; readonly ended: boolean }

interface ActiveItem { text: string; color: string; fontPx: number; mode: number; lane: number; startT: number; width: number; speed: number; duration: number; pinned: boolean }

const SCROLL_DURATION_BASE = 8.2
const PIN_DURATION = 4.2
/** Only classic scrolling (1-3) and pinned (4 bottom, 5 top) comments are rendered. */
const isSupportedMode = (mode: number) => mode >= 1 && mode <= 5

function colorCss(n: number): string {
  if (!Number.isFinite(n) || n < 0 || n > 0xffffff) return '#ffffff'
  // Very dark colors are unreadable on dark video: lift them.
  const r = (n >> 16) & 255, g = (n >> 8) & 255, b = n & 255
  // Lift colors that are too dark to read over video (dark blue / purple are common in Bilibili danmaku).
  const lum = 0.2126 * r + 0.7152 * g + 0.0722 * b
  if (lum < 96) return '#f4f6ff'
  return '#' + n.toString(16).padStart(6, '0')
}

function clamp(v: number, lo: number, hi: number, fallback: number): number {
  return Number.isFinite(v) ? Math.min(hi, Math.max(lo, v)) : fallback
}

/** Effective (sanitised) options with the same bounds for both renderers. */
export function normalizeDanmakuOptions(opts: Partial<DanmakuOptions> = {}): DanmakuOptions {
  return {
    opacity: clamp(opts.opacity ?? DEFAULT_DANMAKU_OPTIONS.opacity, 0.2, 1, DEFAULT_DANMAKU_OPTIONS.opacity),
    scale: clamp(opts.scale ?? DEFAULT_DANMAKU_OPTIONS.scale, 0.7, 1.4, DEFAULT_DANMAKU_OPTIONS.scale),
    area: clamp(opts.area ?? DEFAULT_DANMAKU_OPTIONS.area, 0.35, 1, DEFAULT_DANMAKU_OPTIONS.area),
    density: Math.round(clamp(opts.density ?? DEFAULT_DANMAKU_OPTIONS.density, 4, 80, DEFAULT_DANMAKU_OPTIONS.density)),
    speed: clamp(opts.speed ?? DEFAULT_DANMAKU_OPTIONS.speed, 0.6, 1.6, DEFAULT_DANMAKU_OPTIONS.speed),
    blockScroll: !!opts.blockScroll, blockTop: !!opts.blockTop, blockBottom: !!opts.blockBottom,
    blockKeywords: parseDanmakuBlockRules(opts.blockKeywords ?? []),
  }
}

export class DanmakuRenderer {
  private canvas: HTMLCanvasElement
  private ctx: CanvasRenderingContext2D
  private clock: DanmakuClock | null = null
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
  /** True right after a data change / seek / re-show: in-flight comments must be reconstructed. */
  private primeNeeded = true
  private listDirty = false

  constructor(canvas: HTMLCanvasElement, onFps?: (fps: number, low: boolean) => void) {
    this.canvas = canvas
    const ctx = canvas.getContext('2d', { alpha: true, desynchronized: true })
    if (!ctx) throw new Error('canvas 2d context unavailable')
    this.ctx = ctx
    this.onFps = onFps
  }

  setOptions(partial: Partial<DanmakuOptions>) { this.opts = normalizeDanmakuOptions({ ...this.opts, ...partial }); this.widthCache.clear(); this.layoutLanes(); this.primeNeeded = true }

  setData(items: DanmakuItem[]) {
    // Only keep classic scrolling (1,2,3) and pinned (4 bottom, 5 top) comments; drop empty/advanced.
    this.list = (items || []).filter((d) => d && typeof d.text === 'string' && d.text.trim() && isSupportedMode(Number(d.mode))).slice().sort((a, b) => a.timeMs - b.timeMs)
    this.listDirty = true
    this.reset()
  }

  /** Attach the HTMLVideoElement used as clock (DOM fallback player). */
  attach(video: HTMLVideoElement | null) {
    this.clock = video
    this.reset()
    if (video) { this.resize() }
  }

  /** Attach any custom clock (mpv state), or null to detach. */
  setClock(clock: DanmakuClock | null) {
    this.clock = clock
    this.primeNeeded = true
  }

  resize() {
    const rect = this.canvas.getBoundingClientRect()
    const w = Math.max(1, rect.width), h = Math.max(1, rect.height)
    if (w === this.cssW && h === this.cssH && this.canvas.width > 0) { this.layoutLanes(); return }
    const dpr = Math.min((typeof window !== 'undefined' ? window.devicePixelRatio : 0) || 1, 1.5)
    this.cssW = w; this.cssH = h
    const pw = Math.round(w * dpr), ph = Math.round(h * dpr)
    if (this.canvas.width !== pw || this.canvas.height !== ph) { this.canvas.width = pw; this.canvas.height = ph }
    this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
    this.layoutLanes()
    // Lane geometry changed: comments currently on screen are re-seeded on the next frame.
    this.primeNeeded = true
  }

  private layoutLanes() {
    const baseFont = 24 * this.opts.scale
    this.laneHeight = Math.max(16, Math.round(baseFont * 1.42))
    const rows = Math.max(3, Math.floor((this.cssH * this.opts.area) / this.laneHeight))
    while (this.lanes.length < rows) this.lanes.push({ freeAt: 0, lastStart: -1e9, lastWidth: 0, lastSpeed: 1, pinnedUntil: -1e9 })
    if (this.lanes.length > rows) this.lanes.length = rows
  }

  private reset() { this.active = []; this.nextIndex = 0; this.lastT = -1; this.primeNeeded = true; for (const l of this.lanes) { l.lastStart = -1e9; l.lastWidth = 0; l.lastSpeed = 1; l.freeAt = 0; l.pinnedUntil = -1e9 } }

  start() { if (this.running) return; this.running = true; this.lastFrame = performance.now(); this.raf = requestAnimationFrame(this.tick) }
  stop() { this.running = false; cancelAnimationFrame(this.raf) }
  /** Clear the visible comments and reset the schedule (pause toggle-back, explicit clear). */
  clear() { this.active = []; this.ctx.clearRect(0, 0, this.cssW, this.cssH); this.reset() }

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

  private fontOf(fontPx: number) { return '700 ' + fontPx + 'px "Microsoft YaHei UI", "Segoe UI", "PingFang SC", sans-serif' }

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

  private fontPxFor(d: DanmakuItem): number {
    const base = d.fontSize && d.fontSize > 0 ? Math.min(36, Math.max(18, d.fontSize)) : 25
    return Math.round(base * this.opts.scale * 0.92)
  }

  private scrollingSpeed(): number { return (this.cssW + 320) / (SCROLL_DURATION_BASE / Math.max(0.4, this.opts.speed)) }

  /** Draw one frame for the current clock time. Exposed for deterministic tests. */
  render(now = performance.now()) {
    // Skip all work while the stage is hidden behind other pages (v-show keeps the video playing).
    if (this.canvas.offsetParent === null || this.canvas.clientWidth === 0) return
    const ctx = this.ctx
    // The canvas may have been hidden (display:none gives a 1x1 rect) when data arrived: always re-check real size.
    if (this.cssW <= 1 || this.cssH <= 1 || this.listDirty || Math.abs(this.canvas.clientWidth - this.cssW) > 1 || Math.abs(this.canvas.clientHeight - this.cssH) > 1) { this.resize(); this.listDirty = false }
    if (this.cssW <= 0 || this.cssH <= 0) return
    const clock = this.clock
    const t = clock ? clock.currentTime : 0
    // Seek detection: reset lanes when time jumps backwards or far forward (also catches long stalls / re-show).
    if (this.lastT >= 0 && (t < this.lastT - 0.4 || t > this.lastT + 1.6)) this.reset()
    this.lastT = t
    const playing = !!clock && !clock.paused && !clock.ended
    // Adaptive density: if frame rate is low, draw fewer comments by tightening the lane availability.
    const avgFps = this.fpsSamples.length ? this.fpsSamples.reduce((a, b) => a + b, 0) / this.fpsSamples.length : 60
    const low = avgFps < 24
    if (low) this.lowFpsStreak++; else this.lowFpsStreak = 0
    if (this.lowFpsStreak === 45 && this.onFps) this.onFps(Math.round(avgFps), true)

    ctx.clearRect(0, 0, this.cssW, this.cssH)
    if (!clock) { this.drawActive(ctx); return }

    // Reconstruct comments that are already in flight at time t (initial async load, seeks, paused frames, toggling back on).
    if (this.primeNeeded) { this.prime(t, low); this.primeNeeded = false }

    if (playing) {
      // Spawn new comments due at this time.
      const list = this.list
      while (this.nextIndex < list.length && list[this.nextIndex].timeMs / 1000 <= t + 0.02) {
        const d = list[this.nextIndex++]
        if (t - d.timeMs / 1000 > 1.2) continue // stale after a stall: skip
        this.spawn(d, t, low)
      }
    }
    this.drawActive(ctx)
  }

  private allowed(d: DanmakuItem): boolean {
    if (!isSupportedMode(d.mode)) return false
    if (d.mode <= 3 && this.opts.blockScroll) return false
    if (d.mode === 5 && this.opts.blockTop) return false
    if (d.mode === 4 && this.opts.blockBottom) return false
    if (isDanmakuBlocked(d.text, this.opts.blockKeywords)) return false
    return true
  }

  /** Re-create the scrolling / pinned comments that should be visible at time t. */
  private prime(t: number, low: boolean) {
    this.active = []
    for (const l of this.lanes) { l.lastStart = -1e9; l.lastWidth = 0; l.lastSpeed = 1; l.pinnedUntil = -1e9 }
    const list = this.list
    const speed = this.scrollingSpeed()
    const maxLife = SCROLL_DURATION_BASE / Math.max(0.4, this.opts.speed) + 0.2
    // Binary search the first comment that could still be on screen at t.
    let lo = 0, hi = list.length
    while (lo < hi) { const mid = (lo + hi) >> 1; if (list[mid].timeMs / 1000 < t - maxLife) lo = mid + 1; else hi = mid }
    let idx = lo
    for (; idx < list.length; idx++) {
      const d = list[idx]; const s = d.timeMs / 1000
      if (s > t + 0.02) break
      if (!this.allowed(d) || !d.text.trim()) continue
      if (d.mode <= 3) {
        const fontPx = this.fontPxFor(d)
        const width = Math.ceil(this.measure(d.text, this.fontOf(fontPx)))
        const dur = (this.cssW + width) / speed
        if (t - s >= dur || t < s - 0.02) continue
        this.spawn(d, t, low, s)
      } else if (t - s < PIN_DURATION && t >= s - 0.02) {
        this.spawn(d, t, low, s)
      }
    }
    this.nextIndex = idx
  }

  /** Place a comment. origin is the wall-clock start of its flight (defaults to now); seeding passes the real start time. Returns whether it was placed. */
  private spawn(d: DanmakuItem, t: number, low: boolean, origin?: number): boolean {
    const opts = this.opts
    const mode = d.mode
    const scrolling = mode <= 3
    if (!this.allowed(d)) return false
    // Dynamic font size: respect source size a bit but normalise extremes.
    const fontPx = this.fontPxFor(d)
    const font = this.fontOf(fontPx)
    const width = Math.ceil(this.measure(d.text, font))
    const color = colorCss(d.color)
    const cap = low ? Math.floor(opts.density * 0.5) : opts.density
    if (this.active.length >= cap) return false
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
      if (best < 0 || bestGap < width + 44) return false
      const l = this.lanes[best]
      // Constant px/s speed for every scrolling comment on this stage: comments can never overtake each other,
      // so the lane gap enforced below stays valid for the whole flight.
      const speed = this.scrollingSpeed()
      const dur = (this.cssW + width) / speed
      const startT = origin ?? t
      l.lastStart = startT; l.lastWidth = width; l.lastSpeed = speed
      this.active.push({ text: d.text, color, fontPx, mode, lane: best, startT, width, speed, duration: dur, pinned: false })
      return true
    } else {
      // Pinned comments: choose a lane from the top (mode 5) or bottom (mode 4) whose pin time expired.
      const rows = this.lanes.length
      let lane = -1
      for (let k = 0; k < rows; k++) {
        const i = mode === 5 ? k : rows - 1 - k
        if (this.lanes[i].pinnedUntil <= t) { lane = i; break }
      }
      if (lane < 0) return false
      const startT = origin ?? t
      this.lanes[lane].pinnedUntil = startT + PIN_DURATION
      this.active.push({ text: d.text, color, fontPx, mode, lane, startT, width, speed: 0, duration: PIN_DURATION, pinned: true })
      return true
    }
  }

  private drawActive(ctx: CanvasRenderingContext2D) {
    const t = this.lastT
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
    const font = this.fontOf(it.fontPx)
    if (ctx.font !== font) ctx.font = font
    ctx.strokeText(it.text, x, y)
    ctx.fillStyle = it.color
    ctx.fillText(it.text, x, y)
  }
}

// ── ASS script builder for libmpv / libass ────────────────────────────────────

/** ASS primary/outline colour is &HAABBGGRR: convert a 0xRRGGBB integer to BBGGRR hex. */
function assBgr(color: number): string {
  const n = Number.isFinite(color) && color >= 0 && color <= 0xffffff ? Math.floor(color) : 0xffffff
  const r = (n >> 16) & 0xff, g = (n >> 8) & 0xff, b = n & 0xff
  return [b, g, r].map((x) => x.toString(16).padStart(2, '0')).join('').toUpperCase()
}

/** ASS alpha: 00 = opaque, FF = transparent. */
function assAlpha(opacity: number): string {
  const a = Math.round((1 - clamp(opacity, 0, 1, 0.92)) * 255)
  return a.toString(16).padStart(2, '0').toUpperCase()
}

/** ASS timestamp H:MM:SS.cc with centisecond rounding that never yields ':60.00'. */
export function assTime(ms: number): string {
  const cs = Math.max(0, Math.round((Number.isFinite(ms) ? ms : 0) / 10))
  const h = Math.floor(cs / 360000), m = Math.floor((cs % 360000) / 6000), s = Math.floor((cs % 6000) / 100), c = cs % 100
  return h + ':' + String(m).padStart(2, '0') + ':' + String(s).padStart(2, '0') + '.' + String(c).padStart(2, '0')
}

/** Parse an ASS timestamp back to milliseconds. */
export function parseAssTime(s: string): number {
  const m = /^(\d+):(\d{2}):(\d{2})\.(\d{2})$/.exec(String(s).trim())
  if (!m) return 0
  return (Number(m[1]) * 3600 + Number(m[2]) * 60 + Number(m[3])) * 1000 + Number(m[4]) * 10
}

/** Escape overrides / line breaks so user text is drawn literally by libass. */
export function assEscape(text: string): string {
  return String(text ?? '').replace(/[\u0000-\u0008\u000b-\u001f]/g, '').replace(/[{}]/g, '').replace(/\\/g, '＼').replace(/\r?\n|\r/g, ' ').trim()
}

function estimateTextWidth(text: string, fs: number): number {
  let w = 0
  for (const ch of text) w += ch.charCodeAt(0) < 0x2e80 ? fs * 0.58 : fs * 1.02
  return w
}

/** Pick PlayResX/PlayResY matching the video aspect so text is never stretched on non-16:9 videos. */
function playRes(aspect?: number): { W: number; H: number } {
  const H = 1080
  if (aspect && Number.isFinite(aspect) && aspect > 0.2 && aspect < 5) return { W: Math.round(H * aspect), H }
  return { W: 1920, H }
}

/**
 * Build a complete ASS document for the given comments.
 * Coordinates use a PlayRes matching the video aspect; colours are converted RGB -> ASS BGR.
 * The result is deterministic for the same list + options.
 */
export function buildDanmakuAss(list: DanmakuItem[], options: Partial<DanmakuOptions> = {}, videoAspect?: number): string {
  const o = normalizeDanmakuOptions(options)
  const { W, H } = playRes(videoAspect)
  const fs = Math.round(42 * o.scale)
  const alpha = assAlpha(o.opacity)
  const outline = '&H' + assAlpha(Math.min(1, 0.45 + o.opacity * 0.25)) + '000000'
  const head = '[Script Info]\nScriptType: v4.00+\nPlayResX: ' + W + '\nPlayResY: ' + H + '\nWrapStyle: 2\nScaledBorderAndShadow: yes\nYCbCr Matrix: TV.709\n\n'
    + '[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n'
    + 'Style: Scroll,Microsoft YaHei UI,' + fs + ',&H' + alpha + 'FFFFFF,&H' + alpha + 'FFFFFF,' + outline + ',&H00000000,-1,0,0,0,100,100,0,0,1,2,0,7,0,0,0,1\n'
    + 'Style: Fix,Microsoft YaHei UI,' + fs + ',&H' + alpha + 'FFFFFF,&H' + alpha + 'FFFFFF,' + outline + ',&H00000000,-1,0,0,0,100,100,0,0,1,2,0,8,0,0,0,1\n\n'
    + '[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n'
  const items = (list || []).filter((d) => d && typeof d.text === 'string' && d.text.trim() && isSupportedMode(Number(d.mode))).slice().sort((a, b) => a.timeMs - b.timeMs)
  const lines: string[] = []
  const rows = Math.max(4, Math.min(24, Math.round(16 * o.area / 0.72)))
  // Geometry of every placed scrolling comment on its lane, so the next one only enters after
  // the previous one has fully entered plus a horizontal gap (no overlap, no overtaking).
  // Geometry of every placed scrolling comment on its lane: entry time at the right edge and
  // travel speed. A lane is free for the next comment once the previous one has fully entered
  // plus a 60px gap; comments on the same lane share one speed so they can never overtake.
  const lanePrev: { start: number; width: number }[] = new Array(rows).fill(null).map(() => ({ start: -1e9, width: 0 }))
  const speed = (W + 320) / (SCROLL_DURATION_BASE / o.speed) // script units per second
  const scrollDur = (SCROLL_DURATION_BASE / o.speed) * 1000
  const pinSlots = Math.max(2, Math.round(rows / 3))
  const pinTopFree: number[] = new Array(pinSlots).fill(0)
  const pinBottomFree: number[] = new Array(pinSlots).fill(0)
  const pinDur = 4500
  // Density counts scrolling comments visible at the same time.
  const cap = Math.max(2, Math.round(o.density * mpyDensityFactor(W, H)))
  let count = 0
  let scrollEnds: number[] = []
  const maxEvents = 20000
  for (const d of items) {
    if (count >= maxEvents) break
    if (isDanmakuBlocked(d.text, o.blockKeywords)) continue
    const text = assEscape(d.text)
    if (!text) continue
    const t0 = Math.max(0, Number.isFinite(d.timeMs) ? d.timeMs : 0)
    // \c expects &HBBGGRR& and \alpha&HAA& takes AA=00 opaque. They are independent overrides:
    // the old builder wrote RGB into the BGR slot and emitted the alpha in an invalid position.
    const ctag = '\\c&H' + assBgr(d.color) + '&\\alpha&H' + alpha + '&'
    if (d.mode === 5 || d.mode === 4) {
      if (d.mode === 5 && o.blockTop) continue
      if (d.mode === 4 && o.blockBottom) continue
      const pool = d.mode === 5 ? pinTopFree : pinBottomFree
      // Fixed \pos slots: reuse only a slot whose pin time has elapsed, otherwise drop the overflow comment.
      const slot = pool.findIndex((free) => free <= t0)
      if (slot < 0) continue
      pool[slot] = t0 + pinDur
      // Top pinned: stacked from the top; bottom pinned: stacked upward from the bottom.
      const yPos = d.mode === 5 ? Math.round(H * 0.045 + slot * fs * 1.55) : Math.round(H * 0.93 - slot * fs * 1.55)
      const an = d.mode === 5 ? 8 : 2
      lines.push('Dialogue: 1,' + assTime(t0) + ',' + assTime(t0 + pinDur) + ',Fix,,0,0,0,,' + '{\\an' + an + '\\pos(' + Math.round(W / 2) + ',' + yPos + ')' + ctag + '}' + text)
      count++
      continue
    }
    if (o.blockScroll) continue
    const widthEst = Math.max(1, estimateTextWidth(text, fs))
    // Density: at most cap scrolling comments crossing the screen at once.
    scrollEnds = scrollEnds.filter((e) => e > t0)
    if (scrollEnds.length >= cap) continue
    // Free lanes: time for this comment to fully enter = width/speed; the previous one must already be in by then (+60px gap).
    let picked = -1
    for (let i = 0; i < rows; i++) {
      const prev = lanePrev[i]
      const prevTailIn = prev.start + (prev.width / speed) * 1000
      const myHeadIn = t0 + (widthEst / speed) * 1000
      if (prevTailIn + (60 / speed) * 1000 <= myHeadIn) { picked = i; break }
    }
    if (picked < 0) {
      let least = 0
      for (let i = 1; i < rows; i++) if (lanePrev[i].start + lanePrev[i].width / speed * 1000 < lanePrev[least].start + lanePrev[least].width / speed * 1000) least = i
      const prev = lanePrev[least]
      const elapsed = ((t0 - prev.start) / 1000) * speed
      // Distance between the previous comment's left edge and the right edge = elapsed - prev.width.
      if (elapsed - prev.width >= 60 + widthEst) picked = least
    }
    if (picked < 0) continue
    lanePrev[picked] = { start: t0, width: widthEst }
    const y = Math.round(H * 0.055 + picked * fs * 1.5)
    if (y > H * (0.08 + o.area * 0.8)) continue
    const x1 = W + Math.round(fs * 0.5)
    const x2 = -Math.ceil(widthEst) - Math.round(fs * 0.5)
    lines.push('Dialogue: 0,' + assTime(t0) + ',' + assTime(t0 + scrollDur) + ',Scroll,,0,0,0,,' + '{\\move(' + x1 + ',' + y + ',' + x2 + ',' + y + ')' + ctag + '}' + text)
    scrollEnds.push(t0 + scrollDur)
    count++
  }
  return head + lines.join('\n') + (lines.length ? '\n' : '')
}
/** libass sizes fonts in script resolution units; density is normalised against the 1080p reference. */
function mpyDensityFactor(W: number, H: number): number { return Math.max(0.5, Math.min(2.5, H / 1080)) }

/**
 * Build a plain bottom-centred ASS subtitle script for Bilibili online captions. mpv draws this on its native
 * video surface via libass, so captions stay visible during hardware playback where a DOM overlay would be
 * covered by the native child window. Times are converted from subtitle timeline milliseconds.
 */
export interface NativeSubtitleLine { startMs: number; endMs?: number | null; text: string }
export function buildOnlineSubtitleAss(lines: readonly NativeSubtitleLine[], videoAspect?: number): string {
  const { W, H } = playRes(videoAspect)
  const fs = Math.round(H / 1080 * 46)
  const head = '[Script Info]\nScriptType: v4.00+\nPlayResX: ' + W + '\nPlayResY: ' + H + '\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n'
    + '[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n'
    + 'Style: Caption,Microsoft YaHei UI,' + fs + ',&H00FFFFFF,&H00FFFFFF,&H00101010,&H80000000,-1,0,0,0,100,100,0,0,1,2,0,2,40,40,' + Math.round(H * 0.075) + ',1\n\n'
    + '[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n'
  const rows: string[] = []
  for (const line of lines || []) {
    // ASS text cannot contain raw newlines or override blocks. Online AI captions occasionally carry
    // HTML/markup fragments or control characters; strip those so no malformed/garbled caption is emitted.
    const raw = String(line?.text ?? '')
      .replace(/<[^>]+>/g, '')
      .replace(/\{\\[^}]*\}/g, '')
      .replace(/[\u0000-\u0008\u000b-\u001f]/g, '')
      .replace(/\r?\n/g, '\\N')
      .replace(/[{}]/g, '')
      .trim()
    if (!raw) continue
    const start = Math.max(0, Number.isFinite(Number(line.startMs)) ? Number(line.startMs) : 0)
    const end = Number.isFinite(Number(line.endMs)) && Number(line.endMs) > start ? Number(line.endMs) : start + 3500
    if (end <= start || start > 20 * 3600 * 1000) continue
    rows.push('Dialogue: 0,' + assTime(start) + ',' + assTime(end) + ',Caption,,0,0,0,,' + raw)
  }
  return head + rows.join('\n') + (rows.length ? '\n' : '')
}

/** Combine scrolling/pinned danmaku and timed captions into ONE libmpv subtitle track. mpv allows only one selected
 * subtitle id, so separate `WPlayer 弹幕` and caption tracks would suppress each other; this lays timed captions into
 * the danmaku ASS instead (both rely on libass). Empty danmaku keeps captions visible; empty captions return base.
 */
export function buildDanmakuAndCaptionsAss(list: DanmakuItem[], options: Partial<DanmakuOptions> = {}, captions: readonly NativeSubtitleLine[] = [], videoAspect?: number): string {
  const base = buildDanmakuAss(list, options, videoAspect)
  if (!captions || !captions.length) return base
  const cap = buildOnlineSubtitleAss(captions, videoAspect)
  const style = cap.split('\n').find((l) => l.startsWith('Style: Caption,'))
  const dialogues = cap.split('\n').filter((l) => l.startsWith('Dialogue:'))
  if (!style || !dialogues.length) return base
  const merged = base.replace('\n\n[Events]', '\n' + style + '\n\n[Events]')
  return merged + (merged.endsWith('\n') ? '' : '\n') + dialogues.join('\n') + '\n'
}
