<script setup lang="ts">
// Standalone transparent desktop-lyrics window. Receives playback state from the main window via Tauri events (with BroadcastChannel as fallback).
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { GripHorizontal, Lock, Unlock, X, Minus, Plus, Palette, Type, AlignCenter, RotateCcw } from 'lucide-vue-next'
import { api, isTauri } from '@/api'
import { applyPaletteAccent, isPlaybackLyricsPayload, mergeDesktopLyricsStyle } from '@/lib/desktopLyricsStyle'
import { desktopLrcSweepRange } from '@/lib/lyricTiming'

interface Style { opacity: number; scale: number; translation: boolean; accent: string; accentB: string; accentCustom: boolean; accentBCustom: boolean; bg: 'transparent' | 'glass' | 'solid'; bgColor: string; showNext: boolean; stroke: boolean; bold: boolean }
const DEFAULT_STYLE: Style = { opacity: 1, scale: 1, translation: true, accent: '#3ef0c8', accentB: '#9d7bff', accentCustom: false, accentBCustom: false, bg: 'transparent', bgColor: '#0a0e1e', showNext: true, stroke: true, bold: true }
const style = ref<Style>({ ...DEFAULT_STYLE })
const title = ref('')
const subtitle = ref('')
interface DWord { startMs: number; endMs: number; text: string }
interface DLine { startMs: number; endMs?: number | null; text: string; translation?: string | null; words?: DWord[] }
const lines = ref<DLine[]>([])
const positionMs = ref(0)
const playing = ref(false)
const hasLyrics = ref(false)
const locked = ref(false)
const showSettings = ref(false)
const active = ref(-1)
let bc: BroadcastChannel | null = null
let unlisteners: (() => void)[] = []
let savePosTimer = 0
let lastSavedPos = ''
let posRestored = false
const POS_KEY = 'wplayer.desktopLyricsPos'

// Keep the native window's move events as the single source of truth; start_dragging() moves
// the OS window but does not set any CSS coordinates in this document.
async function rememberWindowPosition() {
  if (!isTauri() || !posRestored) return
  try {
    const win = (await import('@tauri-apps/api/window')).getCurrentWindow()
    const pos = await win.outerPosition()
    const key = pos.x + ',' + pos.y
    if (key === lastSavedPos) return
    lastSavedPos = key
    localStorage.setItem(POS_KEY, JSON.stringify({ x: pos.x, y: pos.y }))
    void api.lyricsWindowSaveState({ windowPosition: { x: pos.x, y: pos.y } } as any).catch(() => {})
  } catch { /* window teardown */ }
}
function schedulePositionSave() { window.clearTimeout(savePosTimer); savePosTimer = window.setTimeout(() => { void rememberWindowPosition() }, 160) }
async function restoreWindowPosition() {
  if (!isTauri()) return
  try {
    const w = await import('@tauri-apps/api/window')
    const lyricWin: any = w.getCurrentWindow()
    let saved: { x: number; y: number } | null = null
    try { saved = JSON.parse(localStorage.getItem(POS_KEY) || 'null') } catch { saved = null }
    if (!saved) {
      try { const st: any = await api.lyricsWindowReadState(); if (Number.isFinite(st?.windowPosition?.x) && Number.isFinite(st?.windowPosition?.y)) saved = st.windowPosition } catch { /* optional */ }
    }
    // Monitor helpers are module-level exports, not Window instance methods.
    const monitors: any[] = await w.availableMonitors().catch(() => [])
    const size = await lyricWin.outerSize()
    let x = saved?.x; let y = saved?.y
    if (!Number.isFinite(x) || !Number.isFinite(y)) {
      // First run: sit near the bottom center of the primary monitor.
      const primary: any = await w.primaryMonitor().catch(() => null) ?? monitors[0]
      if (primary) { x = Math.round(primary.position.x + (primary.size.width - size.width) / 2); y = Math.round(primary.position.y + primary.size.height - size.height - 92) }
    } else {
      // Display layouts can change between sessions. Keep the remembered position only when a usable slice is still visible.
      const pos = { x: Number(x), y: Number(y) }
      const fits = monitors.some((m: any) => pos.x + size.width > m.position.x + 64 && pos.x < m.position.x + m.size.width - 64 && pos.y + Math.min(36, size.height) > m.position.y && pos.y < m.position.y + m.size.height - 28)
      if (monitors.length && !fits) { const m: any = monitors[0]; pos.x = Math.round(m.position.x + (m.size.width - size.width) / 2); pos.y = Math.round(m.position.y + m.size.height - size.height - 92) }
      x = Math.round(pos.x); y = Math.round(pos.y)
    }
    if (Number.isFinite(x) && Number.isFinite(y)) {
      await lyricWin.setPosition(new w.PhysicalPosition(Math.round(x!), Math.round(y!)))
      lastSavedPos = Math.round(x!) + ',' + Math.round(y!)
    }
  } catch { /* position memory is optional if the window API is unavailable */ } finally { posRestored = true }
}

function loadStyleFromLocal() { try { const raw = localStorage.getItem('wplayer.desktopLyricsStyle'); if (raw) { style.value = mergeDesktopLyricsStyle({ ...DEFAULT_STYLE }, JSON.parse(raw)); localStorage.setItem('wplayer.desktopLyricsStyle', JSON.stringify(style.value)) } } catch { /* ignore */ } }
function saveStyle() { try { localStorage.setItem('wplayer.desktopLyricsStyle', JSON.stringify(style.value)) } catch { /* ignore */ } if (isTauri()) { void api.lyricsWindowSaveState(style.value as any).catch(() => {}); void api.lyricsBroadcast({ style: { ...style.value } } as any).catch(() => {}) } }

function applyState(d: any) {
  if (!d || typeof d !== 'object') return
  // Settings pushes a style-only message through the same channel; apply it immediately without touching the playback clock.
  if (d.style && typeof d.style === 'object') style.value = mergeDesktopLyricsStyle(style.value, d.style)
  if (!isPlaybackLyricsPayload(d)) return
  title.value = d.title ?? title.value; subtitle.value = d.subtitle ?? subtitle.value
  if (Array.isArray(d.lines)) { lines.value = d.lines; hasLyrics.value = d.lines.length > 0 }
  if (typeof d.positionMs === 'number' && Number.isFinite(d.positionMs)) positionMs.value = d.positionMs
  if (typeof d.playing === 'boolean') playing.value = d.playing
  // Explicitly reset the local clock on every broadcast so pause/resume cannot keep a stale monotonic baseline.
  clockMs.value = positionMs.value + 120; clockAt = 0
  if (playing.value) anchorClock()
  else { cancelAnimationFrame(clockRaf); clockRaf = 0 }
  // Song palettes fill untouched colours only; a user-picked accent survives every later broadcast and stays persisted.
  style.value = applyPaletteAccent(style.value, d.accent, d.accentB)
  update()
}
function onMessage(e: MessageEvent) { const d = e.data; if (d && d.type === 'wplayer-lyrics-state') applyState(d) }
function update() {
  if (!lines.value.length) { active.value = -1; return }
  const t = positionMs.value + 120
  let idx = -1
  for (let i = 0; i < lines.value.length; i++) { if (lines.value[i].startMs <= t) idx = i; else break }
  active.value = idx
}
const clockMs = ref(0)
let clockRaf = 0
let clockAt = 0
// Smooth reveal runs from a local monotonic clock, re-anchored on every playback status/seek broadcast.
// A single rAF is alive only while playing, so pausing or idle desktop lyrics consumes no animation frames.
function tickClock(now: number) { offsetNow(performance.now()); if (!playing.value) { clockRaf = 0; return } clockRaf = requestAnimationFrame(tickClock) }
function anchorClock() { offsetNow(performance.now()); if (playing.value && !clockRaf) clockRaf = requestAnimationFrame(tickClock) }
function offsetNow(now: number) { if (!clockAt) { clockAt = now; return } const dt = Math.min(120, Math.max(0, now - clockAt)); clockAt = now; if (playing.value) { const base = Math.max(clockMs.value, positionMs.value + 120); clockMs.value = Math.min((lines.value[active.value]?.endMs ?? clockMs.value + dt), base + dt) } else clockMs.value = positionMs.value + 120 }
watch([positionMs, playing, active], () => { clockMs.value = positionMs.value + 120; clockAt = 0; anchorClock() }, { flush: 'sync' })
watch(active, () => { clockMs.value = positionMs.value + 120; clockAt = 0 })
function wordPct(w: DWord): number { const start = w.startMs; const end = Math.max(start + 1, w.endMs || start + 1); return Math.round(Math.min(1, Math.max(0, (clockMs.value - start) / (end - start))) * 100) }
const cur = computed(() => active.value >= 0 ? lines.value[active.value] : lines.value[0])
const next = computed(() => active.value >= 0 ? lines.value[active.value + 1] : lines.value[1])
// Line-synced LRC (no YRC word timings): reveal the current line as one continuous karaoke sweep
// over its duration. Estimated LRC words stay in the player model; here the native line sweep is smoother.
const lrcSweep = computed(() => desktopLrcSweepRange(cur.value, hasLyrics.value))
const lrcPct = computed(() => { const s = lrcSweep.value; if (!s) return 0; return Math.round(Math.min(1, Math.max(0, (clockMs.value - s.startMs) / Math.max(1, s.endMs - s.startMs))) * 100) })

async function toggleLock() {
  const target = !locked.value
  locked.value = target
  showSettings.value = false
  if (isTauri()) { try { await api.lyricsWindowSetLocked(target) } catch { /* ignore */ } }
}
async function drag(e: PointerEvent) { if (locked.value || (e.target as HTMLElement).closest('button,input,select')) return; if (isTauri()) await api.lyricsWindowDrag().catch(() => {}) }
async function closeWin() {
  if (!isTauri()) { window.close(); return }
  // This webview is about to be destroyed, so tell the main window first over the existing broadcast
  // channel. The store uses windowOpen (not a playback/style field) solely to clear its open indicator.
  await api.lyricsBroadcast({ windowOpen: false } as any).catch(() => {})
  await api.lyricsWindowSet(false).catch(() => {})
}
function resetStyle() { style.value = { ...DEFAULT_STYLE }; saveStyle() }
function setAccent(which: 'accent' | 'accentB', value: string) {
  style.value = which === 'accent' ? { ...style.value, accent: value, accentCustom: true } : { ...style.value, accentB: value, accentBCustom: true }
}
watch(style, () => saveStyle(), { deep: true })

onMounted(async () => {
  loadStyleFromLocal()
  bc = new BroadcastChannel('wplayer-lyrics'); bc.onmessage = onMessage
  if (isTauri()) {
    await restoreWindowPosition()
    try { const saved = await api.lyricsWindowReadState(); if (saved && Object.keys(saved).length) style.value = { ...DEFAULT_STYLE, ...(saved as any) } } catch { /* ignore */ }
    try { const cached = localStorage.getItem('wplayer.lyricsState'); if (cached) applyState(JSON.parse(cached)) } catch { /* ignore */ }
    try { const { listen } = await import('@tauri-apps/api/event')
      unlisteners.push(await listen<any>('lyrics://state', (ev) => applyState(ev.payload)))
      unlisteners.push(await listen<boolean>('lyrics://locked-changed', (ev) => { locked.value = !!ev.payload; if (locked.value) showSettings.value = false }))
      const { getCurrentWindow } = await import('@tauri-apps/api/window')
      const lyrWin = getCurrentWindow()
      unlisteners.push(await lyrWin.onMoved(() => schedulePositionSave()))
      unlisteners.push(await lyrWin.onResized(() => schedulePositionSave()))
    } catch { /* ignore */ }
  }
})
onBeforeUnmount(() => { cancelAnimationFrame(clockRaf); clockRaf = 0; window.clearTimeout(savePosTimer); void rememberWindowPosition(); bc?.close(); unlisteners.forEach((u) => u()) })
</script>

<template>
  <div class="dl-root" :class="[locked ? 'locked' : 'unlocked', style.bg, { playing, 'show-next': style.showNext && !showSettings }]" :style="{ '--dl-a': style.accent, '--dl-b': style.accentB, '--dl-bg': style.bgColor }" @pointerdown="drag" @dblclick="!locked && (showSettings = !showSettings)">
    <div class="dl-main" :style="{ opacity: style.opacity }">
      <div class="dl-cur" :class="{ stroke: style.stroke, bold: style.bold }" :style="{ fontSize: (34 * style.scale) + 'px' }">
        <template v-if="hasLyrics && cur">
          <span v-if="cur.words && cur.words.length" class="dl-kw karaoke-line"><span v-for="(w, wi) in cur.words" :key="wi" class="dl-kw" :style="{ '--sung': wordPct(w) + '%' }" :data-sung="wordPct(w)">{{ w.text }}</span></span>
          <span v-else-if="lrcSweep" class="dl-kw dl-lrc-line karaoke-line" :class="{ 'stroke-fallback': style.stroke }" :style="{ '--sung': lrcPct + '%' }" :data-sung="lrcPct">{{ cur.text }}</span>
          <span v-else class="dl-kw">{{ cur.text }}</span>
          <div v-if="style.translation && cur.translation" class="dl-trans">{{ cur.translation }}</div>
        </template>
        <template v-else>
          <span class="dl-kw">{{ title || 'WPlayer · 桌面歌词' }}</span>
          <div class="dl-trans">{{ subtitle || '播放音乐后这里会显示歌词' }}</div>
        </template>
      </div>
      <div v-if="style.showNext && hasLyrics && next" class="dl-next" :style="{ fontSize: (18 * style.scale) + 'px' }">{{ next.text }}</div>
    </div>

    <!-- Settings popover (shown on double click or via the gear button while unlocked) -->
    <div v-if="showSettings && !locked" class="dl-settings" @pointerdown.stop @dblclick.stop>
      <div class="dl-set-row"><span>背景</span><div class="dl-seg"><button v-for="b in (['transparent', 'glass', 'solid'] as const)" :key="b" :class="{ on: style.bg === b }" @click="style.bg = b">{{ b === 'transparent' ? '透明' : b === 'glass' ? '毛玻璃' : '纯色' }}</button></div></div>
      <label v-if="style.bg === 'solid'" class="dl-set-row"><span>背景颜色</span><input type="color" v-model="style.bgColor" /></label>
      <label class="dl-set-row"><span>不透明度 <b>{{ Math.round(style.opacity * 100) }}%</b></span><input type="range" min="0.25" max="1" step="0.05" v-model.number="style.opacity" /></label>
      <label class="dl-set-row"><span>字号 <b>{{ Math.round(style.scale * 100) }}%</b></span><input type="range" min="0.6" max="1.8" step="0.05" v-model.number="style.scale" /></label>
            <label class="dl-set-row"><span>主色</span><input type="color" :value="style.accent" @input="setAccent('accent', ($event.target as HTMLInputElement).value)" /></label>
            <label class="dl-set-row"><span>辅色</span><input type="color" :value="style.accentB" @input="setAccent('accentB', ($event.target as HTMLInputElement).value)" /></label>
      <div class="dl-set-checks">
        <label><input type="checkbox" v-model="style.translation" /> 显示翻译</label>
        <label><input type="checkbox" v-model="style.showNext" /> 显示下一句</label>
        <label><input type="checkbox" v-model="style.stroke" /> 文字描边阴影</label>
        <label><input type="checkbox" v-model="style.bold" /> 加粗</label>
      </div>
      <div class="dl-set-foot"><span class="muted">双击歌词显示/隐藏设置 · 托盘或 Alt+Shift+U 解锁</span><button @click="resetStyle"><RotateCcw :size="12" /> 恢复默认</button></div>
    </div>

    <div class="dl-toolbar" v-show="!locked && !showSettings" @dblclick.stop>
      <button title="锁定并鼠标穿透（托盘菜单或 Alt+Shift+U 解锁）" @click.stop="toggleLock"><Lock :size="14" /></button>
      <span class="dl-sep"></span>
      <button title="降低不透明度" @click.stop="style.opacity = Math.max(0.25, style.opacity - 0.08)"><Minus :size="13" /></button>
      <button title="提高不透明度" @click.stop="style.opacity = Math.min(1, style.opacity + 0.08)"><Plus :size="13" /></button>
      <span class="dl-sep"></span>
      <button title="缩小字号" @click.stop="style.scale = Math.max(0.6, style.scale - 0.1)"><span style="font-size:11px">A-</span></button>
      <button title="放大字号" @click.stop="style.scale = Math.min(1.8, style.scale + 0.1)"><span style="font-size:13px">A+</span></button>
      <span class="dl-sep"></span>
      <button :class="{ on: style.translation }" title="翻译" @click.stop="style.translation = !style.translation"><Palette :size="14" /></button>
      <button :class="{ on: showSettings }" title="歌词设置" @click.stop="showSettings = !showSettings"><Type :size="14" /></button>
      <span class="dl-drag-hint" title="按住空白处拖动窗口"><GripHorizontal :size="15" /></span>
      <button title="关闭桌面歌词" @click.stop="closeWin"><X :size="15" /></button>
    </div>
    <div v-if="locked" class="dl-locked-tip"><Lock :size="11" /> 已锁定鼠标穿透 · 托盘菜单或 Alt+Shift+U 解锁</div>
  </div>
</template>

<style scoped>
.dl-root { position: fixed; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; overflow: hidden; border-radius: 0; border: 1px solid transparent; background: transparent; color: #fff; }
.dl-root.glass { border-radius: 20px; border-color: rgba(255,255,255,0.14); background: linear-gradient(160deg, rgba(10,14,30,0.62), rgba(16,10,34,0.56)); backdrop-filter: blur(20px) saturate(140%); -webkit-backdrop-filter: blur(20px) saturate(140%); box-shadow: 0 14px 40px -16px rgba(0,0,0,0.6); }
.dl-root.solid { border-radius: 20px; border-color: rgba(255,255,255,0.12); background: var(--dl-bg); }
.dl-main { position: relative; z-index: 2; text-align: center; padding: 6px 28px; max-width: 96%; min-width: 0; width: 100%; }
.dl-cur { font-weight: 800; letter-spacing: 0.01em; line-height: 1.25; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.dl-cur.bold { font-weight: 800; } .dl-cur:not(.bold) { font-weight: 500; }
.dl-cur.stroke { text-shadow: 0 1px 2px rgba(0,0,0,0.85), 0 0 1px rgba(0,0,0,0.9), 0 0 10px color-mix(in srgb, var(--dl-a) 22%, transparent); }
.dl-kw { display: inline-block; color: #ffffff; }
/* Active karaoke uses a text-clipped white gradient. Keep its rules more specific than the
   generic playing color so they are not overridden while audio is playing. */
/* Contrast comes from the gradient itself: an accent-tinted unsung area followed by white ink.
   A fixed 50% stop only ever animated the first half of each word; let --sung carry the boundary. */
.dl-root.playing .karaoke-line { color: color-mix(in srgb, var(--dl-a) 60%, #cfd7ee); }
.dl-root.playing .karaoke-line > .dl-kw, .dl-root.playing .dl-kw.karaoke-line { color: inherit; background-image: linear-gradient(90deg, #ffffff 0 var(--sung, 0%), color-mix(in srgb, var(--dl-a) 44%, #ccd5ee) var(--sung, 0%) 100%); background-repeat: no-repeat; background-size: 100% 100%; -webkit-background-clip: text; background-clip: text; -webkit-text-fill-color: transparent; text-shadow: none; }
.dl-root.playing .dl-lrc-line.stroke-fallback { -webkit-text-stroke: 0.5px color-mix(in srgb, var(--dl-a) 58%, #1b2137); filter: drop-shadow(0 1px 1.5px rgba(0,0,0,0.75)); }
/* Plain LRC: the whole line is one sweeping span; pauses show the complete neutral line. */
.dl-lrc-line { display: inline-block; max-width: 100%; overflow: hidden; text-overflow: ellipsis; vertical-align: bottom; }
.dl-root.playing .dl-kw { color: #ffffff; }
.dl-root:not(.playing) .karaoke-line > .dl-kw, .dl-root:not(.playing) .dl-kw.karaoke-line { color: rgba(242, 246, 255, 0.9); background: none; -webkit-text-fill-color: currentColor; }
.dl-root:not(.playing) .dl-kw { color: rgba(242, 246, 255, 0.9); }
.dl-cur:not(.bold) { font-weight: 650; }
.dl-trans { margin-top: 4px; font-size: 0.52em; font-weight: 500; color: rgba(236,240,255,0.9); text-shadow: 0 1px 4px rgba(0,0,0,0.75); }
.dl-next { margin-top: 6px; font-weight: 600; color: rgba(226,232,255,0.62); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; text-shadow: 0 1px 4px rgba(0,0,0,0.75); }
.dl-toolbar { position: absolute; z-index: 4; top: 6px; right: 10px; display: flex; align-items: center; gap: 2px; padding: 3px 8px; border-radius: 99px; background: rgba(8,10,22,0.6); border: 1px solid rgba(255,255,255,0.12); opacity: 0; transition: opacity 0.2s; backdrop-filter: blur(10px); }
.dl-root.unlocked:hover .dl-toolbar { opacity: 1; }
.dl-toolbar button { width: 26px; height: 26px; display: grid; place-items: center; border-radius: 50%; color: rgba(255,255,255,0.82); }
.dl-toolbar button:hover { background: rgba(255,255,255,0.14); color: #fff; }
.dl-toolbar button.on { color: var(--dl-a); }
.dl-sep { width: 1px; height: 14px; background: rgba(255,255,255,0.16); margin: 0 3px; }
.dl-drag-hint { display: grid; place-items: center; color: rgba(255,255,255,0.45); cursor: move; width: 24px; }
.dl-settings { position: absolute; z-index: 6; right: 10px; top: 8px; width: 300px; max-height: calc(100% - 16px); overflow-y: auto; padding: 12px 14px; border-radius: 16px; background: rgba(10,14,28,0.94); border: 1px solid rgba(255,255,255,0.14); box-shadow: 0 18px 44px -14px rgba(0,0,0,0.8); display: flex; flex-direction: column; gap: 7px; text-align: left; }
.dl-set-row { display: flex; align-items: center; justify-content: space-between; gap: 10px; font-size: 12px; color: rgba(232,236,255,0.9); }
.dl-set-row b { color: var(--dl-a); font-weight: 600; margin-left: 4px; }
.dl-set-row input[type='range'] { width: 140px; accent-color: var(--dl-a); }
.dl-set-row input[type='color'] { width: 36px; height: 22px; border: none; background: transparent; padding: 0; }
.dl-seg { display: flex; gap: 4px; }
.dl-seg button { padding: 3px 9px; border-radius: 99px; font-size: 11.5px; color: rgba(232,236,255,0.75); background: rgba(255,255,255,0.08); }
.dl-seg button.on { background: var(--dl-a); color: #06121a; font-weight: 700; }
.dl-set-checks { display: grid; grid-template-columns: 1fr 1fr; gap: 4px 10px; font-size: 12px; color: rgba(232,236,255,0.85); }
.dl-set-checks label { display: flex; align-items: center; gap: 5px; }
.dl-set-checks input { accent-color: var(--dl-a); }
.dl-set-foot { display: flex; align-items: center; justify-content: space-between; gap: 8px; margin-top: 2px; font-size: 10.5px; }
.dl-set-foot button { display: inline-flex; align-items: center; gap: 3px; color: var(--dl-a); font-size: 11px; }
.dl-locked-tip { position: absolute; left: 50%; bottom: 3px; transform: translateX(-50%); display: inline-flex; align-items: center; gap: 4px; padding: 1px 8px; border-radius: 99px; font-size: 10px; color: rgba(255,255,255,0.75); background: rgba(8,10,22,0.55); white-space: nowrap; opacity: 0; transition: opacity 0.2s; pointer-events: none; }
.dl-root.locked:hover .dl-locked-tip { opacity: 1; }
</style>
