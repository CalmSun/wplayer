<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { Play, ListPlus, Heart, Music2, MonitorPlay, Clock3, MessageSquareText, CheckSquare, Square, FolderPlus, RotateCcw } from 'lucide-vue-next'
import { openPlaylistPicker } from '@/stores/playlistPicker'
import { dlPick, dlKey, dlToggle, dlSelectable } from '@/stores/downloadSelection'
import type { MediaItem } from '@/api'
import { usePlayerStore } from '@/stores/player'
import { useLibraryStore } from '@/stores/library'
import { api, isTauri } from '@/api'
import { formatVideoResumeTime, videoResumePositionMs } from '@/lib/videoProgress'
import { isNeteasePlaylistContainer } from '@/lib/mediaContainers'

const props = withDefaults(defineProps<{ item: MediaItem; round?: boolean; rank?: number; showSub?: boolean; compact?: boolean; index?: number }>(), { round: false, showSub: true, compact: false })
const emit = defineEmits<{ play: [item: MediaItem]; add: [item: MediaItem] }>()
const player = usePlayerStore()
const library = useLibraryStore()
const imgFailed = ref(false)
/** Saved resume position for video cards (0 when absent or too near the end). */
const resumeMs = computed(() => props.item.kind === 'video' ? videoResumePositionMs(player.videoProgress[props.item.id], props.item.durationMs || 0) : 0)
const resumePct = computed(() => { const dur = props.item.durationMs || player.videoProgress[props.item.id]?.durationMs || 0; return resumeMs.value > 0 && dur > 0 ? Math.max(1, Math.min(100, Math.round(resumeMs.value / dur * 100))) : 0 })
const picked = computed(() => dlSelectable(props.item) && dlPick.value.has(dlKey(props.item)))
const pick = (e: Event) => { e.stopPropagation(); dlToggle(props.item) }
function itemPickable(it: MediaItem) { return dlSelectable(it) }
watch(() => props.item.coverUrl, () => { imgFailed.value = false })
const isActive = () => player.current?.id === props.item.id
const isPlaying = () => isActive() && player.playing
// Recommendations and owned NetEase playlists reuse this card as containers. Only play opens the playlist;
// song-only actions must never submit the container's id as a track.
const isPlaylist = computed(() => isNeteasePlaylistContainer(props.item))
function isLiked(): boolean {
  const ids: number[] = library.likedIds ?? []
  return props.item.source === 'netease' && ids.includes(Number(props.item.nativeId ?? props.item.id.replace('ne:', '')))
}
function fmt(ms: number) { const s = Math.floor(ms / 1000); return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0') }
function play() { emit('play', props.item) }
function openComments(e: Event) { e.stopPropagation(); const it = props.item; if (isPlaylist.value) return; if (it.source === 'netease') window.dispatchEvent(new CustomEvent('wplayer:comments', { detail: { target: 'open', provider: 'netease', id: Number(it.nativeId ?? it.id.replace('ne:', '')), title: it.title, subtitle: it.subtitle } })); else if (it.source === 'bilibili') window.dispatchEvent(new CustomEvent('wplayer:comments', { detail: { target: 'open', provider: 'bilibili', id: 0, aid: 0, bvid: it.nativeId ?? it.id.replace('bili:', ''), title: it.title, subtitle: it.subtitle } })) }
function add(e: Event) { e.stopPropagation(); if (isPlaylist.value) return; emit('add', props.item) }
async function like(e: Event) {
  e.stopPropagation()
  if (!isTauri() || props.item.source !== 'netease' || isPlaylist.value) return
  if (!library.neteaseAccount) { player.toast('登录网易云音乐后即可喜欢歌曲', 'info'); return }
  try { const id = Number(props.item.nativeId ?? props.item.id.replace('ne:', '')); await api.neLike(id, !isLiked()); await library.refreshLikes(); player.toast(!isLiked() ? '已添加到我喜欢的音乐' : '已取消喜欢', 'success') } catch (err) { player.toast((err as Error).message, 'error') }
}
</script>

<template>
  <article class="card" :class="{ active: isActive(), round, compact }" @dblclick="play">
    <div class="art" :class="{ round }" @click="play">
      <img v-if="item.coverUrl && !imgFailed" :src="item.coverUrl" alt="" loading="lazy" referrerpolicy="no-referrer" @error="imgFailed = true" />
      <div v-else class="art-fallback" :class="item.source">
        <MonitorPlay v-if="item.kind === 'video'" :size="compact ? 24 : 34" />
        <Music2 v-else :size="compact ? 24 : 34" />
      </div>
      <div class="art-shade"></div>
      <span v-if="rank !== undefined" class="rank mono" :class="{ top: rank <= 3 }">{{ String(rank).padStart(2, '0') }}</span>
      <span v-if="item.source !== 'local'" class="src-tag" :class="item.source">{{ item.source === 'netease' ? '网易云' : 'B站' }}</span>
      <span v-if="resumeMs > 0" class="resume-badge mono" :title="'上次看到 ' + formatVideoResumeTime(resumeMs) + ' · 点击卡片继续播放'"><RotateCcw :size="10" /> {{ formatVideoResumeTime(resumeMs) }}</span>
      <span v-if="resumeMs > 0" class="resume-track" aria-hidden="true"><i :style="{ width: resumePct + '%' }"></i></span>
      <span v-if="item.kind === 'video' && item.durationMs" class="dur-badge mono"><Play :size="10" fill="currentColor" /> {{ fmt(item.durationMs) }}</span>
      <button class="play-orb" :class="{ show: isPlaying() }" :title="isPlaying() ? '正在播放' : '播放'" @click.stop="play">
        <span v-if="isPlaying()" class="eq"><i></i><i></i><i></i></span>
        <Play v-else :size="compact ? 16 : 20" fill="currentColor" style="margin-left:2px" />
      </button>
      <div class="art-actions" @dblclick.stop>
        <button v-if="itemPickable(item)" class="mini-orb" :class="{ on: picked }" :title="picked ? '取消选择下载' : '选择用于批量下载'" :aria-pressed="picked" @click="pick"><CheckSquare v-if="picked" :size="14" /><Square v-else :size="14" /></button>
        <button v-if="item.source === 'netease' && !isPlaylist" class="mini-orb" :class="{ liked: isLiked() }" title="喜欢" @click="like"><Heart :size="14" :fill="isLiked() ? 'currentColor' : 'none'" /></button>
        <button v-if="item.source !== 'local' && !isPlaylist" class="mini-orb" title="查看评论" @click="openComments"><MessageSquareText :size="14" /></button>
        <button v-if="!isPlaylist" class="mini-orb" title="加入播放队列" @click="add"><ListPlus :size="15" /></button>
        <button v-if="!isPlaylist" class="mini-orb" title="加入歌单" @click.stop="openPlaylistPicker(item)"><FolderPlus :size="14" /></button>
      </div>
    </div>
    <div v-if="!compact" class="meta" @click="play">
      <div class="title ellipsis" :title="item.title">{{ item.title }}</div>
      <div v-if="showSub" class="sub ellipsis" :title="item.subtitle">{{ item.subtitle }}</div>
    </div>
    <div v-else class="compact-meta">
      <div class="compact-title ellipsis" :title="item.title">{{ item.title }}</div>
      <div class="compact-sub ellipsis">{{ item.subtitle }}</div>
    </div>
  </article>
</template>

<style scoped>
.card { min-width: 0; cursor: pointer; }
.art { position: relative; aspect-ratio: 1; border-radius: 20px; overflow: hidden; background: var(--glass-1); box-shadow: 0 14px 34px -18px rgba(0,0,0,0.6); transition: transform 0.45s var(--ease-out), box-shadow 0.45s var(--ease-out); isolation: isolate; }
.card:hover .art { transform: translateY(-5px) scale(1.015); box-shadow: 0 26px 50px -20px color-mix(in srgb, var(--accent-b) 55%, rgba(0,0,0,0.7)); }
.art.round { border-radius: 50%; }
.art img { width: 100%; height: 100%; object-fit: cover; transition: transform 0.7s var(--ease-out); }
.card:hover .art img { transform: scale(1.06); }
.art-fallback { width: 100%; height: 100%; display: grid; place-items: center; color: rgba(255,255,255,0.78); background: radial-gradient(circle at 30% 25%, color-mix(in srgb, var(--accent-a) 42%, #0c1124), color-mix(in srgb, var(--accent-b) 46%, #0c1124) 70%, #0a0e1e); }
.art-fallback.bilibili { background: radial-gradient(circle at 30% 25%, #2bb8ff, #0b3c7a 70%, #0a1a3e); }
.art-fallback.netease { background: radial-gradient(circle at 30% 25%, #ff5c7a, #7a1f4a 70%, #2a0d22); }
.art-shade { position: absolute; inset: 0; background: linear-gradient(to top, rgba(4,6,14,0.72) 0%, rgba(4,6,14,0.1) 42%, transparent 60%); opacity: 0; transition: opacity var(--dur-med); }
.card:hover .art-shade, .card.active .art-shade { opacity: 1; }
.rank { position: absolute; left: 12px; top: 8px; font-size: 26px; font-weight: 700; color: rgba(255,255,255,0.9); text-shadow: 0 2px 12px rgba(0,0,0,0.6); letter-spacing: -0.04em; }
.rank.top { color: var(--accent-a); }
.src-tag { position: absolute; right: 10px; top: 10px; font-size: 10px; font-weight: 700; padding: 3px 8px; border-radius: 99px; background: rgba(5,8,18,0.55); color: #fff; backdrop-filter: blur(8px); border: 1px solid rgba(255,255,255,0.12); }
.dur-badge { position: absolute; right: 10px; bottom: 10px; display: inline-flex; align-items: center; gap: 3px; font-size: 10.5px; padding: 2px 7px; border-radius: 6px; background: rgba(5,8,18,0.62); color: #fff; backdrop-filter: blur(8px); }
.play-orb { position: absolute; right: 12px; bottom: 12px; width: 46px; height: 46px; border-radius: 50%; display: grid; place-items: center; color: #050a14; background: linear-gradient(135deg, var(--accent-a), var(--accent-b)); box-shadow: 0 10px 26px -6px color-mix(in srgb, var(--accent-b) 80%, transparent); transform: translateY(10px) scale(0.8); opacity: 0; transition: all 0.35s var(--ease-spring); }
.card:hover .play-orb, .card.active .play-orb { opacity: 1; transform: none; }
.card.compact .play-orb { width: 38px; height: 38px; right: 10px; bottom: 10px; }
.card.compact .art { aspect-ratio: 16 / 9; border-radius: 12px; }
.card.compact .art img { object-fit: cover; }
.card.compact .compact-title { font-size: 13.5px; line-height: 1.42; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; white-space: normal; overflow: hidden; }
.card.compact .compact-meta { padding: 8px 2px 0; }
.card.compact .art-actions { bottom: 8px; left: 8px; gap: 5px; }
.card.compact .mini-orb { width: 26px; height: 26px; }
.card.compact:hover .art img { transform: scale(1.04); }
.play-orb:hover { filter: brightness(1.1); transform: scale(1.06) !important; }
.play-orb.show { opacity: 1; transform: none; background: linear-gradient(135deg, var(--accent-a), var(--accent-b)); }
.eq { display: inline-flex; align-items: flex-end; gap: 2px; height: 14px; }
.eq i { width: 2.5px; border-radius: 2px; background: #050a14; animation: eq 0.9s ease-in-out infinite; }
.eq i:nth-child(1) { height: 8px; } .eq i:nth-child(2) { height: 13px; animation-delay: -0.3s; } .eq i:nth-child(3) { height: 10px; animation-delay: -0.6s; }
@keyframes eq { 0%, 100% { transform: scaleY(0.4); } 50% { transform: scaleY(1); } }
.art-actions { position: absolute; left: 10px; bottom: 12px; display: flex; gap: 6px; opacity: 0; transform: translateY(6px); transition: all 0.3s var(--ease-out); }
.card:hover .art-actions { opacity: 1; transform: none; }
.mini-orb { width: 30px; height: 30px; border-radius: 50%; display: grid; place-items: center; color: #fff; background: rgba(8,10,22,0.55); border: 1px solid rgba(255,255,255,0.14); backdrop-filter: blur(10px); transition: background var(--dur-fast), transform var(--dur-fast); }
.mini-orb:hover { background: rgba(8,10,22,0.85); transform: scale(1.1); }
.mini-orb.liked { color: #ff6b8b; }
.meta { padding: 11px 4px 0; }
.title { font-size: 13.5px; font-weight: 650; color: var(--text-hi); letter-spacing: -0.005em; }
.card.active .title { color: var(--accent-a); }
.sub { margin-top: 3px; font-size: 12px; color: var(--text-low); }
.card.round .meta { text-align: center; }
.compact-meta { padding: 10px 2px 0; }
.compact-title { font-size: 14.5px; font-weight: 650; color: var(--text-hi); }
.compact-sub { margin-top: 2px; font-size: 12px; color: var(--text-low); }
.mini-orb.on { color: var(--accent-a); border-color: color-mix(in srgb, var(--accent-a) 48%, transparent); }

.resume-badge { position: absolute; left: 10px; top: 10px; z-index: 2; display: inline-flex; align-items: center; gap: 3px; font-size: 10.5px; padding: 2px 7px; border-radius: 6px; background: rgba(5,8,18,0.7); color: #ffe4c4; border: 1px solid rgba(255,196,128,0.38); backdrop-filter: blur(8px); pointer-events: none; }
.resume-track { position: absolute; left: 0; right: 0; bottom: 0; height: 3px; z-index: 2; background: rgba(5,8,18,0.5); pointer-events: none; }
.resume-track i { display: block; height: 100%; background: linear-gradient(90deg, #ffb86b, #ff7e5f); border-radius: 0 2px 2px 0; }
</style>
