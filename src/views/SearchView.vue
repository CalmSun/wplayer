<script setup lang="ts">
import { computed, onActivated, onBeforeUnmount, onDeactivated, onMounted, ref, watch } from 'vue'
import { Search, LoaderCircle, HardDrive, Cloud, Tv, ChevronDown, RefreshCw, Sparkles, X, Play } from 'lucide-vue-next'
import { api, isTauri, type MediaItem } from '@/api'
import { useNavStore } from '@/stores/nav'
import { useLibraryStore } from '@/stores/library'
import { usePlayerStore } from '@/stores/player'
import TrackRow from '@/components/TrackRow.vue'
import MediaCard from '@/components/MediaCard.vue'
import { LatestSearchGate } from '@/lib/searchSession'
import { BILI_SEARCH_PAGE_SIZE, NE_SEARCH_PAGE_SIZE, initialGlobalCursor, mergeSearchItems, nextCursorAfterBili, nextCursorAfterNetEase, type GlobalPageCursor } from '@/lib/globalSearchPaging'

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
const resultQuery = ref('')
const onlineSearch = new LatestSearchGate()
// Pagination runs on the query's page token (separate from query-change invalidation). A new
// keyword or unmount invalidates page requests too; pagination never clears the other provider's rows.
const pageSeq = ref(0)
const neMoreLoading = ref(false)
const biliMoreLoading = ref(false)
const neMoreError = ref('')
const biliMoreError = ref('')
let cursor: GlobalPageCursor = initialGlobalCursor()
let timer = 0

const localTracks = computed<MediaItem[]>(() => {
  const q = query.value.trim().toLowerCase()
  if (!q) return library.tracks.slice(0, 12).map((t) => library.trackToItem(t))
  return library.tracks.filter((t) => t.title.toLowerCase().includes(q) || t.artist.toLowerCase().includes(q) || t.album.toLowerCase().includes(q) || t.genre.toLowerCase().includes(q)).map((t) => library.trackToItem(t))
})
const localVideos = computed<MediaItem[]>(() => { const q = query.value.trim().toLowerCase(); return q ? library.videos.filter((v) => v.title.toLowerCase().includes(q)).map((v) => library.videoToItem(v)) : [] })
const total = computed(() => localTracks.value.length + localVideos.value.length + neResults.value.length + biliResults.value.length)
const neOffsetReactive = ref<number | null>(null)
const biliNextReactive = ref<number | null>(null)
const biliTotalReactive = ref(0)
const biliTotalPagesReactive = ref(0)
function commitCursor(next: GlobalPageCursor) { cursor = next; neOffsetReactive.value = next.neOffset; biliNextReactive.value = next.biliNextPage; biliTotalReactive.value = next.biliTotal; biliTotalPagesReactive.value = next.biliTotalPages }
const neHasMore = computed(() => neOffsetReactive.value !== null && didSearch.value && !loading.value)
const biliHasMore = computed(() => biliNextReactive.value !== null && didSearch.value && !loading.value)

async function runSearch() {
  window.clearTimeout(timer); timer = 0
  onlineSearch.invalidate(); pageSeq.value += 1
  loading.value = false; neMoreLoading.value = false; biliMoreLoading.value = false
  const kw = query.value.trim()
  neResults.value = []; biliResults.value = []
  neError.value = ''; biliError.value = ''; neMoreError.value = ''; biliMoreError.value = ''; didSearch.value = false; resultQuery.value = ''
  commitCursor(initialGlobalCursor())
  if (!kw || !isTauri()) return
  const token = onlineSearch.begin(kw)
  resultQuery.value = kw; didSearch.value = true; loading.value = true
  try {
    const [ne, bi] = await Promise.allSettled([api.neSearch(kw, NE_SEARCH_PAGE_SIZE, 0), api.biliSearchPage(kw, BILI_SEARCH_PAGE_SIZE, 1)])
    if (!onlineSearch.isCurrent(token)) return
    let localCursor = initialGlobalCursor()
    if (ne.status === 'fulfilled') {
      neResults.value = mergeSearchItems([], ne.value)
      localCursor = nextCursorAfterNetEase(localCursor, ne.value.length, neResults.value.length)
    } else { neResults.value = []; neError.value = (ne.reason as Error)?.message ?? '网易云搜索失败' }
    if (bi.status === 'fulfilled') {
      biliResults.value = mergeSearchItems([], bi.value.items)
      localCursor = nextCursorAfterBili(localCursor, bi.value.nextPage, bi.value.total, bi.value.totalPages)
    } else { biliResults.value = []; biliError.value = (bi.reason as Error)?.message ?? 'B 站搜索失败' }
    commitCursor(localCursor)
  } finally { if (onlineSearch.isCurrent(token)) loading.value = false }
}
async function loadMoreNetease() {
  const offset = cursor.neOffset; const activeQuery = resultQuery.value.trim()
  if (offset === null || !activeQuery || loading.value || neMoreLoading.value || !isTauri()) return
  const gen = pageSeq.value
  neMoreLoading.value = true; neMoreError.value = ''
  try {
    const raw = await api.neSearch(activeQuery, NE_SEARCH_PAGE_SIZE, offset)
    if (gen !== pageSeq.value || resultQuery.value.trim() !== activeQuery) return
    const before = neResults.value.length
    neResults.value = mergeSearchItems(neResults.value, raw)
    commitCursor(nextCursorAfterNetEase(cursor, raw.length, neResults.value.length - before))
  } catch (e) { if (gen === pageSeq.value && resultQuery.value.trim() === activeQuery) neMoreError.value = (e as Error).message || '网易云下一页加载失败' } finally { if (gen === pageSeq.value) neMoreLoading.value = false }
}
async function loadMoreBili() {
  const nextPage = cursor.biliNextPage; const activeQuery = resultQuery.value.trim()
  if (nextPage === null || !activeQuery || loading.value || biliMoreLoading.value || !isTauri()) return
  const gen = pageSeq.value
  biliMoreLoading.value = true; biliMoreError.value = ''
  try {
    const found = await api.biliSearchPage(activeQuery, BILI_SEARCH_PAGE_SIZE, nextPage)
    if (gen !== pageSeq.value || resultQuery.value.trim() !== activeQuery) return
    biliResults.value = mergeSearchItems(biliResults.value, found.items)
    commitCursor(nextCursorAfterBili(cursor, found.nextPage, found.total, found.totalPages))
  } catch (e) { if (gen === pageSeq.value && resultQuery.value.trim() === activeQuery) biliMoreError.value = (e as Error).message || 'B 站下一页加载失败' } finally { if (gen === pageSeq.value) biliMoreLoading.value = false }
}
watch(query, () => {
  window.clearTimeout(timer); onlineSearch.invalidate(); pageSeq.value += 1
  loading.value = false; neMoreLoading.value = false; biliMoreLoading.value = false
  neResults.value = []; biliResults.value = []; neError.value = ''; biliError.value = ''; neMoreError.value = ''; biliMoreError.value = ''
  commitCursor(initialGlobalCursor()); didSearch.value = false; resultQuery.value = ''
  const kw = query.value.trim()
  timer = window.setTimeout(() => { nav.searchQuery = kw; void runSearch() }, 420)
})
watch(() => nav.globalSearchSeed, () => { query.value = nav.searchQuery; filter.value = 'all'; void runSearch() })
onMounted(() => { void runSearch() })
onActivated(() => { if (query.value.trim() !== resultQuery.value && !loading.value) void runSearch() })
function cancelPendingSearch() { window.clearTimeout(timer); timer = 0 }
// SearchView is kept alive across route changes. Leaving before the 420 ms debounce expires must not let the
// hidden page update the shared query and start online searches in the background.
onDeactivated(cancelPendingSearch)
onBeforeUnmount(() => { cancelPendingSearch(); onlineSearch.invalidate(); pageSeq.value += 1 })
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
    <div v-else-if="query.trim() !== resultQuery.trim() && !loading" class="empty small searching-next"><div class="empty-icon"><Search :size="26" /></div><h3>正在准备「{{ query.trim() }}」的搜索</h3><p>停止输入片刻后将同时搜索在线来源；下方只显示本地曲库的即时匹配。</p></div>
    <template v-else>
      <template v-if="(filter === 'all' || filter === 'local') && (localTracks.length || localVideos.length)">
        <div class="section-head"><div><div class="eyebrow teal">LOCAL LIBRARY</div><h2><HardDrive :size="19" /> 本地结果 <span class="muted count">{{ localTracks.length + localVideos.length }}</span></h2></div><button class="btn sm" @click="playAllLocal"><Play :size="13" fill="currentColor" /> 播放全部本地结果</button></div>
        <div class="glass list-card">
          <TrackRow v-for="(t, i) in localTracks" :key="t.id" :item="t" :index="i" show-cover show-album @play="play" @add="enqueue" />
          <TrackRow v-for="(v, i) in localVideos" :key="v.id" :item="v" :index="localTracks.length + i" show-cover show-album @play="play" @add="enqueue" />
        </div>
      </template>
      <template v-if="filter === 'all' || filter === 'netease'">
        <div class="section-head"><div><div class="eyebrow rose">NETEASE CLOUD MUSIC</div><h2><Cloud :size="19" class="rose" /> 网易云结果 <span class="muted count">{{ neResults.length }}</span></h2></div><button v-if="neResults.length" class="btn sm" @click="playAllNetease"><Play :size="13" fill="currentColor" /> 播放全部网易云结果</button></div>
        <div v-if="neError" class="err glass"><span>{{ neError }}</span></div>
        <div v-else-if="loading && !neResults.length" class="loading-row"><LoaderCircle :size="20" class="spin" /> 正在搜索网易云音乐「{{ resultQuery }}」…</div>
        <div v-else-if="neResults.length" class="glass list-card">
          <TrackRow v-for="(t, i) in neResults" :key="t.id + i" :item="t" :index="i" show-index show-cover show-album @play="play" @add="enqueue" />
        </div>
        <div v-if="neMoreError" class="err glass"><span>{{ neMoreError }}</span><button class="btn sm" @click="loadMoreNetease"><RefreshCw :size="13" /> 重试</button></div>
        <div v-if="neHasMore && !neMoreError" class="search-more"><button class="btn sm" :disabled="neMoreLoading" @click="loadMoreNetease"><LoaderCircle v-if="neMoreLoading" :size="14" class="spin" /><ChevronDown v-else :size="14" /> {{ neMoreLoading ? '正在加载网易云歌曲…' : '加载更多网易云歌曲' }}</button></div>
        <div v-else-if="didSearch && !loading && neResults.length && !neMoreError && !neHasMore" class="search-more muted">— 网易云已加载全部可用分页 —</div>
        <div v-else-if="didSearch && !loading && !neResults.length" class="empty small"><p>网易云音乐没有找到与「{{ resultQuery }}」相关的歌曲。</p></div>
      </template>
      <template v-if="filter === 'all' || filter === 'bilibili'">
        <div class="section-head"><div><div class="eyebrow cyan">BILIBILI</div><h2><Tv :size="19" class="cyan" /> 哔哩哔哩结果 <span class="muted count">{{ biliResults.length }}</span></h2><span v-if="biliTotalReactive > biliResults.length" class="muted sub">服务端报告约 {{ biliTotalReactive }} 条 / {{ biliTotalPagesReactive }} 页</span></div></div>
        <div v-if="biliError" class="err glass"><span>{{ biliError }}</span></div>
        <div v-else-if="loading && !biliResults.length" class="loading-row"><LoaderCircle :size="20" class="spin" /> 正在搜索哔哩哔哩「{{ resultQuery }}」…</div>
        <div v-else-if="biliResults.length" class="video-grid">
          <MediaCard v-for="v in biliResults" :key="v.id" :item="v" compact @play="play" @add="enqueue" />
        </div>
        <div v-if="biliMoreError" class="err glass"><span>{{ biliMoreError }}</span><button class="btn sm" @click="loadMoreBili"><RefreshCw :size="13" /> 重试</button></div>
        <div v-if="biliHasMore && !biliMoreError" class="search-more"><button class="btn sm" :disabled="biliMoreLoading" @click="loadMoreBili"><LoaderCircle v-if="biliMoreLoading" :size="14" class="spin" /><ChevronDown v-else :size="14" /> {{ biliMoreLoading ? '正在加载哔哩哔哩视频…' : '加载更多哔哩哔哩视频' }}</button></div>
        <div v-else-if="didSearch && !loading && biliResults.length && !biliMoreError && !biliHasMore" class="search-more muted">— 哔哩哔哩已加载当前搜索可返回的全部结果 —</div>
        <div v-else-if="didSearch && !loading && !biliResults.length" class="empty small"><p>哔哩哔哩没有找到与「{{ resultQuery }}」相关的视频。</p></div>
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
.err { display: flex; align-items: center; gap: 12px; padding: 12px 16px; border-radius: 14px; color: #ff9aac; margin-bottom: 10px; }
.search-more { display: flex; justify-content: center; align-items: center; padding: 12px 0 20px; font-size: 12px; }
.section-head .sub { font-size: 12px; margin-left: 12px; font-weight: 400; }
</style>
