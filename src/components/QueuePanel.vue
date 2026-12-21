<script setup lang="ts">
import { computed } from 'vue'
import { X, Trash2, GripVertical, Play, Music2, MonitorPlay, Cloud, HardDrive, Tv } from 'lucide-vue-next'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'

const player = usePlayerStore()
const nav = useNavStore()
const totalMs = computed(() => player.queue.reduce((a, b) => a + (b.durationMs || 0), 0))
function fmt(ms: number) { const s = Math.floor(ms / 1000); const m = Math.floor(s / 60); return m + ':' + String(s % 60).padStart(2, '0') }
function fmtLong(ms: number) { const m = Math.round(ms / 60000); return m >= 60 ? Math.floor(m / 60) + ' 小时 ' + (m % 60) + ' 分钟' : m + ' 分钟' }
const dragIndex = { v: -1 }
function onDragStart(i: number) { dragIndex.v = i }
function onDrop(i: number) { if (dragIndex.v >= 0) { player.moveInQueue(dragIndex.v, i); dragIndex.v = -1 } }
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
        <button class="icon-btn" title="关闭" @click="nav.queueOpen = false"><X :size="18" /></button>
      </div>
    </div>
    <div v-if="player.queue.length === 0" class="empty">
      <div class="empty-icon"><Music2 :size="28" /></div>
      <h3>队列是空的</h3>
      <p>从本地曲库、网易云或 B 站任意列表点击播放或“下一首播放”，不同来源的曲目会在这里排成一条连续的声场。</p>
    </div>
    <div v-else class="q-list">
      <div v-for="(it, i) in player.queue" :key="it.id + ':' + i" class="q-item" :class="{ current: i === player.index }" draggable="true" @dragstart="onDragStart(i)" @dragover.prevent @drop="onDrop(i)" @dblclick="player.index = i; player.startCurrent(0, true)">
        <span class="grip"><GripVertical :size="14" /></span>
        <span class="idx mono">
          <span v-if="i === player.index && player.playing" class="eq"><i></i><i></i><i></i></span>
          <template v-else>{{ String(i + 1).padStart(2, '0') }}</template>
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
        <button class="q-play icon-btn" title="播放这首" @click.stop="player.index = i; player.startCurrent(0, true)"><Play :size="14" fill="currentColor" /></button>
        <button class="q-remove icon-btn" title="移出队列" @click.stop="player.removeFromQueue(i)"><X :size="14" /></button>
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
.q-play, .q-remove { width: 26px; height: 26px; opacity: 0; flex-shrink: 0; }
.q-item:hover .q-play, .q-item:hover .q-remove { opacity: 1; }
.q-remove:hover { color: #ff8a9c; }
</style>
