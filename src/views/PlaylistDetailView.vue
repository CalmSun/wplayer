<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { ArrowLeft, Play, Shuffle, ListMusic, Trash2, LoaderCircle, Plus } from 'lucide-vue-next'
import { useRoute } from 'vue-router'
import { api, isTauri, type MediaItem, type PlayEntry } from '@/api'
import { useNavStore } from '@/stores/nav'
import { usePlayerStore } from '@/stores/player'
import { useLibraryStore } from '@/stores/library'
import TrackRow from '@/components/TrackRow.vue'

const route = useRoute()
const nav = useNavStore()
const player = usePlayerStore()
const library = useLibraryStore()
const entries = ref<PlayEntry[]>([])
const loading = ref(false)
const playlistId = computed(() => String(route.params.id ?? ''))
const title = computed(() => library.playlists.find((p) => p.id === playlistId.value)?.name ?? '歌单')
const items = computed<MediaItem[]>(() => entries.value.map((e) => { try { return JSON.parse(e.itemJson) as MediaItem } catch { return null } }).filter(Boolean) as MediaItem[])
async function load() { if (!isTauri() || !playlistId.value) return; loading.value = true; try { entries.value = await api.playlistItems(playlistId.value) } catch (e) { player.toast((e as Error).message, 'error') } finally { loading.value = false } }
async function remove(i: number) { const e = entries.value[i]; if (!e) return; try { await api.playlistRemove(playlistId.value, e.position); await load(); await library.refresh() } catch (err) { player.toast((err as Error).message, 'error') } }
function play(i: number) { void player.playQueue(items.value, i) }
function playAll() { if (items.value.length) void player.playQueue(items.value, 0) }
function shuffle() { if (!items.value.length) return; void player.playQueue(items.value, Math.floor(Math.random() * items.value.length)); player.shuffle = true }
watch(() => route.params.id, () => { void load() })
onMounted(() => { if (!library.playlists.length) void library.refresh(); void load() })
</script>

<template>
  <div class="view detail-view">
    <div class="d-head">
      <button class="icon-btn" @click="nav.go('playlists')"><ArrowLeft :size="18" /></button>
      <div class="d-cover"><ListMusic :size="40" /></div>
      <div class="grow" style="min-width:0">
        <div class="eyebrow mono">CUSTOM PLAYLIST</div>
        <h1 class="ellipsis">{{ title }}</h1>
        <div class="muted d-sub">{{ entries.length }} 首曲目 · 本地 / 网易云 / B 站混排</div>
        <div class="row gap-8" style="margin-top:12px">
          <button class="btn primary" :disabled="!entries.length" @click="playAll"><Play :size="15" fill="currentColor" /> 播放全部</button>
          <button class="btn" :disabled="!entries.length" @click="shuffle"><Shuffle :size="15" /> 随机播放</button>
        </div>
      </div>
    </div>
    <div v-if="loading" class="loading-row"><LoaderCircle :size="22" class="spin" /><span>载入歌单…</span></div>
    <div v-else-if="items.length === 0" class="empty"><div class="empty-icon"><ListMusic :size="28" /></div><h3>这张歌单还是空的</h3><p>在任意曲目上使用「加入歌单」把它收进来。</p></div>
    <div v-else class="glass list-card">
      <TrackRow v-for="(it, i) in items" :key="it.id + i" :item="it" :index="i" show-index show-cover show-album @play="() => play(i)" @add="player.enqueue([$event], true)" @remove="remove(i)" />
    </div>
  </div>
</template>

<style scoped>
.detail-view { height: 100%; overflow-y: auto; padding: 10px 30px 40px 18px; }
.d-head { display: flex; align-items: center; gap: 18px; margin: 8px 4px 20px; }
.d-cover { width: 140px; height: 140px; border-radius: 24px; display: grid; place-items: center; flex-shrink: 0; color: rgba(255,255,255,0.85); background: radial-gradient(circle at 30% 25%, color-mix(in srgb, var(--accent-a) 42%, #0c1124), color-mix(in srgb, var(--accent-b) 48%, #0c1124) 72%, #0a0e1e); box-shadow: var(--shadow-soft); }
.eyebrow { font-family: var(--font-mono); font-size: 10.5px; letter-spacing: 0.22em; color: var(--accent-a); margin-bottom: 4px; }
.d-head h1 { margin: 0; font-size: 32px; font-weight: 760; letter-spacing: -0.025em; }
.d-sub { font-size: 13px; margin-top: 4px; }
.list-card { border-radius: 24px; padding: 8px 6px 10px; }
.loading-row { display: flex; align-items: center; justify-content: center; gap: 10px; padding: 44px; color: var(--text-low); font-size: 13px; }
</style>
