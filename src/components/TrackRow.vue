<script setup lang="ts">
import { computed } from 'vue'
import { Play, Pause, ListPlus, Heart, Music2, MonitorPlay, MessageSquareText, Download, LoaderCircle, CheckSquare, Square, GripVertical, Trash2, FolderPlus } from 'lucide-vue-next'
import { openPlaylistPicker } from '@/stores/playlistPicker'
import { dlKey, dlPick, dlSelectable, dlToggle } from '@/stores/downloadSelection'
import { singleDownloadOutcome } from '@/lib/downloadFeedback'
import { ref } from 'vue'
import type { MediaItem } from '@/api'
import { usePlayerStore } from '@/stores/player'
import { useLibraryStore } from '@/stores/library'
import { api, isTauri } from '@/api'

// Drag is an explicit prop: declared emits are not exposed in attrs, and reading $attrs.onDragstart
// left the playlist grip missing in production builds. Only sortable playlists pass this flag.
const props = defineProps<{ item: MediaItem; index: number; showIndex?: boolean; showAlbum?: boolean; showCover?: boolean; downloadMode?: boolean; sortable?: boolean; editing?: boolean }>()
const picked = computed(() => dlPick.value.has(dlKey(props.item)))
const selectable = computed(() => dlSelectable(props.item))
const emit = defineEmits<{ play: [item: MediaItem]; add: [item: MediaItem]; remove: []; dragstart: [event: PointerEvent] }>()
const player = usePlayerStore()
const library = useLibraryStore()
const active = computed(() => player.current?.id === props.item.id)
function isLiked(): boolean {
  const ids: number[] = library.likedIds ?? []
  return props.item.source === 'netease' && ids.includes(Number(props.item.nativeId ?? props.item.id.replace('ne:', '')))
}
function fmt(ms: number) { const s = Math.floor((ms || 0) / 1000); return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0') }
function play(e?: MouseEvent) {
  // A double-click on the index is two click events plus a bubbling dblclick. Only its first click should toggle;
  // otherwise an already playing track is toggled three times and ends paused.
  if (e?.type === 'click' && e.detail > 1) return
  if (active.value) void player.toggle(); else emit('play', props.item)
}
function openComments(e: Event) { e.stopPropagation(); const it = props.item; if (it.source === 'netease') window.dispatchEvent(new CustomEvent('wplayer:comments', { detail: { target: 'open', provider: 'netease', id: Number(it.nativeId ?? it.id.replace('ne:', '')), title: it.title, subtitle: it.subtitle } })); else if (it.source === 'bilibili') window.dispatchEvent(new CustomEvent('wplayer:comments', { detail: { target: 'open', provider: 'bilibili', id: 0, aid: 0, bvid: it.nativeId ?? it.id.replace('bili:', ''), title: it.title, subtitle: it.subtitle } })) }
const downloading = ref(false)
async function download(e: Event) {
  e.stopPropagation()
  const it = props.item
  if (it.source !== 'netease' || downloading.value) return
  const id = Number(it.nativeId ?? it.id.replace('ne:', ''))
  if (!id) return
  downloading.value = true
  try {
    const quality = player.neteaseQuality
    const saved = await api.neDownload(id, quality, it.subtitle + ' - ' + it.title)
    const copy = singleDownloadOutcome(it.title, saved)
    player.toast(copy.text, copy.kind)
  } catch (err) { player.toast((err as Error).message || '下载失败', 'error') } finally { downloading.value = false }
}
async function like(e: Event) { e.stopPropagation(); if (props.item.source !== 'netease') return; if (!library.neteaseAccount) { player.toast('登录网易云音乐后即可喜欢歌曲', 'info'); return } try { const id = Number(props.item.nativeId ?? props.item.id.replace('ne:', '')); await api.neLike(id, !isLiked()); await library.refreshLikes() } catch (err) { player.toast((err as Error).message, 'error') } }
</script>

<template>
  <div class="trow" :class="{ active, playing: active && player.playing, 'sortable': sortable }" @dblclick="play">
    <span v-if="sortable" class="row-grip" :class="{ disabled: editing }" title="按住拖动调整歌单顺序" @pointerdown.stop="!editing && emit('dragstart', $event)"><GripVertical :size="15" /></span>
    <div class="idx" @click="play" @dblclick.stop>
      <template v-if="showIndex !== false">
        <span class="num mono">{{ String(index + 1).padStart(2, '0') }}</span>
        <span class="idx-play"><Pause v-if="active && player.playing" :size="14" fill="currentColor" /><Play v-else :size="14" fill="currentColor" /></span>
      </template>
      <span v-else class="idx-play always"><Pause v-if="active && player.playing" :size="14" fill="currentColor" /><Play v-else :size="14" fill="currentColor" /></span>
    </div>
    <div v-if="showCover" class="tcover">
      <img v-if="item.coverUrl" :src="item.coverUrl" alt="" loading="lazy" referrerpolicy="no-referrer" />
      <MonitorPlay v-else-if="item.kind === 'video'" :size="16" /><Music2 v-else :size="16" />
    </div>
    <div class="tmain grow">
      <div class="ttitle ellipsis">
        <span class="eq" v-if="active && player.playing"><i></i><i></i><i></i></span>
        <span class="ellipsis">{{ item.title }}</span>
        <span v-if="item.source !== 'local'" class="src-dot" :class="item.source" :title="item.source === 'netease' ? '网易云音乐' : '哔哩哔哩'" />
      </div>
      <div class="tsub ellipsis">
        <template v-for="(b, bi) in item.badges.slice(0, 2)" :key="bi"><span class="tiny-chip">{{ b }}</span></template>
        <span class="ellipsis">{{ item.subtitle }}</span>
      </div>
    </div>
    <div v-if="showAlbum" class="talbum ellipsis muted">{{ item.album || '—' }}</div>
    <div class="tactions" @dblclick.stop>
      <button v-if="selectable" class="icon-btn sm pick" :class="{ on: picked, locked: downloadMode }" :title="picked ? '取消选择下载' : '选择用于批量下载'" :aria-pressed="picked" @click.stop="dlToggle(item)"><CheckSquare v-if="picked" :size="15" /><Square v-else :size="15" /></button>
      <button v-if="item.source === 'netease'" class="icon-btn sm" :class="{ liked: isLiked() }" title="喜欢" @click="like"><Heart :size="15"  :fill="isLiked() ? 'currentColor' : 'none'" /></button>
      <button v-if="item.source !== 'local'" class="icon-btn sm" title="查看评论" @click="openComments"><MessageSquareText :size="15" /></button>
      <button v-if="item.source === 'netease'" class="icon-btn sm" title="下载这首歌（同时保存歌词）" :disabled="downloading" @click="download"><LoaderCircle v-if="downloading" :size="15" class="spin" /><Download v-else :size="15" /></button>
      <button class="icon-btn sm" title="加入播放队列" @click.stop="emit('add', item)"><ListPlus :size="16" /></button>
      <button class="icon-btn sm" title="加入歌单" @click.stop="openPlaylistPicker(item)"><FolderPlus :size="15" /></button>
      <button v-if="sortable" class="icon-btn sm" title="从歌单移除" :disabled="editing" @click.stop="emit('remove')"><Trash2 :size="15" /></button>
    </div>
    <div class="tdur mono muted">{{ fmt(item.durationMs) }}</div>
  </div>
</template>

<style scoped>
.trow { position: relative; display: flex; align-items: center; gap: 12px; height: 60px; padding: 0 12px; border-radius: 14px; transition: background var(--dur-fast); }
.trow:hover { background: var(--glass-2); }
.trow.active { background: linear-gradient(100deg, color-mix(in srgb, var(--accent-a) 13%, transparent), transparent 70%); }
.idx { position: relative; width: 30px; height: 30px; display: grid; place-items: center; flex-shrink: 0; cursor: pointer; color: var(--text-low); font-size: 12px; }
.idx-play { position: absolute; inset: 0; display: grid; place-items: center; opacity: 0; color: var(--accent-a); transition: opacity var(--dur-fast); }
.idx-play.always { opacity: 0; }
.trow:hover .num { opacity: 0; } .trow:hover .idx-play { opacity: 1; }
.trow:hover .idx-play.always { opacity: 1; }
.trow.active .num { color: var(--accent-a); }
.tcover { width: 42px; height: 42px; border-radius: 10px; overflow: hidden; flex-shrink: 0; display: grid; place-items: center; background: linear-gradient(140deg, color-mix(in srgb, var(--accent-a) 24%, #111), color-mix(in srgb, var(--accent-b) 24%, #111)); color: rgba(255,255,255,0.8); }
.tcover img { width: 100%; height: 100%; object-fit: cover; }
.tmain { min-width: 0; }
.ttitle { display: flex; align-items: center; gap: 6px; font-size: 14px; font-weight: 620; color: var(--text-hi); }
.trow.active .ttitle { color: var(--accent-a); }
.tsub { display: flex; align-items: center; gap: 5px; font-size: 12px; color: var(--text-low); margin-top: 3px; min-width: 0; }
.tiny-chip { flex-shrink: 0; font-size: 9.5px; font-weight: 700; padding: 1px 5px; border-radius: 4px; color: var(--accent-a); background: color-mix(in srgb, var(--accent-a) 12%, transparent); letter-spacing: 0.02em; }
.src-dot { width: 6px; height: 6px; border-radius: 50%; flex-shrink: 0; background: var(--accent-a); }
.src-dot.netease { background: #ff5c7a; } .src-dot.bilibili { background: #38c8ff; }
.talbum { width: 180px; flex-shrink: 0; font-size: 12.5px; }
.tactions { display: flex; gap: 2px; opacity: 0; transition: opacity var(--dur-fast); flex-shrink: 0; }
.trow:hover .tactions { opacity: 1; }
.icon-btn.sm { width: 30px; height: 30px; }
.icon-btn.liked { color: #ff5c7a; }
.tdur { width: 42px; text-align: right; font-size: 12px; flex-shrink: 0; }
.eq { display: inline-flex; align-items: flex-end; gap: 2px; height: 12px; flex-shrink: 0; }
.eq i { width: 2.5px; border-radius: 2px; background: var(--accent-a); animation: eq 0.9s ease-in-out infinite; }
.eq i:nth-child(1) { height: 6px; } .eq i:nth-child(2) { height: 11px; animation-delay: -0.3s; } .eq i:nth-child(3) { height: 8px; animation-delay: -0.6s; }
@keyframes eq { 0%, 100% { transform: scaleY(0.4); } 50% { transform: scaleY(1); } }
.row-grip { display: inline-flex; align-items: center; justify-content: center; width: 20px; height: 32px; margin-left: -6px; flex-shrink: 0; color: var(--text-low); cursor: grab; touch-action: none; user-select: none; border-radius: 6px; }
.row-grip:hover { color: var(--accent-a); background: var(--glass-2); }
.row-grip.disabled { opacity: 0.4; cursor: default; pointer-events: none; }
.trow.sortable { cursor: default; }
@media (max-width: 1220px) { .talbum { display: none; } }
.icon-btn.pick { opacity: 1; color: var(--text-faint); }
.icon-btn.pick.on, .icon-btn.pick:hover { color: var(--accent-a); }
.trow:hover .tactions:has(.icon-btn.pick.on), .trow:hover .tactions:has(.icon-btn.pick.locked) { opacity: 1; }
</style>
