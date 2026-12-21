<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { Search, LoaderCircle, HardDrive, Cloud, Tv, Music2, Sparkles, ListPlus, Play, X, Filter } from 'lucide-vue-next'
import { api, isTauri, type MediaItem } from '@/api'
import { useNavStore } from '@/stores/nav'
import { useLibraryStore } from '@/stores/library'
import { usePlayerStore } from '@/stores/player'
import TrackRow from '@/components/TrackRow.vue'
import MediaCard from '@/components/MediaCard.vue'

const nav = useNavStore()
const library = useLibraryStore()
const player = usePlayerStore()
const query = ref(nav.searchQuery || '')
const filter = ref<'all' | 'local' | 'netease' | 'bilibili'>('all')
const loading = ref(false)
const neResults = ref<MediaItem[]>([])
const biliResults = ref<MediaItem[]>([])
const neError = ref('')
const biliError = ref('')
const didSearch = ref(false)
let seq = 0

const localTracks = computed<MediaItem[]>(() => {
  const q = query.value.trim().toLowerCase()
  if (!q) return library.tracks.slice(0, 12).map((t) => library.trackToItem(t))
  return library.tracks.filter((t) => t.title.toLowerCase().includes(q) || t.artist.toLowerCase().includes(q) || t.album.toLowerCase().includes(q) || t.genre.toLowerCase().includes(q)).map((t) => library.trackToItem(t))
})
const localVideos = computed<MediaItem[]>(() => { const q = query.value.trim().toLowerCase(); return q ? library.videos.filter((v) => v.title.toLowerCase().includes(q)).map((v) => library.videoToItem(v)) : [] })
const total = computed(() => localTracks.value.length + localVideos.value.length + neResults.value.length + biliResults.value.length)

async function runSearch() {
  const kw = query.value.trim()
  if (!kw) { neResults.value = []; biliResults.value = []; didSearch.value = false; return }
  if (!isTauri()) return
  const mySeq = ++seq
  loading.value = true; neError.value = ''; biliError.value = ''; didSearch.value = true
  const [ne, bi] = await Promise.allSettled([api.neSearch(kw, 30, 0), api.biliSearch(kw, 24, 1)])
  if (mySeq !== seq) return
  if (ne.status === 'fulfilled') neResults.value = ne.value; else { neResults.value = []; neError.value = (ne.reason as Error)?.message ?? '网易云搜索失败' }
  if (bi.status === 'fulfilled') biliResults.value = bi.value; else { biliResults.value = []; biliError.value = (bi.reason as Error)?.message ?? 'B 站搜索失败' }
  loading.value = false
}
let timer = 0
watch(query, () => { window.clearTimeout(timer); timer = window.setTimeout(() => { nav.searchQuery = query.value; void runSearch() }, 420) })
watch(() => nav.globalSearchSeed, () => { query.value = nav.searchQuery; filter.value = 'all'; void runSearch() })
onMounted(() => { void runSearch() })
function play(item: MediaItem) { void player.playItem(item) }
function enqueue(item: MediaItem) { player.enqueue([item], true) }
function playAllNetease() { if (neResults.value.length) void player.playQueue(neResults.value, 0) }
function playAllLocal() { const list = [...localTracks.value, ...localVideos.value]; if (list.length) void player.playQueue(list, 0) }
</script>

<template>
  <div class="view search-view">
    <header class="page-head">
      <div><div class="eyebrow mono">UNIVERSAL SEARCH</div><h1><Search :size="27" /> 全域搜索</h1><p class="muted desc">一次输入，同时检索本地曲库、网易云音乐与哔哩哔哩。</p></div>
    </header>

    <div class="big-search glass">
      <Search :size="22" />
      <input v-model="query" placeholder="输入歌名、歌手、专辑、UP 主或任意关键词…" spellcheck="false" autofocus />
      <LoaderCircle v-if="loading" :size="20" class="spin" />
      <button v-if="query" class="icon-btn" @click="query = ''"><X :size="16" /></button>
    </div>

    <div class="filters">
      <button class="filter" :class="{ on: filter === 'all' }" @click="filter = 'all'"><Sparkles :size="14" /> 全部 <span class="mono">{{ total }}</span></button>
      <button class="filter" :class="{ on: filter === 'local' }" @click="filter = 'local'"><HardDrive :size="14" /> 本地 <span class="mono">{{ localTracks.length + localVideos.length }}</span></button>
      <button class="filter" :class="{ on: filter === 'netease' }" @click="filter = 'netease'"><Cloud :size="14" /> 网易云 <span class="mono">{{ neResults.length }}</span></button>
      <button class="filter" :class="{ on: filter === 'bilibili' }" @click="filter = 'bilibili'"><Tv :size="14" /> 哔哩哔哩 <span class="mono">{{ biliResults.length }}</span></button>
    </div>

    <div v-if="!query.trim()" class="empty"><div class="empty-icon"><Search :size="30" /></div><h3>输入关键词，三个声源同时出发</h3><p>也可以按 Ctrl K 在任意页面唤起指令面板进行快速搜索与播放。</p></div>
    <template v-else>
      <!-- Local -->
      <template v-if="(filter === 'all' || filter === 'local') && (localTracks.length || localVideos.length)">
        <div class="section-head"><div><div class="eyebrow teal">LOCAL LIBRARY</div><h2><HardDrive :size="19" /> 本地结果 <span class="muted count">{{ localTracks.length + localVideos.length }}</span></h2></div><button class="btn sm" @click="playAllLocal"><Play :size="13" fill="currentColor" /> 播放全部本地结果</button></div>
        <div class="glass list-card">
          <TrackRow v-for="(t, i) in localTracks" :key="t.id" :item="t" :index="i" show-cover show-album @play="play" @add="enqueue" />
          <TrackRow v-for="(v, i) in localVideos" :key="v.id" :item="v" :index="localTracks.length + i" show-cover show-album @play="play" @add="enqueue" />
        </div>
      </template>

      <!-- NetEase -->
      <template v-if="filter === 'all' || filter === 'netease'">
        <div class="section-head"><div><div class="eyebrow rose">NETEASE CLOUD MUSIC</div><h2><Cloud :size="19" class="rose" /> 网易云结果 <span class="muted count">{{ neResults.length }}</span></h2></div><button v-if="neResults.length" class="btn sm" @click="playAllNetease"><Play :size="13" fill="currentColor" /> 播放全部网易云结果</button></div>
        <div v-if="neError" class="err glass"><span>{{ neError }}</span></div>
        <div v-else-if="loading && !neResults.length" class="loading-row"><LoaderCircle :size="20" class="spin" /> 正在搜索网易云音乐…</div>
        <div v-else-if="neResults.length" class="glass list-card">
          <TrackRow v-for="(t, i) in neResults" :key="t.id + i" :item="t" :index="i" show-index show-cover show-album @play="play" @add="enqueue" />
        </div>
        <div v-else-if="didSearch && !loading" class="empty small"><p>网易云音乐没有找到与「{{ query }}」相关的歌曲。</p></div>
      </template>

      <!-- Bilibili -->
      <template v-if="filter === 'all' || filter === 'bilibili'">
        <div class="section-head"><div><div class="eyebrow cyan">BILIBILI</div><h2><Tv :size="19" class="cyan" /> 哔哩哔哩结果 <span class="muted count">{{ biliResults.length }}</span></h2></div></div>
        <div v-if="biliError" class="err glass"><span>{{ biliError }}</span></div>
        <div v-else-if="loading && !biliResults.length" class="loading-row"><LoaderCircle :size="20" class="spin" /> 正在搜索哔哩哔哩…</div>
        <div v-else-if="biliResults.length" class="video-grid">
          <MediaCard v-for="v in biliResults" :key="v.id" :item="v" compact @play="play" @add="enqueue" />
        </div>
        <div v-else-if="didSearch && !loading" class="empty small"><p>哔哩哔哩没有找到与「{{ query }}」相关的视频。</p></div>
      </template>

      <div v-if="didSearch && !loading && total === 0 && !neError && !biliError" class="empty"><div class="empty-icon"><Search :size="28" /></div><h3>三个声源都没有找到结果</h3><p>换一个更简短或更常见的关键词试试，例如只输入歌名或歌手名。</p></div>
    </template>
  </div>
</template>

<style scoped>
.search-view { height: 100%; overflow-y: auto; padding: 10px 30px 40px 18px; }
.page-head { margin: 6px 4px 16px; }
.eyebrow { font-family: var(--font-mono); font-size: 10.5px; letter-spacing: 0.22em; color: var(--accent-a); margin-bottom: 4px; }
.eyebrow.rose { color: #ff7a94; } .eyebrow.cyan { color: #5fd0ff; } .eyebrow.teal { color: var(--accent-a); }
.page-head h1 { margin: 0; font-size: 32px; font-weight: 760; letter-spacing: -0.025em; display: flex; align-items: center; gap: 12px; }
.desc { margin: 8px 0 0; font-size: 13px; }
.big-search { display: flex; align-items: center; gap: 12px; padding: 6px 18px; border-radius: 24px; color: var(--text-low); margin-bottom: 12px; }
.big-search input { flex: 1; height: 52px; background: transparent; border: none; outline: none; font-size: 19px; font-weight: 550; color: var(--text-hi); user-select: text; }
.big-search input::placeholder { color: var(--text-low); }
.filters { display: flex; gap: 6px; margin-bottom: 4px; flex-wrap: wrap; }
.filter { display: inline-flex; align-items: center; gap: 6px; height: 34px; padding: 0 14px; border-radius: 99px; font-size: 12.5px; font-weight: 600; color: var(--text-low); border: 1px solid transparent; transition: all var(--dur-fast); }
.filter:hover { color: var(--text-hi); background: var(--glass-1); }
.filter.on { color: var(--text-hi); background: var(--glass-2); border-color: var(--glass-stroke-strong); }
.filter .mono { font-size: 11px; opacity: 0.7; }
.count { font-size: 13px; font-weight: 500; margin-left: 4px; }
.list-card { border-radius: 24px; padding: 8px 6px 10px; }
.video-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(224px, 1fr)); gap: 18px; }
.loading-row { display: flex; align-items: center; gap: 10px; padding: 22px 12px; color: var(--text-low); font-size: 13px; }
.err { padding: 12px 16px; border-radius: 14px; color: #ffb4c0; font-size: 13px; }
.empty.small { padding: 20px; font-size: 13px; }
.rose { color: #ff7a94; } .cyan { color: #5fd0ff; }
</style>
