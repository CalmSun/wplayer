<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { X, Trash2, GripVertical, Play, Music2, MonitorPlay, Cloud, HardDrive, Tv, ArrowUp, ArrowDown, Search, ListStart } from 'lucide-vue-next'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'
import { filterQueue, filteredDragDestination, playNextDestination, visibleRowToQueueIndex, visibleStepDestination } from '@/lib/queueTools'

const player = usePlayerStore()
const nav = useNavStore()
const totalMs = computed(() => player.queue.reduce((a, b) => a + (b.durationMs || 0), 0))
function fmt(ms: number) { const s = Math.floor(ms / 1000); const m = Math.floor(s / 60); return m + ':' + String(s % 60).padStart(2, '0') }
function fmtLong(ms: number) { const m = Math.round(ms / 60000); return m >= 60 ? Math.floor(m / 60) + ' 小时 ' + (m % 60) + ' 分钟' : m + ' 分钟' }
const filterText = ref('')
const filteredQueue = computed(() => filterQueue(player.queue, filterText.value))
// The filter box is hidden when fewer than two items remain. Discard its old text there so a lingering query cannot
// hide the last remaining item or songs added to the fresh queue while the panel stays mounted.
watch(() => player.queue.length, (length) => { if (length < 2) filterText.value = '' })
function playNextAt(realIndex: number) {
  const moved = player.moveToNextInQueue(realIndex)
  if (!moved) return
  const nextTitle = player.queue[player.index + 1]?.title || player.queue[0]?.title || ''
  player.toast('已移到下一首播放：' + nextTitle, 'success')
}
// Whether a row can usefully be moved to "play next": exactly when the shared destination policy would actually move it.
function canPlayNext(realIndex: number): boolean {
  return playNextDestination(player.queue.length, realIndex, player.index) >= 0
}
const dragFrom = ref(-1)
const dragOver = ref(-1)
const listEl = ref<HTMLElement | null>(null)
let activePointer: number | null = null
let autoScrollTimer = 0
function move(from: number, to: number) { if (to < 0 || to >= player.queue.length || from === to) return; player.moveInQueue(from, to) }
function indexAtY(y: number): number {
  const rows = listEl.value?.querySelectorAll<HTMLElement>('.q-item') ?? []
  for (let k = 0; k < rows.length; k++) { const r = rows[k].getBoundingClientRect(); if (y < r.bottom) return k }
  return rows.length - 1
}
function updateOver(e: PointerEvent) {
  dragOver.value = indexAtY(e.clientY)
  // Allow dragging beyond viewport while the pointer is held near the list edges.
  const list = listEl.value; if (!list) return
  window.clearInterval(autoScrollTimer); autoScrollTimer = 0
  const r = list.getBoundingClientRect(), edge = 34
  if (e.clientY < r.top + edge || e.clientY > r.bottom - edge) {
    const dy = e.clientY < r.top + edge ? -9 : 9
    autoScrollTimer = window.setInterval(() => { list.scrollTop += dy; dragOver.value = indexAtY(e.clientY) }, 48)
  }
}
function finishDrag(commit: boolean) {
  if (activePointer === null) return
  const from = dragFrom.value, to = dragOver.value, pointer = activePointer
  activePointer = null; window.clearInterval(autoScrollTimer); autoScrollTimer = 0
  window.removeEventListener('pointermove', onGripMove); window.removeEventListener('pointerup', onGripUp); window.removeEventListener('pointercancel', onGripCancel)
  try { if (listEl.value?.hasPointerCapture(pointer)) listEl.value.releasePointerCapture(pointer) } catch { /* already released */ }
  dragFrom.value = -1; dragOver.value = -1
  if (commit && from >= 0 && to >= 0 && from !== to) {
    const realFrom = visibleRowToQueueIndex(filteredQueue.value, from)
    const realTo = filteredDragDestination(filteredQueue.value, from, to, player.queue.length)
    move(realFrom, realTo)
  }
}
function onGripDown(rowIdx: number, e: PointerEvent) {
  if (e.button !== 0 || dragFrom.value >= 0) return
  e.preventDefault(); e.stopPropagation()
  activePointer = e.pointerId
  try { listEl.value?.setPointerCapture(e.pointerId) } catch { /* global listeners still work */ }
  dragFrom.value = rowIdx; dragOver.value = rowIdx
  window.addEventListener('pointermove', onGripMove, { passive: true }); window.addEventListener('pointerup', onGripUp); window.addEventListener('pointercancel', onGripCancel)
}
function onGripMove(e: PointerEvent) { if (activePointer !== e.pointerId || dragFrom.value < 0) return; updateOver(e) }
function onGripUp(e: PointerEvent) { if (activePointer === e.pointerId) finishDrag(true) }
function onGripCancel(e?: PointerEvent) { if (!e || activePointer === e.pointerId) finishDrag(false) }
// Also allow dragging the whole row (grips and index) without typing in buttons. HTML5 drag is intentionally omitted:
// it conflicts with pointer capture in WebView2 and made the visual order diverge from queue state.
function playAt(i: number) { player.index = i; void player.startCurrent(0, true) }
onBeforeUnmount(() => finishDrag(false))
</script>


<template>
  <aside class="queue glass-strong">
    <div class="q-head">
      <div>
        <div class="eyebrow mono">UP NEXT</div>
        <h3>播放队列 <span class="count mono">{{ player.queue.length }}</span></h3>
        <div class="muted sub" v-if="player.queue.length">共 {{ fmtLong(totalMs) }} · 跨声源无缝衔接</div>
      </div>
      <div class="row gap-8">
        <button v-if="player.queue.length" class="icon-btn" title="清空队列" @click="player.clearQueue()"><Trash2 :size="16" /></button>
        <button class="icon-btn" title="关闭" @click="nav.toggleQueue()"><X :size="18" /></button>
      </div>
    </div>
    <div v-if="player.queue.length === 0" class="empty">
      <div class="empty-icon"><Music2 :size="28" /></div>
      <h3>队列是空的</h3>
      <p>从本地曲库、网易云或 B 站任意列表点击播放或“下一首播放”，不同来源的曲目会在这里排成一条连续的声场。</p>
    </div>
    <div v-else ref="listEl" class="q-list">
      <div v-if="player.queue.length > 1" class="q-filter"><Search :size="13" /><input v-model="filterText" placeholder="筛选队列：标题、歌手、专辑或来源…" aria-label="筛选播放队列" spellcheck="false" /><span class="muted mono">{{ filteredQueue.length }} / {{ player.queue.length }}</span><button v-if="filterText" class="q-filter-clear" title="清除筛选" @click="filterText = ''"><X :size="12" /></button></div>
      <div v-if="!filteredQueue.length" class="q-no-match muted"><Search :size="16" /><span>没有匹配「{{ filterText }}」的队列项。</span><button class="btn sm" @click="filterText = ''">清除筛选</button></div>
      <div v-for="({ item: it, index: i }, rowIdx) in filteredQueue" :key="it.id + ':' + i" class="q-item" :class="{ current: i === player.index, dragging: dragFrom === rowIdx, over: dragOver === rowIdx && dragFrom !== rowIdx && dragFrom >= 0 }" @dblclick="playAt(i)">
        <span class="grip" title="按住拖动调整顺序（支持向上/向下）" @pointerdown="onGripDown(rowIdx, $event)"><GripVertical :size="14" /></span>
        <span class="idx mono">
          <span v-if="i === player.index && player.playing" class="eq"><i></i><i></i><i></i></span>
          <template v-else>{{ String(i + 1).padStart(2, "0") }}</template>
        </span>
        <div class="q-cover">
          <img v-if="it.coverUrl" :src="it.coverUrl" alt="" referrerpolicy="no-referrer" loading="lazy" />
          <MonitorPlay v-else-if="it.kind === 'video'" :size="16" />
          <Music2 v-else :size="16" />
        </div>
        <div class="q-meta grow">
          <div class="q-title ellipsis">{{ it.title }}</div>
          <div class="q-sub ellipsis"><Cloud v-if="it.source === 'netease'" :size="11" /><Tv v-else-if="it.source === 'bilibili'" :size="11" /><HardDrive v-else :size="11" /> {{ it.subtitle }}</div>
        </div>
        <span class="q-dur mono muted">{{ it.durationMs ? fmt(it.durationMs) : '--:--' }}</span>
        <div class="q-actions" @dblclick.stop>
          <button class="q-move icon-btn" :title="filterText ? '上移到上一个匹配项' : '上移'" :disabled="visibleStepDestination(filteredQueue, rowIdx, -1) < 0" @click.stop="move(i, visibleStepDestination(filteredQueue, rowIdx, -1))"><ArrowUp :size="13" /></button>
          <button class="q-move icon-btn" :title="filterText ? '下移到下一个匹配项' : '下移'" :disabled="visibleStepDestination(filteredQueue, rowIdx, 1) < 0" @click.stop="move(i, visibleStepDestination(filteredQueue, rowIdx, 1))"><ArrowDown :size="13" /></button>
          <button v-if="canPlayNext(i)" class="q-next icon-btn" title="下一首播放" @click.stop="playNextAt(i)"><ListStart :size="14" /></button>
          <button class="q-play icon-btn" title="播放这首" @click.stop="playAt(i)"><Play :size="14" fill="currentColor" /></button>
          <button class="q-remove icon-btn" title="移出队列" @click.stop="player.removeFromQueue(i)"><X :size="14" /></button>
        </div>
      </div>
    </div>
  </aside>
</template>

<style scoped>
.queue { width: 356px; flex-shrink: 0; height: 100%; display: flex; flex-direction: column; border-radius: 24px 0 0 24px; border-right: none; overflow: hidden; }
.q-head { display: flex; align-items: flex-start; justify-content: space-between; padding: 22px 18px 14px 22px; }
.eyebrow { font-size: 10px; letter-spacing: 0.22em; color: var(--accent-a); }
.q-head h3 { margin: 4px 0 0; font-size: 20px; font-weight: 700; display: flex; align-items: center; gap: 8px; }
.count { font-size: 12px; padding: 2px 8px; border-radius: 99px; background: var(--glass-2); color: var(--text-mid); font-weight: 500; }
.sub { font-size: 12px; margin-top: 4px; }
.q-list { flex: 1; overflow-y: auto; padding: 4px 10px 18px; display: flex; flex-direction: column; gap: 2px; }
.q-item { position: relative; display: flex; align-items: center; gap: 9px; padding: 8px 8px 8px 6px; border-radius: 14px; transition: background var(--dur-fast); cursor: grab; }
.q-item:hover { background: var(--glass-2); }
.q-item.current { background: linear-gradient(100deg, color-mix(in srgb, var(--accent-a) 16%, transparent), color-mix(in srgb, var(--accent-b) 9%, transparent) 70%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent-a) 22%, transparent); }
.grip { color: var(--text-faint); display: flex; opacity: 0; transition: opacity var(--dur-fast); }
.q-item:hover .grip { opacity: 1; }
.q-item .grip { cursor: grab; touch-action: none; }
.q-item.dragging { opacity: 0.45; }
.q-item.over { box-shadow: inset 0 2px 0 0 var(--accent-a); background: color-mix(in srgb, var(--accent-a) 10%, transparent); }
.q-item.over.down { box-shadow: inset 0 -2px 0 0 var(--accent-a); }
.grip { touch-action: none; user-select: none; }
.q-actions { display: flex; align-items: center; gap: 0; }
.q-move { width: 22px; height: 26px; opacity: 0.45; flex-shrink: 0; }
.q-item:hover .q-move { opacity: 1; }
.q-move:disabled { opacity: 0.15; }
.idx { width: 26px; text-align: center; font-size: 11px; color: var(--text-low); flex-shrink: 0; }
.eq { display: inline-flex; align-items: flex-end; gap: 2px; height: 13px; }
.eq i { width: 2.5px; border-radius: 2px; background: var(--accent-a); animation: eq 0.9s ease-in-out infinite; }
.eq i:nth-child(1) { height: 7px; } .eq i:nth-child(2) { height: 12px; animation-delay: -0.3s; } .eq i:nth-child(3) { height: 9px; animation-delay: -0.6s; }
@keyframes eq { 0%, 100% { transform: scaleY(0.4); } 50% { transform: scaleY(1); } }
.q-cover { width: 40px; height: 40px; border-radius: 10px; overflow: hidden; flex-shrink: 0; display: grid; place-items: center; background: linear-gradient(140deg, color-mix(in srgb, var(--accent-a) 24%, #111), color-mix(in srgb, var(--accent-b) 24%, #111)); color: rgba(255,255,255,0.8); }
.q-cover img { width: 100%; height: 100%; object-fit: cover; }
.q-meta { min-width: 0; }
.q-title { font-size: 13px; font-weight: 600; }
.q-item.current .q-title { color: var(--accent-a); }
.q-sub { display: flex; align-items: center; gap: 4px; font-size: 11.5px; color: var(--text-low); margin-top: 2px; }
.q-sub :deep(svg) { flex-shrink: 0; opacity: 0.8; }
.q-dur { font-size: 11px; flex-shrink: 0; }
.q-play, .q-remove { width: 26px; height: 26px; opacity: 0.55; flex-shrink: 0; }
.q-item:hover .q-play, .q-item:hover .q-remove { opacity: 1; }
.q-remove:hover { color: #ff8a9c; }

.q-filter { display: flex; align-items: center; gap: 6px; padding: 6px 8px; margin: 2px 2px 8px; border-radius: 10px; background: var(--glass-1); border: 1px solid var(--glass-stroke); color: var(--text-low); }
.q-filter input { flex: 1; min-width: 0; background: transparent; border: none; outline: none; color: var(--text-hi); font-size: 12px; }
.q-filter span { font-size: 11px; white-space: nowrap; }
.q-filter-clear { display: grid; place-items: center; width: 20px; height: 20px; border-radius: 50%; border: none; background: var(--glass-2); color: var(--text-mid); cursor: pointer; }
.q-no-match { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 24px 12px; text-align: center; font-size: 12px; }
.q-next { width: 26px; height: 26px; opacity: 0.7; }
.q-next:hover { opacity: 1; color: var(--accent-a); }
</style>
