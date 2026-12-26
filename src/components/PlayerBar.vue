<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { Play, Pause, SkipBack, SkipForward, Shuffle, Repeat, Repeat1, Volume2, Volume1, VolumeX, ListMusic, Heart, Mic2, Maximize2, LoaderCircle, PictureInPicture2, AudioLines, Music2, MonitorPlay, MessageSquareText, SlidersHorizontal, MonitorUp, Settings2 } from 'lucide-vue-next'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'
import { useLibraryStore } from '@/stores/library'
import { api, isTauri } from '@/api'
import { timelineSeekForKey, volumeForKey } from '@/lib/playerBarKeys'
import { repeatControlState, shuffleControlState } from '@/lib/playbackModes'

const player = usePlayerStore()
const nav = useNavStore()
const library = useLibraryStore()
const timeline = ref<HTMLDivElement | null>(null)
const slider = ref<HTMLDivElement | null>(null)
const volSlider = ref<HTMLDivElement | null>(null)
const dragging = ref(false)
const dragRatio = ref(0)
const liked = ref(false)
const shuffleMode = computed(() => shuffleControlState(player.shuffle))
const repeatMode = computed(() => repeatControlState(player.repeat))

const current = computed(() => player.current)
const isNetease = computed(() => current.value?.source === 'netease')
const isNeteaseId = computed(() => isNetease.value ? Number(current.value?.nativeId ?? current.value?.id.replace('ne:', '')) : 0)
const likedNow = computed(() => isNetease.value && library.likedIds.includes(isNeteaseId.value))

function fmt(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) ms = 0
  const s = Math.floor(ms / 1000), m = Math.floor(s / 60), sec = s % 60
  if (m >= 60) return `${Math.floor(m / 60)}:${String(m % 60).padStart(2, '0')}:${String(sec).padStart(2, '0')}`
  return `${m}:${String(sec).padStart(2, '0')}`
}
const shownPos = computed(() => dragging.value ? dragRatio.value * player.durationMs : player.positionMs)
const ratio = computed(() => dragging.value ? dragRatio.value : player.progress)
const buffered = computed(() => Math.min(1, ratio.value + (player.playing ? 0.06 : 0)))

function ratioFromEvent(e: PointerEvent, el: HTMLElement | null): number {
  if (!el) return 0
  const r = el.getBoundingClientRect()
  return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width))
}
/** Move keyboard ownership to a slider's focusable wrapper after a real primary pointer press. preventDefault below suppresses the browser's default focus on a slider child, so without this a click/drag leaves focus on body and arrow keys do nothing until the user tabs to the slider. */
function focusSliderControl(el: HTMLElement | null) {
  if (!el) return
  try { el.focus({ preventScroll: true }) } catch { /* focus is optional for pointer interaction */ }
}
function onSeekDown(e: PointerEvent) {
  // Only the primary button/pointer that started this drag may update its preview, commit the seek or cancel it.
  if (e.button !== 0) return
  e.preventDefault()
  focusSliderControl(timeline.value)
  const pointerId = e.pointerId
  dragging.value = true
  dragRatio.value = ratioFromEvent(e, slider.value)
  const cleanup = () => { window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', finish); window.removeEventListener('pointercancel', cancel) }
  const move = (ev: PointerEvent) => { if (ev.pointerId === pointerId) dragRatio.value = ratioFromEvent(ev, slider.value) }
  const finish = (ev: PointerEvent) => {
    if (ev.pointerId !== pointerId) return
    dragRatio.value = ratioFromEvent(ev, slider.value)
    dragging.value = false
    cleanup()
    void player.seekRatio(dragRatio.value)
  }
  const cancel = (ev: PointerEvent) => { if (ev.pointerId !== pointerId) return; dragging.value = false; cleanup() }
  window.addEventListener('pointermove', move); window.addEventListener('pointerup', finish); window.addEventListener('pointercancel', cancel)
}
function onTimelineKey(e: KeyboardEvent) {
  if (player.isVideo || !player.current) return
  const target = timelineSeekForKey(e.key, player.positionMs, player.durationMs || 0, e.shiftKey)
  if (target === null) return
  e.preventDefault()
  void player.seek(target)
}
// Volume slider is focusable and keyboard operable: arrows/Page keys adjust by the shared policy; Shift uses fine steps.
function onVolumeKey(e: KeyboardEvent) {
  const next = volumeForKey(e.key, player.muted ? 0 : player.volume, e.shiftKey)
  if (next === null) return
  e.preventDefault()
  void player.setVolume(next)
}
function onVolDown(e: PointerEvent) {
  // Only the primary button/touch drives the volume slider; right-click must never change or unmute it.
  if (e.button !== 0) return
  e.preventDefault()
  focusSliderControl(volSlider.value)
  const pointerId = e.pointerId
  const set = (ev: PointerEvent) => { void player.setVolume(ratioFromEvent(ev, volSlider.value)) }
  const cleanup = () => {
    window.removeEventListener('pointermove', move); window.removeEventListener('pointerup', up); window.removeEventListener('pointercancel', cancel)
  }
  const move = (ev: PointerEvent) => { if (ev.pointerId === pointerId) set(ev) }
  // A cancelled primary pointer (touch gesture taken over, window/device lost) ends the drag without
  // a pointerup. Remove every window listener so later hovering or another pointer cannot move volume.
  const up = (ev: PointerEvent) => { if (ev.pointerId === pointerId) cleanup() }
  const cancel = (ev: PointerEvent) => { if (ev.pointerId === pointerId) cleanup() }
  set(e)
  window.addEventListener('pointermove', move); window.addEventListener('pointerup', up); window.addEventListener('pointercancel', cancel)
}
async function toggleLike() {
  if (!isNetease.value) return
  if (!library.neteaseAccount) { player.toast('登录网易云音乐后即可收藏喜欢的歌曲', 'info'); return }
  try { const next = !likedNow.value; await api.neLike(isNeteaseId.value, next); await library.refreshLikes(); player.toast(next ? '已添加到「我喜欢的音乐」' : '已取消喜欢', 'success') } catch (e) { player.toast((e as Error).message, 'error') }
}
function toggleStage() { if (!player.current) return; if (player.isVideo) { player.stage === 'video' ? player.backToPages() : player.showVideoStage() } else { player.stage === 'now' ? player.backToPages() : player.openNowStage() } }
function openComments() { const c = player.current; if (!c) return; if (c.source === 'netease') window.dispatchEvent(new CustomEvent('wplayer:comments', { detail: { target: 'open', provider: 'netease', id: Number(c.nativeId ?? c.id.replace('ne:', '')), title: c.title, subtitle: c.subtitle } })); else if (c.source === 'bilibili') window.dispatchEvent(new CustomEvent('wplayer:comments', { detail: { target: 'open', provider: 'bilibili', id: 0, aid: 0, bvid: c.nativeId ?? c.id.replace('bili:', ''), title: c.title, subtitle: c.subtitle } })); else player.toast('本地媒体暂无在线评论', 'info') }
function openEq() { player.eqOpen = !player.eqOpen; nav.bumpOverlay() }
function goFull() { if (player.stage === 'now') { void nav.toggleFullPlayer() } else if (player.current && !player.isVideo) { player.openNowStage() } }
onMounted(() => { /* state comes from store */ })
</script>

<template>
  <footer class="playerbar" :class="{ compact: !!player.current && player.isVideo }">
    <div class="pb-left">
      <div class="cover" :class="{ spinning: player.playing && !player.isVideo }" @click="toggleStage()" :title="player.stage === 'now' ? '收起播放页' : '打开正在播放'">
        <Transition name="cover-fade" mode="out-in">
          <img v-if="current?.coverUrl" :key="current.id" :src="current.coverUrl" alt="" referrerpolicy="no-referrer" />
          <div v-else class="cover-fallback" :key="current?.id || 'none'">
            <MonitorPlay v-if="current?.kind === 'video'" :size="24" />
            <Music2 v-else :size="22" />
          </div>
        </Transition>
        <span class="cover-glow"></span>
      </div>
      <div class="meta">
        <div class="title ellipsis" :title="current?.title">{{ current?.title || '还没有播放' }}</div>
        <div class="sub ellipsis">
          <template v-if="current">
            <span class="src-pill" :class="current.source">{{ current.source === 'local' ? '本地' : current.source === 'netease' ? '网易云' : 'B 站' }}</span>
            <span class="artist ellipsis">{{ current.subtitle }}</span>
          </template>
          <span v-else class="muted">从曲库或在线声源挑一首歌开始</span>
        </div>
      </div>
      <button v-if="isNetease" class="icon-btn heart" :class="{ liked: likedNow }" :title="likedNow ? '取消喜欢' : '喜欢这首歌'" @click="toggleLike">
        <Heart :size="17" :fill="likedNow ? 'currentColor' : 'none'" />
      </button>
    </div>

    <div class="pb-center">
      <div class="controls">
        <button class="icon-btn sm" :class="{ active: player.shuffle }" :title="shuffleMode.title" :aria-label="shuffleMode.label" :aria-pressed="shuffleMode.pressed" @click="player.toggleShuffle()"><Shuffle :size="16" /></button>
        <button class="icon-btn" title="上一首" @click="player.prev()"><SkipBack :size="19" fill="currentColor" /></button>
        <button class="play-btn" :class="{ loading: player.loading }" :title="player.playing ? '暂停 (空格)' : '播放 (空格)'" @click="player.toggle()">
          <LoaderCircle v-if="player.loading" :size="22" class="spin" />
          <Pause v-else-if="player.playing" :size="22" fill="currentColor" />
          <Play v-else :size="22" fill="currentColor" style="margin-left:2px" />
        </button>
        <button class="icon-btn" title="下一首" @click="player.next()"><SkipForward :size="19" fill="currentColor" /></button>
        <button class="icon-btn sm" :class="{ active: player.repeat !== 'off' }" :title="repeatMode.title" :aria-label="repeatMode.label" :aria-pressed="repeatMode.pressed" @click="player.cycleRepeat()">
          <Repeat1 v-if="player.repeat === 'one'" :size="16" /><Repeat v-else :size="16" />
        </button>
      </div>
      <div v-if="!player.isVideo" ref="timeline" class="timeline" role="slider" aria-label="播放进度" tabindex="0" title="播放进度（←/→ 5 秒，Shift 1 秒，PageUp/PageDown 30 秒，Home/End 首尾）" :aria-valuemin="0" :aria-valuemax="Math.round(player.durationMs)" :aria-valuenow="Math.round(shownPos)" :aria-valuetext="fmt(shownPos) + ' / ' + fmt(player.durationMs)" @keydown="onTimelineKey">
        <span class="time mono">{{ fmt(shownPos) }}</span>
        <div ref="slider" class="seek" :class="{ dragging }" @pointerdown="onSeekDown">
          <div class="seek-track">
            <div class="seek-buffer" :style="{ width: (buffered * 100) + '%' }"></div>
            <div class="seek-fill" :style="{ width: (ratio * 100) + '%' }"></div>
            <div class="seek-glow" :style="{ left: (ratio * 100) + '%' }"></div>
          </div>
          <div class="seek-thumb" :style="{ left: (ratio * 100) + '%' }"></div>
        </div>
        <span class="time mono muted">{{ fmt(player.durationMs) }}</span>
      </div>
    </div>

    <div class="pb-right">
      <span v-if="player.current" class="fmt-badge mono">{{ player.engineState === 'playing' ? 'LIVE' : '' }}</span>
      <button v-if="player.current && (player.current.source === 'netease' || player.current.source === 'bilibili')" class="icon-btn" title="查看评论" @click="openComments()"><MessageSquareText :size="17" /></button>
      <button class="icon-btn" title="均衡器" :class="{ active: player.eqOpen }" @click="openEq()"><SlidersHorizontal :size="17" /></button>
      <button class="icon-btn" title="频谱 / 歌词" :class="{ active: player.stage === 'now' }" @click="toggleStage()"><Mic2 :size="17" /></button>
      <button class="icon-btn" title="播放队列" :class="{ active: nav.queueOpen }" @click="nav.toggleQueue()"><ListMusic :size="17" /></button>
      <div class="vol">
        <button class="icon-btn" :title="player.muted || player.volume <= 0.001 ? '取消静音 (M)' : '静音 (M)'" @click="player.toggleMute()">
          <VolumeX v-if="player.muted || player.volume <= 0.001" :size="17" /><Volume1 v-else-if="player.volume < 0.45" :size="17" /><Volume2 v-else :size="17" />
        </button>
        <div ref="volSlider" class="vol-track" role="slider" tabindex="0" aria-label="音量" :aria-valuemin="0" :aria-valuemax="100" :aria-valuenow="Math.round((player.muted ? 0 : player.volume) * 100)" :aria-valuetext="Math.round((player.muted ? 0 : player.volume) * 100) + '%' + (player.muted ? '（已静音）' : '')" title="音量（方向键调节，Shift 精细步进）" @pointerdown="onVolDown" @keydown="onVolumeKey">
          <div class="vol-fill" :style="{ width: ((player.muted ? 0 : player.volume) * 100) + '%' }"></div>
          <div class="vol-thumb" :style="{ left: ((player.muted ? 0 : player.volume) * 100) + '%' }"></div>
        </div>
      </div>
      <button class="icon-btn expand" title="沉浸播放页 (F)" @click="goFull"><Maximize2 :size="16" /></button>
    </div>
  </footer>
</template>

<style scoped>
.playerbar { position: relative; z-index: 25; height: var(--playerbar-h); flex-shrink: 0; display: grid; grid-template-columns: minmax(240px, 1fr) minmax(360px, 1.35fr) minmax(240px, 1fr); align-items: center; gap: 18px; padding: 0 20px; margin: 0 12px 12px; border-radius: 24px; background: linear-gradient(170deg, color-mix(in srgb, var(--glass-2) 92%, transparent), color-mix(in srgb, var(--glass-1) 92%, transparent)); border: 1px solid var(--glass-stroke); backdrop-filter: blur(28px) saturate(150%); -webkit-backdrop-filter: blur(28px) saturate(150%); box-shadow: 0 -10px 40px -18px rgba(0,0,0,0.5), 0 24px 50px -24px rgba(0,0,0,0.6); }
:root[data-theme='light'] .playerbar { background: linear-gradient(170deg, rgba(255,255,255,0.86), rgba(250,251,255,0.72)); box-shadow: 0 16px 40px -20px rgba(40,50,110,0.3); }
.pb-left { display: flex; align-items: center; gap: 14px; min-width: 0; }
.cover { position: relative; width: 58px; height: 58px; border-radius: 16px; overflow: visible; flex-shrink: 0; cursor: pointer; }
.cover img, .cover-fallback { width: 58px; height: 58px; border-radius: 16px; object-fit: cover; border: 1px solid var(--glass-stroke-strong); box-shadow: var(--shadow-soft); }
.cover-fallback { display: grid; place-items: center; background: linear-gradient(140deg, color-mix(in srgb, var(--accent-a) 34%, #0c1124), color-mix(in srgb, var(--accent-b) 34%, #0c1124)); color: #fff; }
.cover-glow { position: absolute; inset: 6px; border-radius: 16px; z-index: -1; background: linear-gradient(140deg, var(--accent-a), var(--accent-b)); filter: blur(16px); opacity: 0.55; }
.cover.spinning img { animation: coverBreath 7s ease-in-out infinite; }
@keyframes coverBreath { 0%, 100% { transform: translateY(0) scale(1); } 50% { transform: translateY(-1.5px) scale(1.02); } }
.cover-fade-enter-active, .cover-fade-leave-active { transition: opacity 0.25s, transform 0.25s; }
.cover-fade-enter-from, .cover-fade-leave-to { opacity: 0; transform: scale(0.94); }
.meta { min-width: 0; flex: 1; }
.title { font-size: 14.5px; font-weight: 650; letter-spacing: -0.005em; color: var(--text-hi); }
.sub { display: flex; align-items: center; gap: 7px; margin-top: 4px; font-size: 12px; color: var(--text-low); min-width: 0; }
.src-pill { flex-shrink: 0; font-size: 9.5px; font-weight: 700; letter-spacing: 0.06em; padding: 1.5px 6px; border-radius: 5px; background: color-mix(in srgb, var(--accent-a) 16%, transparent); color: var(--accent-a); }
.src-pill.netease { background: color-mix(in srgb, #ff5c7a 18%, transparent); color: #ff8fa3; }
.src-pill.bilibili { background: color-mix(in srgb, #38c8ff 18%, transparent); color: #6fd6ff; }
.artist { min-width: 0; }
.heart { flex-shrink: 0; width: 32px; height: 32px; }
.heart.liked { color: #ff5c7a; }
.pb-center { display: flex; flex-direction: column; align-items: center; gap: 4px; min-width: 0; }
.controls { display: flex; align-items: center; gap: 6px; }
.icon-btn.sm { width: 30px; height: 30px; }
.icon-btn.sm.active { color: var(--accent-a); background: color-mix(in srgb, var(--accent-a) 13%, transparent); }
.play-btn { width: 42px; height: 42px; margin: 0 6px; border-radius: 50%; display: grid; place-items: center; color: #050a14; background: linear-gradient(135deg, var(--accent-a), var(--accent-b)); box-shadow: 0 6px 22px -6px color-mix(in srgb, var(--accent-b) 80%, transparent), inset 0 1px 0 rgba(255,255,255,0.4); transition: transform var(--dur-fast) var(--ease-spring), filter var(--dur-fast); }
.play-btn:hover { transform: scale(1.07); filter: brightness(1.08); }
.play-btn:active { transform: scale(0.95); }
.play-btn.loading { background: var(--glass-3); color: var(--text-hi); box-shadow: none; }
.timeline { display: flex; align-items: center; gap: 10px; width: 100%; max-width: 560px; }
.time { font-size: 11px; color: var(--text-mid); min-width: 36px; text-align: center; font-variant-numeric: tabular-nums; }
.seek { position: relative; flex: 1; height: 18px; display: flex; align-items: center; cursor: pointer; touch-action: none; }
.seek-track { position: relative; width: 100%; height: 4px; border-radius: 99px; background: rgba(255,255,255,0.1); overflow: visible; transition: height var(--dur-fast); }
:root[data-theme='light'] .seek-track { background: rgba(20,30,80,0.12); }
.seek:hover .seek-track, .seek.dragging .seek-track { height: 6px; }
.seek-buffer { position: absolute; left: 0; top: 0; bottom: 0; border-radius: 99px; background: rgba(255,255,255,0.12); }
.seek-fill { position: absolute; left: 0; top: 0; bottom: 0; border-radius: 99px; background: linear-gradient(90deg, var(--accent-a), var(--accent-b) 70%, var(--accent-c)); box-shadow: 0 0 14px color-mix(in srgb, var(--accent-b) 50%, transparent); }
.seek-glow { position: absolute; top: 50%; width: 14px; height: 14px; border-radius: 50%; background: var(--accent-b); filter: blur(10px); transform: translate(-50%, -50%); opacity: 0.7; pointer-events: none; }
.seek-thumb { position: absolute; top: 50%; width: 12px; height: 12px; border-radius: 50%; background: #fff; box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent-b) 55%, transparent), 0 2px 8px rgba(0,0,0,0.4); transform: translate(-50%, -50%) scale(0.0); transition: transform var(--dur-fast) var(--ease-spring); pointer-events: none; }
.seek:hover .seek-thumb, .seek.dragging .seek-thumb { transform: translate(-50%, -50%) scale(1); }
.pb-right { display: flex; align-items: center; justify-content: flex-end; gap: 2px; min-width: 0; }
.fmt-badge { font-size: 9.5px; letter-spacing: 0.12em; color: var(--accent-a); padding: 2px 6px; border-radius: 5px; background: color-mix(in srgb, var(--accent-a) 12%, transparent); margin-right: 4px; }
.vol { display: flex; align-items: center; gap: 2px; margin: 0 4px; }
.vol-track { position: relative; width: 74px; height: 18px; display: flex; align-items: center; cursor: pointer; touch-action: none; }
.vol-track::before { content: ''; position: absolute; left: 0; right: 0; height: 4px; border-radius: 99px; background: rgba(255,255,255,0.1); }
:root[data-theme='light'] .vol-track::before { background: rgba(20,30,80,0.12); }
.vol-fill { position: relative; height: 4px; border-radius: 99px; background: linear-gradient(90deg, var(--accent-a), var(--accent-b)); }
.vol-thumb { position: absolute; top: 50%; width: 10px; height: 10px; border-radius: 50%; background: #fff; transform: translate(-50%, -50%); box-shadow: 0 1px 4px rgba(0,0,0,0.4); pointer-events: none; }
.playerbar.compact { grid-template-columns: minmax(220px, 1fr) auto; }
.playerbar.compact .pb-right { display: none; }
.playerbar.compact .pb-center { flex-direction: row; gap: 8px; }
.playerbar.compact .controls { gap: 2px; }
@media (max-width: 1280px) { .playerbar { grid-template-columns: minmax(200px, 0.9fr) minmax(320px, 1.4fr) auto; } .expand { display: none; } .fmt-badge { display: none; } }
@media (max-width: 1080px) { .vol-track { width: 50px; } .playerbar > :deep(.icon-btn[title='频谱 / 歌词']) { display: none; } }

.timeline:focus-visible, .vol-track:focus-visible { outline: 2px solid var(--accent-a); outline-offset: 3px; border-radius: 10px; }
</style>
