<script setup lang="ts">
import { computed, ref } from 'vue'
import { X, Trash2, GripVertical, Play, Music2, MonitorPlay, Cloud, HardDrive, Tv, ArrowUp, ArrowDown } from 'lucide-vue-next'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'

const player = usePlayerStore()
const nav = useNavStore()
const totalMs = computed(() => player.queue.reduce((a, b) => a + (b.durationMs || 0), 0))
function fmt(ms: number) { const s = Math.floor(ms / 1000); const m = Math.floor(s / 60); return m + ':' + String(s % 60).padStart(2, '0') }
function fmtLong(ms: number) { const m = Math.round(ms / 60000); return m >= 60 ? Math.floor(m / 60) + ' 小时 ' + (m % 60) + ' 分钟' : m + ' 分钟' }
const dragFrom = ref(-1)
const dragOver = ref(-1)
let pointerDrag: { from: number; startY: number; active: boolean } | null = null
function move(from: number, to: number) { if (to < 0 || to >= player.queue.length || from === to) return; player.moveInQueue(from, to) }
function onDragStart(i: number, e: DragEvent) { dragFrom.value = i; if (e.dataTransfer) { e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', String(i)) } }
function onDragOver(i: number, e: DragEvent) { e.preventDefault(); if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'; if (dragFrom.value >= 0) dragOver.value = i }
function onDrop(i: number, e?: DragEvent) { e?.preventDefault(); if (dragFrom.value >= 0 && dragFrom.value !== i) move(dragFrom.value, i); dragFrom.value = -1; dragOver.value = -1 }
function onDragEnd() { dragFrom.value = -1; dragOver.value = -1 }
// Pointer-based dragging on the grip: works even when the WebView suppresses native HTML5 drag-and-drop.
function onGripDown(i: number, e: PointerEvent) { if (e.button !== 0) return; e.preventDefault(); pointerDrag = { from: i, startY: e.clientY, active: true }; dragFrom.value = i; dragOver.value = i; window.addEventListener('pointermove', onGripMove); window.addEventListener('pointerup', onGripUp); window.addEventListener('pointercancel', onGripCancel) }
function indexAtY(y: number): number { const list = document.querySelectorAll<HTMLElement>('.q-list .q-item'); for (let k = 0; k < list.length; k++) { const r = list[k].getBoundingClientRect(); if (y < r.bottom) return k } return list.length - 1 }
function onGripMove(e: PointerEvent) { if (!pointerDrag?.active) return; const to = indexAtY(e.clientY); if (to >= 0) dragOver.value = to }
function onGripUp(e: PointerEvent) { if (pointerDrag?.active) { const to = indexAtY(e.clientY); const from = pointerDrag.from; pointerDrag = null; window.removeEventListener('pointermove', onGripMove); window.removeEventListener('pointerup', onGripUp); window.removeEventListener('pointercancel', onGripCancel); dragFrom.value = -1; dragOver.value = -1; if (to !== from) move(from, to) } }
function onGripCancel() { pointerDrag = null; dragFrom.value = -1; dragOver.value = -1; window.removeEventListener('pointermove', onGripMove); window.removeEventListener('pointerup', onGripUp); window.removeEventListener('pointercancel', onGripCancel) }
function playAt(i: number) { player.index = i; void player.startCurrent(0, true) }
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
    <div v-else class="q-list">
      <div v-for="(it, i) in player.queue" :key="it.id + ':' + i" class="q-item" :class="{ current: i === player.index, dragging: dragFrom === i, over: dragOver === i && dragFrom !== i && dragFrom >= 0 }" draggable="true" @dragstart="onDragStart(i, $event)" @dragover="onDragOver(i, $event)" @dragenter.prevent @drop="onDrop(i, $event)" @dragend="onDragEnd" @dblclick="playAt(i)">
        <span class="grip" title="按住拖动调整顺序" @pointerdown="onGripDown(i, $event)"><GripVertical :size="14" /></span>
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
        <div class="q-actions">
          <button class="q-move icon-btn" title="上移" :disabled="i === 0" @click.stop="move(i, i - 1)"><ArrowUp :size="13" /></button>
          <button class="q-move icon-btn" title="下移" :disabled="i === player.queue.length - 1" @click.stop="move(i, i + 1)"><ArrowDown :size="13" /></button>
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
.q-item.over { box-shadow: inset 0 2px 0 0 var(--accent-a); }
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
</style>
