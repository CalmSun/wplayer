<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { Play, Pause, SkipBack, SkipForward, Volume2, VolumeX, Maximize, PictureInPicture2, Captions, CaptionsOff, MessageSquare, MessageSquareOff, ArrowLeft, Heart, LoaderCircle, RotateCcw } from 'lucide-vue-next'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'
import { useLibraryStore } from '@/stores/library'
import { api } from '@/api'

const player = usePlayerStore()
const nav = useNavStore()
const library = useLibraryStore()
const wrap = ref<HTMLDivElement | null>(null)
const videoRef = ref<HTMLVideoElement | null>(null)
const controlsVisible = ref(true)
const subtitles = ref<{ lan: string; lanDoc: string; url: string }[]>([])
const activeSub = ref<string>('')
const subText = ref('')
const subLines = ref<{ startMs: number; endMs?: number | null; text: string }[]>([])
let hideTimer = 0
let lastMove = 0
const descOpen = ref(false)
const detailDesc = ref('')

const current = computed(() => player.current)
const isBili = computed(() => current.value?.source === 'bilibili')
const isNetease = computed(() => current.value?.source === 'netease')
const likedNow = computed(() => isNetease.value && library.likedIds.includes(Number(current.value?.nativeId ?? current.value?.id.replace('ne:', ''))))
const elapsed = computed(() => player.positionMs / 1000)

onMounted(() => {
  player.videoEl = videoRef.value
  if (player.current) { void startFromCurrent(0) }
  window.addEventListener('mousemove', wake)
})
onBeforeUnmount(() => { window.removeEventListener('mousemove', wake); if (player.videoEl === videoRef.value) player.videoEl = null; player.teardownVideo() })

async function startFromCurrent(startMs: number) {
  const c = player.current
  if (!c) return
  if (c.source === 'local' && c.localPath) { try { await player.startLocalVideo(c, startMs, true) } catch (e) { player.toast((e as Error).message, 'error') } }
  else if (c.source === 'bilibili') {
    try {
      await player.startBilibili(c, startMs, true)
      const bvid = c.nativeId ?? c.id.replace('bili:', '')
      if (c.cid) {
        const d = await api.biliView(bvid).catch(() => null)
        detailDesc.value = d?.desc ?? ''
        const subs = await api.biliSubtitles(bvid, c.cid, d?.aid ?? 0).catch(() => [])
        subtitles.value = subs
        if (subs.length) { activeSub.value = subs[0].url; const lyr = await api.biliSubtitle(subs[0].url).catch(() => null); subLines.value = lyr?.lines ?? [] }
      }
    } catch (e) { player.toast((e as Error).message, 'error') }
  }
}

function bindMedia() {
  const el = videoRef.value
  if (!el) return
  player.videoEl = el
}
watch(videoRef, (el) => { if (el) player.videoEl = el })

function onTime() { const el = videoRef.value; if (!el) return; player.positionMs = Math.round(el.currentTime * 1000); if (!el.duration || !Number.isFinite(el.duration)) player.durationMs = Math.max(player.durationMs, player.positionMs); else player.durationMs = Math.round(el.duration * 1000); player.playing = !el.paused && !el.ended; updateSub() }
function onMeta() { const el = videoRef.value; if (!el) return; if (Number.isFinite(el.duration) && el.duration > 0) { player.durationMs = Math.round(el.duration * 1000); const c = player.current; if (c?.source === 'local' && isTauriSafe()) void api.setVideoDuration(c.id, player.durationMs).catch(() => {}) } player.loading = false }
function isTauriSafe() { return '__TAURI_INTERNALS__' in window }
function onPlay() { player.playing = true; player.loading = false }
function onPause() { player.playing = false }
function onWaiting() { player.loading = true }
function onPlaying() { player.loading = false; player.playing = true }
function onEnded() { player.playing = false; player.onEnded() }
function onError() { if (videoRef.value?.getAttribute('src')) { player.loading = false; player.toast('视频加载失败，可能是画质、版权或网络限制', 'error') } }

function updateSub() {
  if (!subLines.value.length) return
  const t = player.positionMs
  let txt = ''
  for (const l of subLines.value) { if (l.startMs <= t && (l.endMs == null || t <= l.endMs)) txt = l.text }
  subText.value = txt
}
async function selectSub(url: string) { activeSub.value = url; if (!url) { subLines.value = []; subText.value = ''; return } const lyr = await api.biliSubtitle(url).catch(() => null); subLines.value = lyr?.lines ?? [] }

function togglePlay() { const el = videoRef.value; if (!el) return; if (el.paused) void el.play().catch(() => {}) ; else el.pause() }
function seekBy(delta: number) { const el = videoRef.value; if (!el) return; el.currentTime = Math.max(0, Math.min(el.duration || 0, el.currentTime + delta)); player.positionMs = Math.round(el.currentTime * 1000) }
function seekTo(e: PointerEvent) { const el = videoRef.value; const bar = (e.currentTarget as HTMLElement); const r = bar.getBoundingClientRect(); const ratio = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)); if (el && Number.isFinite(el.duration)) { el.currentTime = ratio * el.duration; player.positionMs = Math.round(el.currentTime * 1000) } }
async function toggleFullscreen() { const el = wrap.value; if (!el) return; if (document.fullscreenElement) await document.exitFullscreen().catch(() => {}); else await el.requestFullscreen().catch(() => {}) }
async function togglePip() { const el = videoRef.value; if (!el) return; try { if (document.pictureInPictureElement) await document.exitPictureInPicture(); else await el.requestPictureInPicture() } catch { player.toast('当前环境不支持画中画', 'info') } }
function wake() { const now = Date.now(); if (now - lastMove < 60) return; lastMove = now; controlsVisible.value = true; window.clearTimeout(hideTimer); hideTimer = window.setTimeout(() => { if (player.playing) controlsVisible.value = false }, 2600) }
function onKey(e: KeyboardEvent) { if ((e.target as HTMLElement)?.tagName === 'INPUT') return; if (e.key === 'ArrowRight') seekBy(5); else if (e.key === 'ArrowLeft') seekBy(-5); else if (e.key === 'ArrowUp') void player.setVolume(player.volume + 0.05); else if (e.key === 'ArrowDown') void player.setVolume(player.volume - 0.05) }
onMounted(() => window.addEventListener('keydown', onKey))
onBeforeUnmount(() => { window.removeEventListener('keydown', onKey); window.clearTimeout(hideTimer) })
function fmt(ms: number) { const s = Math.floor(Math.max(0, ms) / 1000); return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0') }
function exitStage() { player.fullPlayerOpen = false; if (current.value?.source === 'local') { /* keep playing audio? stop video */ } player.teardownVideo(); player.playing = false }
async function toggleLike() { const c = player.current; if (!c || c.source !== 'netease') return; if (!library.neteaseAccount) { player.toast('登录网易云音乐后即可喜欢歌曲', 'info'); return } try { const id = Number(c.nativeId ?? c.id.replace('ne:', '')); await api.neLike(id, !likedNow.value); await library.refreshLikes() } catch (e) { player.toast((e as Error).message, 'error') } }
</script>

<template>
  <section v-if="current" ref="wrap" class="video-stage fade-up" :class="{ idle: !controlsVisible && player.playing }" @pointermove="wake">
    <div class="vs-backdrop"></div>
    <video ref="videoRef" class="vs-video" playsinline preload="auto" :poster="current.coverUrl || undefined"
      @timeupdate="onTime" @loadedmetadata="onMeta" @play="onPlay" @pause="onPause" @waiting="onWaiting" @playing="onPlaying" @ended="onEnded" @error="onError" @click="togglePlay" @dblclick="toggleFullscreen"></video>

    <!-- Top overlay -->
    <div class="vs-top">
      <button class="glass-chip" @click="exitStage"><ArrowLeft :size="16" /> 返回</button>
      <div class="vs-title">
        <div class="vs-eyebrow mono">{{ current.source === 'local' ? 'LOCAL VIDEO' : current.source === 'netease' ? 'NETEASE MV' : 'BILIBILI' }}</div>
        <div class="vs-name ellipsis">{{ current.title }}</div>
        <div class="vs-owner ellipsis">{{ current.subtitle }}</div>
      </div>
      <div class="vs-top-actions">
        <span class="chip violet" v-if="isBili">哔哩哔哩</span>
        <button v-if="isBili" class="glass-chip" :class="{ on: player.danmakuOn }" @click="player.toggleDanmaku()"><MessageSquare v-if="player.danmakuOn" :size="15" /><MessageSquareOff v-else :size="15" /> 弹幕 {{ player.danmaku.length || '' }}</button>
        <button v-if="subtitles.length" class="glass-chip" @click="selectSub(activeSub ? '' : subtitles[0].url)"><CaptionsOff v-if="activeSub" :size="15" /><Captions v-else :size="15" /> 字幕</button>
        <button v-if="isNetease" class="glass-chip" @click="toggleLike"><Heart :size="15" :fill="likedNow ? 'currentColor' : 'none'" /> {{ likedNow ? '已喜欢' : '喜欢' }}</button>
        <button class="glass-chip" @click="togglePip"><PictureInPicture2 :size="15" /> 画中画</button>
      </div>
    </div>

    <!-- Danmaku layer -->
    <div v-if="isBili && player.danmakuOn" class="dm-layer" aria-hidden="true">
      <div v-for="(d, i) in player.danmaku.filter((x) => Math.abs(x.timeMs / 1000 - elapsed) < 4.2 && x.mode < 6).slice(0, 26)" :key="i" class="dm-item" :class="{ top: d.mode === 5 }" :style="{ top: (d.mode === 5 ? 10 + (i % 5) * 9 : 8 + ((i * 37) % 62)) + '%', color: '#' + d.color.toString(16).padStart(6, '0'), animationDuration: (d.mode === 5 ? 4.2 : 8 + ((i * 13) % 30) / 10) + 's', animationDelay: '-' + ((d.mode === 5 ? 4.2 : 8) - Math.abs(d.timeMs / 1000 - elapsed)) + 's', fontSize: Math.max(15, Math.min(26, (d.fontSize || 25) * 0.82)) + 'px' }">{{ d.text }}</div>
    </div>
    <div v-if="subText" class="vs-subtitle">{{ subText }}</div>

    <!-- Center loading / play hint -->
    <div v-if="player.loading || player.videoResolving" class="vs-center"><LoaderCircle :size="40" class="spin" /><span>正在解析视频流…</span></div>
    <button v-else-if="!player.playing" class="vs-bigplay" @click="togglePlay"><Play :size="34" fill="currentColor" /></button>

    <!-- Bottom controls -->
    <div class="vs-bottom">
      <div class="vs-progress" @pointerdown="seekTo"><div class="vs-progress-fill" :style="{ width: (player.progress * 100) + '%' }"></div><div class="vs-progress-thumb" :style="{ left: (player.progress * 100) + '%' }"></div></div>
      <div class="vs-ctrls">
        <button class="vs-btn" @click="togglePlay"><LoaderCircle v-if="player.loading" :size="22" class="spin" /><Pause v-else-if="player.playing" :size="22" fill="currentColor" /><Play v-else :size="22" fill="currentColor" /></button>
        <button class="vs-btn" title="上一首" @click="player.prev()"><SkipBack :size="19" /></button>
        <button class="vs-btn" title="下一首" @click="player.next()"><SkipForward :size="19" /></button>
        <button class="vs-btn" title="后退 5 秒" @click="seekBy(-5)"><RotateCcw :size="17" /></button>
        <span class="vs-time mono">{{ fmt(player.positionMs) }} <span class="muted">/ {{ fmt(player.durationMs) }}</span></span>
        <div class="grow"></div>
        <span v-if="current.badges?.length" class="vs-quality chip">{{ current.badges[0] }}</span>
        <button class="vs-btn" title="静音" @click="player.toggleMute()"><VolumeX v-if="player.muted || player.volume <= 0.001" :size="18" /><Volume2 v-else :size="18" /></button>
        <input class="vs-vol" type="range" min="0" max="1" step="0.01" :value="player.muted ? 0 : player.volume" @input="player.setVolume(Number(($event.target as HTMLInputElement).value))" />
        <button class="vs-btn" title="全屏" @click="toggleFullscreen"><Maximize :size="18" /></button>
      </div>
    </div>

    <!-- Side info panel -->
    <Transition name="slide-info">
      <aside v-if="descOpen && isBili" class="vs-info glass-strong">
        <div class="row" style="justify-content:space-between"><h3>视频简介</h3><button class="icon-btn" @click="descOpen = false">✕</button></div>
        <p>{{ detailDesc || '暂无简介' }}</p>
        <button class="btn sm" @click="api.openExternal(current.webUrl!).catch(() => {})">在 B 站打开 ↗</button>
      </aside>
    </Transition>
    <button v-if="isBili && !descOpen" class="glass-chip vs-desc-toggle" @click="descOpen = true">简介</button>
  </section>
</template>

<style scoped>
.video-stage { position: absolute; inset: 0; background: #03040a; overflow: hidden; display: flex; flex-direction: column; }
.vs-backdrop { position: absolute; inset: 0; background: radial-gradient(60% 60% at 50% 45%, color-mix(in srgb, var(--accent-b) 26%, #05070f), #03040a 80%); }
.vs-video { position: relative; z-index: 1; width: 100%; height: 100%; object-fit: contain; background: transparent; }
.vs-top { position: absolute; z-index: 5; top: 0; left: 0; right: 0; display: flex; align-items: flex-start; gap: 16px; padding: 16px 20px 34px; background: linear-gradient(to bottom, rgba(3,5,12,0.82), transparent); transition: opacity 0.35s, transform 0.35s var(--ease-out); }
.video-stage.idle .vs-top { opacity: 0; transform: translateY(-10px); pointer-events: none; }
.video-stage.idle .vs-bottom { opacity: 0; transform: translateY(10px); pointer-events: none; }
.video-stage.idle { cursor: none; }
.glass-chip { display: inline-flex; align-items: center; gap: 6px; height: 32px; padding: 0 13px; border-radius: 99px; font-size: 12.5px; font-weight: 550; color: #fff; background: rgba(255,255,255,0.09); border: 1px solid rgba(255,255,255,0.12); backdrop-filter: blur(16px); transition: background var(--dur-fast); white-space: nowrap; }
.glass-chip:hover { background: rgba(255,255,255,0.18); }
.glass-chip.on { color: var(--accent-a); border-color: color-mix(in srgb, var(--accent-a) 40%, transparent); }
.vs-title { flex: 1; min-width: 0; text-align: left; }
.vs-eyebrow { font-size: 10px; letter-spacing: 0.22em; color: var(--accent-a); }
.vs-name { font-size: 17px; font-weight: 700; margin-top: 2px; text-shadow: 0 2px 12px rgba(0,0,0,0.6); }
.vs-owner { font-size: 12px; color: rgba(255,255,255,0.62); margin-top: 2px; }
.vs-top-actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; justify-content: flex-end; }
.dm-layer { position: absolute; z-index: 3; inset: 70px 0 110px; overflow: hidden; pointer-events: none; }
.dm-item { position: absolute; left: 100%; white-space: nowrap; font-weight: 700; text-shadow: 0 1px 3px rgba(0,0,0,0.85), 0 0 1px #000; animation-name: dmFly; animation-timing-function: linear; animation-fill-mode: forwards; will-change: transform; }
.dm-item.top { left: 50%; transform: translateX(-50%); animation-name: dmTop; animation-timing-function: ease-out; }
@keyframes dmFly { from { transform: translateX(0); } to { transform: translateX(calc(-100vw - 100%)); } }
@keyframes dmTop { from { opacity: 0; } 15% { opacity: 1; } 80% { opacity: 1; } to { opacity: 0; } }
.vs-subtitle { position: absolute; z-index: 4; left: 50%; bottom: 120px; transform: translateX(-50%); max-width: 78%; text-align: center; font-size: clamp(17px, 2vw, 25px); font-weight: 700; color: #fff; padding: 5px 16px; border-radius: 10px; background: rgba(0,0,0,0.42); backdrop-filter: blur(8px); text-shadow: 0 2px 4px rgba(0,0,0,0.8); }
.vs-center { position: absolute; z-index: 4; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; color: rgba(255,255,255,0.85); font-size: 13px; pointer-events: none; }
.vs-bigplay { position: absolute; z-index: 4; left: 50%; top: 50%; width: 84px; height: 84px; transform: translate(-50%, -50%); border-radius: 50%; display: grid; place-items: center; color: #050a14; background: linear-gradient(135deg, var(--accent-a), var(--accent-b)); box-shadow: 0 16px 50px -8px color-mix(in srgb, var(--accent-b) 80%, transparent); transition: transform var(--dur-fast) var(--ease-spring); }
.vs-bigplay:hover { transform: translate(-50%, -50%) scale(1.08); }
.vs-bottom { position: absolute; z-index: 5; left: 0; right: 0; bottom: 0; padding: 40px 22px 14px; background: linear-gradient(to top, rgba(3,5,12,0.9), rgba(3,5,12,0.4) 60%, transparent); transition: opacity 0.35s, transform 0.35s var(--ease-out); }
.vs-progress { position: relative; height: 16px; display: flex; align-items: center; cursor: pointer; }
.vs-progress::before { content: ''; position: absolute; left: 0; right: 0; height: 4px; border-radius: 99px; background: rgba(255,255,255,0.18); }
.vs-progress-fill { position: relative; height: 4px; border-radius: 99px; background: linear-gradient(90deg, var(--accent-a), var(--accent-b)); box-shadow: 0 0 12px color-mix(in srgb, var(--accent-b) 60%, transparent); pointer-events: none; }
.vs-progress-thumb { position: absolute; top: 50%; width: 12px; height: 12px; border-radius: 50%; background: #fff; transform: translate(-50%, -50%); box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent-b) 50%, transparent); pointer-events: none; }
.vs-ctrls { display: flex; align-items: center; gap: 6px; margin-top: 6px; color: #fff; }
.vs-btn { width: 38px; height: 38px; border-radius: 50%; display: grid; place-items: center; color: rgba(255,255,255,0.88); transition: background var(--dur-fast), color var(--dur-fast); }
.vs-btn:hover { background: rgba(255,255,255,0.12); color: #fff; }
.vs-time { font-size: 12.5px; margin-left: 8px; font-variant-numeric: tabular-nums; }
.vs-quality { margin-right: 8px; }
.vs-vol { width: 86px; accent-color: var(--accent-a); cursor: pointer; }
.vs-info { position: absolute; z-index: 6; right: 20px; top: 70px; width: 320px; max-height: 60%; overflow-y: auto; border-radius: 20px; padding: 16px; display: flex; flex-direction: column; gap: 10px; }
.vs-info h3 { margin: 0; font-size: 15px; }
.vs-info p { margin: 0; font-size: 12.5px; color: var(--text-mid); white-space: pre-wrap; line-height: 1.7; user-select: text; }
.vs-desc-toggle { position: absolute; z-index: 5; right: 22px; bottom: 84px; }
.slide-info-enter-active, .slide-info-leave-active { transition: opacity 0.25s, transform 0.3s var(--ease-out); }
.slide-info-enter-from, .slide-info-leave-to { opacity: 0; transform: translateX(20px); }
</style>
