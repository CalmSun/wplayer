<script setup lang="ts">
// Standalone transparent window (#/desktop-lyrics). Receives playback state from the main window via BroadcastChannel.
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { GripHorizontal, Lock, Unlock, X, Minus, Plus, Palette } from 'lucide-vue-next'
import { api, isTauri } from '@/api'

const title = ref('')
const subtitle = ref('')
const lines = ref<{ startMs: number; text: string; translation?: string | null }[]>([])
const positionMs = ref(0)
const playing = ref(false)
const hasLyrics = ref(false)
const locked = ref(false)
const opacity = ref(Number(localStorage.getItem('wplayer.lyricsOpacity') ?? '0.92'))
const fontScale = ref(Number(localStorage.getItem('wplayer.lyricsScale') ?? '1'))
const showTranslation = ref(localStorage.getItem('wplayer.lyricsTranslation') !== '0')
const accent = ref(localStorage.getItem('wplayer.lyricsAccent') || '#3ef0c8')
const accentB = ref(localStorage.getItem('wplayer.lyricsAccentB') || '#9d7bff')
const active = ref(-1)
let bc: BroadcastChannel | null = null

function onMessage(e: MessageEvent) {
  const d = e.data
  if (!d || d.type !== 'wplayer-lyrics-state') return
  title.value = d.title ?? ''; subtitle.value = d.subtitle ?? ''
  if (d.lines) { lines.value = d.lines; hasLyrics.value = d.lines.length > 0 }
  positionMs.value = d.positionMs ?? 0; playing.value = !!d.playing
  if (d.accent) accent.value = d.accent
  if (d.accentB) accentB.value = d.accentB
  update()
}
function update() {
  if (!lines.value.length) { active.value = -1; return }
  const t = positionMs.value
  let idx = -1
  for (let i = 0; i < lines.value.length; i++) { if (lines.value[i].startMs <= t) idx = i; else break }
  active.value = idx
}
const cur = computed(() => active.value >= 0 ? lines.value[active.value] : lines.value[0])
const next = computed(() => active.value >= 0 ? lines.value[active.value + 1] : lines.value[1])
function toggleLock() { locked.value = !locked.value; if (isTauri()) void api.lyricsWindowPassthrough(locked.value).catch(() => {}) }
async function drag(e: PointerEvent) { if (locked.value || (e.target as HTMLElement).closest('button,input')) return; if (isTauri()) await api.lyricsWindowDrag().catch(() => {}) }
async function closeWin() { if (isTauri()) await api.lyricsWindowSet(false).catch(() => {}); else window.close() }
function changeOpacity(d: number) { opacity.value = Math.max(0.25, Math.min(1, opacity.value + d)); localStorage.setItem('wplayer.lyricsOpacity', String(opacity.value)) }
function changeScale(d: number) { fontScale.value = Math.max(0.75, Math.min(1.6, fontScale.value + d)); localStorage.setItem('wplayer.lyricsScale', String(fontScale.value)) }
function toggleTrans() { showTranslation.value = !showTranslation.value; localStorage.setItem('wplayer.lyricsTranslation', showTranslation.value ? '1' : '0') }
onMounted(() => { bc = new BroadcastChannel('wplayer-lyrics'); bc.onmessage = onMessage })
onBeforeUnmount(() => { bc?.close() })
</script>

<template>
  <div class="dl-root" :class="{ locked, playing }" :style="{ '--dl-a': accent, '--dl-b': accentB }" @pointerdown="drag">
    <div class="dl-glow"></div>
    <div class="dl-main" :style="{ opacity }">
      <div class="dl-cur" :style="{ fontSize: (34 * fontScale) + 'px' }">
        <template v-if="hasLyrics && cur">
          <span class="dl-kw">{{ cur.text }}</span>
          <div v-if="showTranslation && cur.translation" class="dl-trans">{{ cur.translation }}</div>
        </template>
        <template v-else>
          <span class="dl-kw">{{ title || 'WPlayer · 桌面歌词' }}</span>
          <div class="dl-trans">{{ subtitle || '播放音乐后这里会显示歌词' }}</div>
        </template>
      </div>
      <div v-if="hasLyrics && next" class="dl-next" :style="{ fontSize: (18 * fontScale) + 'px' }">{{ next.text }}</div>
    </div>
    <div class="dl-toolbar" v-show="!locked">
      <button title="锁定并鼠标穿透" @click.stop="toggleLock"><Lock :size="14" /></button>
      <span class="dl-sep"></span>
      <button title="降低不透明度" @click.stop="changeOpacity(-0.08)"><Minus :size="13" /></button>
      <button title="提高不透明度" @click.stop="changeOpacity(0.08)"><Plus :size="13" /></button>
      <span class="dl-sep"></span>
      <button title="缩小字号" @click.stop="changeScale(-0.1)"><span style="font-size:11px">A-</span></button>
      <button title="放大字号" @click.stop="changeScale(0.1)"><span style="font-size:13px">A+</span></button>
      <span class="dl-sep"></span>
      <button :class="{ on: showTranslation }" title="翻译" @click.stop="toggleTrans"><Palette :size="14" /></button>
      <span class="dl-drag-hint" title="按住空白处拖动窗口"><GripHorizontal :size="15" /></span>
      <button title="关闭桌面歌词" @click.stop="closeWin"><X :size="15" /></button>
    </div>
    <button v-if="locked" class="dl-unlock" title="解锁桌面歌词" @click.stop="toggleLock"><Unlock :size="14" /></button>
  </div>
</template>

<style scoped>
.dl-root { position: fixed; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; border-radius: 22px; overflow: hidden; border: 1px solid rgba(255,255,255,0.14); background: linear-gradient(160deg, rgba(10,14,30,0.78), rgba(16,10,34,0.72)); backdrop-filter: blur(22px) saturate(140%); -webkit-backdrop-filter: blur(22px) saturate(140%); box-shadow: 0 18px 50px -16px rgba(0,0,0,0.7), inset 0 1px 0 rgba(255,255,255,0.08); color: #fff; font-family: var(--font-display); }
.dl-glow { position: absolute; inset: 0; background: radial-gradient(60% 120% at 20% 30%, color-mix(in srgb, var(--dl-a) 30%, transparent), transparent 70%), radial-gradient(60% 120% at 80% 70%, color-mix(in srgb, var(--dl-b) 28%, transparent), transparent 70%); pointer-events: none; }
.dl-main { position: relative; z-index: 2; text-align: center; padding: 8px 36px; max-width: 96%; min-width: 0; width: 100%; }
.dl-cur { font-weight: 800; letter-spacing: 0.01em; line-height: 1.25; text-shadow: 0 2px 10px rgba(0,0,0,0.65), 0 0 26px color-mix(in srgb, var(--dl-a) 45%, transparent); }
.dl-kw { display: inline-block; background: linear-gradient(90deg, #ffffff 0%, #ffffff 55%, var(--dl-a) 80%, var(--dl-b) 100%); -webkit-background-clip: text; background-clip: text; color: transparent; background-size: 220% 100%; animation: dlshine 3.2s ease-in-out infinite alternate; }
.dl-root:not(.playing) .dl-kw { animation-play-state: paused; }
@keyframes dlshine { from { background-position: 0% 50%; } to { background-position: 100% 50%; } }
.dl-trans { margin-top: 6px; font-size: 0.55em; font-weight: 500; color: rgba(230,235,255,0.78); text-shadow: 0 1px 4px rgba(0,0,0,0.6); }
.dl-next { margin-top: 8px; font-weight: 600; color: rgba(214,222,255,0.52); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; text-shadow: 0 1px 4px rgba(0,0,0,0.55); }
.dl-toolbar { position: absolute; z-index: 4; top: 8px; right: 12px; display: flex; align-items: center; gap: 2px; padding: 4px 8px; border-radius: 99px; background: rgba(8,10,22,0.55); border: 1px solid rgba(255,255,255,0.12); opacity: 0; transition: opacity 0.2s; backdrop-filter: blur(10px); }
.dl-root:hover .dl-toolbar { opacity: 1; }
.dl-toolbar button { width: 26px; height: 26px; display: grid; place-items: center; border-radius: 50%; color: rgba(255,255,255,0.8); }
.dl-toolbar button:hover { background: rgba(255,255,255,0.14); color: #fff; }
.dl-toolbar button.on { color: var(--dl-a); }
.dl-sep { width: 1px; height: 14px; background: rgba(255,255,255,0.16); margin: 0 3px; }
.dl-drag-hint { display: grid; place-items: center; color: rgba(255,255,255,0.45); cursor: move; width: 24px; }
.dl-unlock { position: absolute; right: 10px; top: 10px; z-index: 5; width: 28px; height: 28px; border-radius: 50%; display: grid; place-items: center; color: rgba(255,255,255,0.7); background: rgba(8,10,22,0.5); opacity: 0.35; }
.dl-unlock:hover { opacity: 1; }
</style>
