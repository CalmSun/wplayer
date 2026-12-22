<script setup lang="ts">
// Standalone transparent desktop-lyrics window. Receives playback state from the main window via Tauri events (with BroadcastChannel as fallback).
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { GripHorizontal, Lock, Unlock, X, Minus, Plus, Palette, Type, AlignCenter, RotateCcw } from 'lucide-vue-next'
import { api, isTauri } from '@/api'

interface Style { opacity: number; scale: number; translation: boolean; accent: string; accentB: string; bg: 'transparent' | 'glass' | 'solid'; bgColor: string; showNext: boolean; stroke: boolean; bold: boolean }
const DEFAULT_STYLE: Style = { opacity: 1, scale: 1, translation: true, accent: '#3ef0c8', accentB: '#9d7bff', bg: 'transparent', bgColor: '#0a0e1e', showNext: true, stroke: true, bold: true }
const style = ref<Style>({ ...DEFAULT_STYLE })
const title = ref('')
const subtitle = ref('')
const lines = ref<{ startMs: number; text: string; translation?: string | null }[]>([])
const positionMs = ref(0)
const playing = ref(false)
const hasLyrics = ref(false)
const locked = ref(false)
const showSettings = ref(false)
const active = ref(-1)
let bc: BroadcastChannel | null = null
let unlisteners: (() => void)[] = []

function loadStyleFromLocal() { try { const raw = localStorage.getItem('wplayer.desktopLyricsStyle'); if (raw) style.value = { ...DEFAULT_STYLE, ...JSON.parse(raw) } } catch { /* ignore */ } }
function saveStyle() { try { localStorage.setItem('wplayer.desktopLyricsStyle', JSON.stringify(style.value)) } catch { /* ignore */ } if (isTauri()) void api.lyricsWindowSaveState(style.value as any).catch(() => {}) }

function applyState(d: any) {
  if (!d || typeof d !== 'object') return
  title.value = d.title ?? title.value; subtitle.value = d.subtitle ?? subtitle.value
  if (Array.isArray(d.lines)) { lines.value = d.lines; hasLyrics.value = d.lines.length > 0 }
  positionMs.value = d.positionMs ?? 0; playing.value = !!d.playing
  if (d.accent) style.value.accent = d.accent
  if (d.accentB) style.value.accentB = d.accentB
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
const cur = computed(() => active.value >= 0 ? lines.value[active.value] : lines.value[0])
const next = computed(() => active.value >= 0 ? lines.value[active.value + 1] : lines.value[1])

async function toggleLock() {
  const target = !locked.value
  locked.value = target
  showSettings.value = false
  if (isTauri()) { try { await api.lyricsWindowSetLocked(target) } catch { /* ignore */ } }
}
async function drag(e: PointerEvent) { if (locked.value || (e.target as HTMLElement).closest('button,input,select')) return; if (isTauri()) await api.lyricsWindowDrag().catch(() => {}) }
async function closeWin() { if (isTauri()) await api.lyricsWindowSet(false).catch(() => {}); else window.close() }
function resetStyle() { style.value = { ...DEFAULT_STYLE }; saveStyle() }
watch(style, () => saveStyle(), { deep: true })

onMounted(async () => {
  loadStyleFromLocal()
  bc = new BroadcastChannel('wplayer-lyrics'); bc.onmessage = onMessage
  if (isTauri()) {
    try { const saved = await api.lyricsWindowReadState(); if (saved && Object.keys(saved).length) style.value = { ...DEFAULT_STYLE, ...(saved as any) } } catch { /* ignore */ }
    try { const cached = localStorage.getItem('wplayer.lyricsState'); if (cached) applyState(JSON.parse(cached)) } catch { /* ignore */ }
    try { const { listen } = await import('@tauri-apps/api/event')
      unlisteners.push(await listen<any>('lyrics://state', (ev) => applyState(ev.payload)))
      unlisteners.push(await listen<boolean>('lyrics://locked-changed', (ev) => { locked.value = !!ev.payload; if (locked.value) showSettings.value = false }))
    } catch { /* ignore */ }
  }
})
onBeforeUnmount(() => { bc?.close(); unlisteners.forEach((u) => u()) })
</script>

<template>
  <div class="dl-root" :class="[locked ? 'locked' : 'unlocked', style.bg, { playing, 'show-next': style.showNext && !showSettings }]" :style="{ '--dl-a': style.accent, '--dl-b': style.accentB, '--dl-bg': style.bgColor }" @pointerdown="drag" @dblclick="!locked && (showSettings = !showSettings)">
    <div class="dl-main" :style="{ opacity: style.opacity }">
      <div class="dl-cur" :class="{ stroke: style.stroke, bold: style.bold }" :style="{ fontSize: (34 * style.scale) + 'px' }">
        <template v-if="hasLyrics && cur">
          <span class="dl-kw">{{ cur.text }}</span>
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
    <div v-if="showSettings && !locked" class="dl-settings" @pointerdown.stop>
      <div class="dl-set-row"><span>背景</span><div class="dl-seg"><button v-for="b in (['transparent', 'glass', 'solid'] as const)" :key="b" :class="{ on: style.bg === b }" @click="style.bg = b">{{ b === 'transparent' ? '透明' : b === 'glass' ? '毛玻璃' : '纯色' }}</button></div></div>
      <label v-if="style.bg === 'solid'" class="dl-set-row"><span>背景颜色</span><input type="color" v-model="style.bgColor" /></label>
      <label class="dl-set-row"><span>不透明度 <b>{{ Math.round(style.opacity * 100) }}%</b></span><input type="range" min="0.25" max="1" step="0.05" v-model.number="style.opacity" /></label>
      <label class="dl-set-row"><span>字号 <b>{{ Math.round(style.scale * 100) }}%</b></span><input type="range" min="0.6" max="1.8" step="0.05" v-model.number="style.scale" /></label>
      <label class="dl-set-row"><span>主色</span><input type="color" v-model="style.accent" /></label>
      <label class="dl-set-row"><span>辅色</span><input type="color" v-model="style.accentB" /></label>
      <div class="dl-set-checks">
        <label><input type="checkbox" v-model="style.translation" /> 显示翻译</label>
        <label><input type="checkbox" v-model="style.showNext" /> 显示下一句</label>
        <label><input type="checkbox" v-model="style.stroke" /> 文字描边阴影</label>
        <label><input type="checkbox" v-model="style.bold" /> 加粗</label>
      </div>
      <div class="dl-set-foot"><span class="muted">双击歌词显示/隐藏设置 · 托盘或 Alt+Shift+U 解锁</span><button @click="resetStyle"><RotateCcw :size="12" /> 恢复默认</button></div>
    </div>

    <div class="dl-toolbar" v-show="!locked && !showSettings">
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
.dl-root.playing .dl-kw { background: linear-gradient(90deg, #ffffff 0%, #ffffff 55%, color-mix(in srgb, var(--dl-a) 88%, white) 80%, color-mix(in srgb, var(--dl-b) 88%, white) 100%); -webkit-background-clip: text; background-clip: text; color: transparent; background-size: 220% 100%; animation: dlshine 3.6s ease-in-out infinite alternate; }
.dl-cur:not(.stroke) .dl-kw { filter: none; }
@keyframes dlshine { from { background-position: 0% 50%; } to { background-position: 100% 50%; } }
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
