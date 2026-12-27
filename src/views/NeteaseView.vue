<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import { Search, Play, Pause, ListPlus, Heart, LoaderCircle, Flame, TrendingUp, Sparkles, Radio, RefreshCw, Cloud, LogIn, ChevronLeft, Disc3, ArrowUpRight, MessageCircle, Music2, ListMusic, LogOut, Download, X, CheckCircle2, ChevronDown, Settings2 } from 'lucide-vue-next'
import { api, isTauri, listen, type CloudSong, type DownloadProgress, type MediaItem, type PlaylistInfo } from '@/api'
import { useNeteaseStore } from '@/stores/netease'
import { usePlayerStore } from '@/stores/player'
import { useLibraryStore } from '@/stores/library'
import { useNavStore } from '@/stores/nav'
import MediaCard from '@/components/MediaCard.vue'
import TrackRow from '@/components/TrackRow.vue'
import BatchDownloadPicker from '@/components/BatchDownloadPicker.vue'
import { dlClear, dlKey, dlPick, dlPicked, dlPickedItems, dlSelectable, dlSelected } from '@/stores/downloadSelection'
import { applyBatchProgress, batchStateLabel, batchSummary, emptyBatchState, finishBatchState, remainingAfterBatch, singleDownloadOutcome, type BatchProgressState } from '@/lib/downloadFeedback'
import { CLOUD_PAGE_SIZE, CLOUD_MAX_PAGES, CLOUD_SORT_OPTIONS, mergeCloudPage, cloudFilterCounts, filterCloudSongs, sortCloudSongs, cloudStats, formatCloudSize, formatCloudAdded, type CloudFilter, type CloudSort } from '@/lib/cloudLibrary'
import { advanceSearchCursor, initialSearchCursor, mergeNetEaseSearch, NE_SEARCH_FIRST_PAGE, NE_SEARCH_MORE_PAGE, type NetEaseSearchCursor } from '@/lib/neteaseSearchPaging'
import { AccountDataGate, accountChanged } from '@/lib/accountData'
import { NETEASE_QUALITY_OPTIONS } from '@/lib/neteaseQuality'
import { isPlainEnterSubmit } from '@/lib/replySubmit'

const ne = useNeteaseStore()
const player = usePlayerStore()
const library = useLibraryStore()
const nav = useNavStore()

const tab = ref<'discover' | 'charts' | 'playlist' | 'search' | 'account' | 'cloud' | 'similar'>('discover')
const keyword = ref('')
const results = ref<MediaItem[]>([])
const searching = ref(false)
const didSearch = ref(false)
const searchError = ref('')
const quality = computed(() => player.neteaseQuality)
const qualities = NETEASE_QUALITY_OPTIONS
const myPlaylists = ref<PlaylistInfo[]>([])
const playlistQuery = ref('')
const playlistKind = ref<'all' | 'created' | 'collected'>('all')
const playlistLimit = ref(36)
// specialType=0 also includes personally created lists. Use the backend's explicit owner uid and subscribed flag first.
const playlistOwned = (p: PlaylistInfo): boolean => { if (p.subscribed === true || p.specialType === 10) return false; if (p.subscribed === false) return true; if (p.ownerId && library.neteaseAccount?.uid) return p.ownerId === library.neteaseAccount.uid; return p.specialType !== 0 }
const playlistIsLiked = (p: PlaylistInfo): boolean => p.specialType === 5
const filteredMyPlaylists = computed(() => { const q = playlistQuery.value.trim().toLowerCase(); return myPlaylists.value.filter((p) => { if (playlistKind.value === 'created' && !playlistOwned(p)) return false; if (playlistKind.value === 'collected' && playlistOwned(p)) return false; return !q || p.name.toLowerCase().includes(q); }) })
const shownMyPlaylists = computed(() => filteredMyPlaylists.value.slice(0, playlistLimit.value))
watch([playlistQuery, playlistKind], () => { playlistLimit.value = 36 })
const loadingMine = ref(false)
const recommendedSongs = ref<MediaItem[]>([])
const likedSongs = ref<MediaItem[]>([])
// Account-scoped lists (playlists, daily mix, liked songs, profile) must never be overwritten by
// a slow response from a previous account after switching accounts or logging out.
const mineGate = new AccountDataGate()
const likedGate = new AccountDataGate()
const profileGate = new AccountDataGate()
const cloudSongs = ref<CloudSong[]>([])
const cloudLoading = ref(false)
const cloudError = ref('')
const cloudQuery = ref('')
const cloudFilter = ref<CloudFilter>('all')
const cloudSort = ref<CloudSort>('recent')
const cloudPage = ref(0)
const cloudDone = ref(false)
const cloudVisible = ref(50)
const cloudStatsView = computed(() => cloudStats(cloudSongs.value))
const cloudCounts = computed(() => cloudFilterCounts(cloudSongs.value))
const cloudFiltered = computed(() => sortCloudSongs(filterCloudSongs(cloudSongs.value, cloudQuery.value, cloudFilter.value), cloudSort.value))
const cloudShown = computed(() => cloudFiltered.value.slice(0, cloudVisible.value))
const cloudFiltering = computed(() => !!cloudQuery.value.trim() || cloudFilter.value !== 'all')
// Playback/queue/download apply to the whole filtered result, not merely the visible first 50 rows.
const cloudActionCount = computed(() => cloudFiltering.value ? cloudFiltered.value.length : cloudSongs.value.length)
const cloudActionsScoped = computed(() => cloudFiltering.value || cloudPartial.value)
watch([cloudQuery, cloudFilter, cloudSort], () => { cloudVisible.value = 50 })
// Public account profile summary (from kaoyan-helper's user-detail card): read-only stats, never mutate the account.
interface AccountProfile { uid: number; nickname: string; avatar: string; signature: string; level: number; fans: number; follows: number; playlists: number; listenedSongs: number; createdDays: number }
const profile = ref<AccountProfile | null>(null)
const profileLoading = ref(false)
const profileError = ref('')
async function loadProfile(uid: number) {
  const token = profileGate.begin(uid)
  profile.value = null; profileError.value = ''
  if (!uid || !isTauri()) return
  profileLoading.value = true
  try {
    const raw = await api.neUserDetail(uid)
    if (!profileGate.isCurrent(token, library.neteaseAccount?.uid ?? 0)) return
    const p = raw?.profile
    if (!p || typeof p !== 'object') throw new Error('账号资料暂时不可用')
    const n = (v: unknown) => Number.isFinite(Number(v)) ? Math.max(0, Number(v)) : 0
    profile.value = { uid: n(p.userId), nickname: typeof p.nickname === 'string' ? p.nickname : '', avatar: typeof p.avatarUrl === 'string' ? p.avatarUrl : '', signature: typeof p.signature === 'string' ? p.signature.trim() : '', level: n(p.level ?? raw.level), fans: n(p.followeds), follows: n(p.follows), playlists: n(p.playlistCount), listenedSongs: n(raw.listenSongs), createdDays: n(raw.createDays) }
  } catch (e) { if (profileGate.isCurrent(token, library.neteaseAccount?.uid ?? 0)) profileError.value = (e as Error).message || '账号资料加载失败' } finally { if (profileGate.isCurrent(token, library.neteaseAccount?.uid ?? 0)) profileLoading.value = false }
}
const intelligenceLoading = ref(false)
const downloadBusy = ref('')
const downloadMsg = ref('')
const downloadDir = ref('')
const batchBusy = ref(false)
const batchState = ref<BatchProgressState | null>(null)
// Unique id of the active batch invocation. Backend progress events carry the same runId so late
// events from a previous run can never increment a newer run's counts.
let batchRunSeq = 0
let activeBatchRun = 0
let stopDownloadProgress: (() => void) | null = null
let unmounted = false
const visibleCount = ref(30)
const pageSize = ref(50)
const visibleTracks = computed(() => ne.activeTracks.slice(0, pageSize.value))
const visibleLiked = computed(() => likedSongs.value.slice(0, visibleCount.value))
const visibleRecommended = computed(() => recommendedSongs.value.slice(0, Math.max(12, visibleCount.value)))
function showMorePlaylist() { pageSize.value = Math.min(ne.activeTracks.length, pageSize.value + 50) }
function showMoreLiked() { visibleCount.value = Math.min(likedSongs.value.length, visibleCount.value + 50) }
const searchLimit = ref(NE_SEARCH_FIRST_PAGE)
const searchCursor = ref<NetEaseSearchCursor>(initialSearchCursor())
const searchMoreError = ref('')
// Query that produced the currently displayed results. Typing in the input box must not relabel
// old rows or send later pages to a different keyword until a new search is actually submitted.
const searchQuery = ref('')
const route = useRoute()
// Query is part of the tab state so returning from album/artist search never shows its old seed.
const searchId = ref(0)
const downloadDialog = ref<{ items: MediaItem[]; label: string; preselect?: boolean } | null>(null)
const similarSongs = ref<MediaItem[]>([])
const similarFor = ref('')
const similarLoading = ref(false)
let similarSeed = 0
async function loadSimilar(item: MediaItem) {
  if (item.source !== 'netease' || similarLoading.value) return
  const seed = Number(item.nativeId ?? item.id.replace('ne:', '')); if (!seed) return
  const req = ++similarSeed; similarLoading.value = true; similarSongs.value = []; similarFor.value = item.title; keyword.value = item.title
  tab.value = 'similar'
  try { const list = await api.neSimilarSongs(seed, 20, 0); if (req !== similarSeed) return; similarSongs.value = list.filter((x) => x.source === 'netease' && x.id !== item.id); if (!similarSongs.value.length) player.toast('暂时没有找到相似歌曲，换一首歌试试', 'info') } catch (e) { if (req === similarSeed) player.toast((e as Error).message || '相似歌曲加载失败', 'error') } finally { if (req === similarSeed) similarLoading.value = false }
}
const searchSeedSong = computed(() => { const c = player.current; if (c?.source === 'netease') return c; return ne.activeTracks[0] ?? null })
const pickedCount = computed(() => dlPick.value.size)
// A single action for every NetEase list: checked rows can be collected across tabs and searched
// pages, then confirmed together here instead of losing the selection when switching views.
function openPickedDialog() { const picked = dlPicked(); if (!picked.length) { player.toast('请先勾选要下载的歌曲', 'info'); return } openBatchDialog(picked, '已勾选的 ' + picked.length + ' 首歌', true) }
const searchingMore = ref(false)
const downloadingIds = ref<number[]>([])

function fmtCount(n: number) { return n >= 1e8 ? (n / 1e8).toFixed(1) + '亿' : n >= 1e4 ? (n / 1e4).toFixed(1) + '万' : String(n) }

function onSearchKeydown(e: KeyboardEvent) {
  // Enter that confirms an IME candidate belongs to text composition, not to a new search.
  if (!isPlainEnterSubmit(e)) return
  e.preventDefault()
  void doSearch()
}
async function doSearch() {
  const kw = keyword.value.trim(); if (!kw) return
  tab.value = 'search'; searching.value = true; searchError.value = ''; searchMoreError.value = ''
  const id = ++searchId.value
  searchQuery.value = kw
  didSearch.value = false; searchingMore.value = false; results.value = []; searchCursor.value = initialSearchCursor()
  try {
    const found = await api.neSearch(kw, NE_SEARCH_FIRST_PAGE, 0)
    if (id !== searchId.value) return
    const merged = mergeNetEaseSearch([], found)
    results.value = merged.rows; didSearch.value = true; searchLimit.value = merged.rows.length
    searchCursor.value = advanceSearchCursor(0, NE_SEARCH_FIRST_PAGE, found.length, merged.added)
    searchError.value = found.length ? '' : '没有找到相关歌曲，换个关键词试试'
  } catch (e) { if (id === searchId.value) { searchError.value = (e as Error).message; results.value = []; searchCursor.value = initialSearchCursor() } } finally { if (id === searchId.value) searching.value = false }
}
function resetSearch() { searchId.value += 1; results.value = []; searchError.value = ''; searchMoreError.value = ''; searchCursor.value = initialSearchCursor(); didSearch.value = false; searching.value = false; searchingMore.value = false; searchQuery.value = ''; keyword.value = '' }
async function hotClick(kw: string) { keyword.value = kw; await doSearch() }
// Leaving the search tab (e.g. back to Discover/Charts) must not leave a submitted-query label
// showing while the user is merely typing a different draft in the shared search box.
watch(tab, (t) => { if (t !== 'search') { searchQuery.value = ''; if (t !== 'similar') { searchMoreError.value = ''; searchingMore.value = false; searching.value = false } } })
async function openPlaylist(id: number) { tab.value = 'playlist'; visibleCount.value = 30; pageSize.value = 50; await ne.openPlaylist(id) }
// A user may open one of their own playlists inline in My Music, then browse back without losing the account view.
async function openOwnedPlaylist(id: number) { await openPlaylist(id) }
watch(() => route.query.id, (id) => { if (id && account.value && Number(id) > 0 && Number(id) !== ne.activePlaylist?.id) { dlClear(); void openPlaylist(Number(id)) } }, { immediate: true })
watch(() => ne.activePlaylist?.id, () => { dlClear(); visibleCount.value = 30; pageSize.value = 50 })
function playAll() { const list = ne.activeTracks; if (list.length) void player.playQueue(list, 0) }
function shufflePlay() { const list = ne.activeTracks; if (!list.length) return; void player.playQueue(list, Math.floor(Math.random() * list.length)); player.shuffle = true }
/** Clicking one song in a visible NetEase list plays that list from the chosen row, so next/previous keep working in-context. */
function playFromList(items: MediaItem[], item: MediaItem) {
  const index = items.findIndex((x) => x.id === item.id)
  if (index >= 0) void player.playQueue(items, index)
  else void player.playItem(item)
}
function playItem(item: MediaItem) { playFromList(ne.activeTracks, item) }
function addItem(item: MediaItem) { player.enqueue([item], true) }
function openComments(item: MediaItem, mode: 'hot' | 'time' = 'hot') {
  if (item.source !== 'netease') return
  window.dispatchEvent(new CustomEvent('wplayer:comments', { detail: { target: 'open', provider: 'netease', id: Number(item.nativeId ?? item.id.replace('ne:', '')), title: item.title, subtitle: item.subtitle, mode } }))
}
function openLatestComments() {
  const c = player.current
  const item = (c && c.source === 'netease' && c) || ne.activeTracks[0] || likedSongs.value[0] || recommendedSongs.value[0]
  if (!item) { player.toast('当前没有可查看评论的歌曲', 'info'); return }
  openComments(item, 'time')
}
async function loadMine() {
  const uid = library.neteaseAccount?.uid ?? 0
  if (!uid) return
  const token = mineGate.begin(uid)
  const current = () => mineGate.isCurrent(token, library.neteaseAccount?.uid ?? 0)
  visibleCount.value = 30
  loadingMine.value = true
  try {
    const list = await api.neUserPlaylists(uid, 1000, 0)
    if (current()) { myPlaylists.value = list; playlistLimit.value = 36 }
    const mix = await api.neRecommendSongs().catch(() => null)
    if (current() && mix) recommendedSongs.value = mix
  } catch { /* ignore */ } finally { if (current()) loadingMine.value = false }
}
function setQuality(q: string) { const next = player.setNeteaseQuality(q); player.toast('已切换网易云音质偏好：' + (qualities.find((x) => x.v === next)?.l ?? next), 'success') }
async function loginOut() { try { await api.neLogout(); player.toast('已退出网易云音乐，可扫码登录其他账号', 'success') } catch (e) { player.toast((e as Error).message, 'error') } library.likedIds = []; await library.refreshNeteaseAccount() }
const account = computed(() => library.neteaseAccount)


async function loadLiked(force = false) {
  const uid = library.neteaseAccount?.uid ?? 0
  if (!uid) return
  const token = likedGate.begin(uid)
  const current = () => likedGate.isCurrent(token, library.neteaseAccount?.uid ?? 0)
  try {
    const list = await api.neLikedSongs(uid)
    if (current()) likedSongs.value = list
  } catch (e) { if (current()) { if (force) player.toast((e as Error).message, 'error'); likedSongs.value = [] } }
}
// Cloud browsing: first page is usable immediately; later pages append in the background.
// A refresh or logout bumps cloudSeq so a superseded scan can never append to the new account/list.
let cloudSeq = 0
let cloudScan: Promise<void> | null = null
const cloudPartial = computed(() => !cloudDone.value && cloudSongs.value.length > 0)
function cloudResetView() { cloudQuery.value = ''; cloudFilter.value = 'all'; cloudSort.value = 'recent'; cloudVisible.value = 50 }
async function loadCloud(force = false) {
  if (!isTauri()) return
  if (cloudScan && !force) return cloudScan
  if (!force) {
    // Returning to the tab must reuse the loaded cloud library rather than silently rescanning.
    if (cloudDone.value) return
    if (cloudSongs.value.length) { if (!cloudError.value) await loadMoreCloud(); return }
  }
  const seq = ++cloudSeq
  cloudLoading.value = true; cloudError.value = ''; cloudPage.value = 0; cloudDone.value = false; cloudSongs.value = []; cloudResetView()
  // Mark the scan as active synchronously, before the first page resolves, so rapid tab clicks share it.
  let releaseScan: (() => void) | undefined
  const active = new Promise<void>((resolve) => { releaseScan = resolve })
  cloudScan = active
  const scan = (async () => {
    let reachedEnd = false
    let failed: unknown = null
    try {
      for (let page = 0; page < CLOUD_MAX_PAGES; page++) {
        const rows = await api.neCloudDrive(CLOUD_PAGE_SIZE, page * CLOUD_PAGE_SIZE)
        if (seq !== cloudSeq) return
        cloudSongs.value = mergeCloudPage(cloudSongs.value, rows)
        cloudPage.value = page + 1
        if (rows.length < CLOUD_PAGE_SIZE) { reachedEnd = true; break }
      }
    } catch (e) { failed = e }
    if (seq !== cloudSeq) return
    // Keep pages already fetched on error. Retrying resumes from the first incomplete page;
    // mergeCloudPage de-duplicates rows if the library shifted between requests.
    cloudDone.value = failed === null && reachedEnd
    if (failed !== null) {
      cloudError.value = (failed as Error).message || '音乐云盘加载失败'
      if (!cloudSongs.value.length) player.toast(cloudError.value, 'error')
    } else if (!cloudDone.value) {
      cloudError.value = '云盘超过当前 100 页的单次扫描上限，已保留读取到的歌曲。'
    } else if (force && !cloudSongs.value.length) {
      player.toast('音乐云盘为空，或接口需要重新登录', 'info')
    }
    cloudLoading.value = false
  })()
  try { await scan } finally { if (seq === cloudSeq) cloudLoading.value = false; if (cloudScan === active) cloudScan = null; releaseScan?.() }
}
async function loadMoreCloud() {
  if (cloudLoading.value || cloudDone.value || cloudError.value) return
  const seq = cloudSeq; const start = cloudPage.value
  cloudLoading.value = true; cloudError.value = ''
  try {
    if (start >= CLOUD_MAX_PAGES) { cloudError.value = '云盘超过当前 100 页的单次扫描上限，已保留读取到的歌曲。'; return }
    for (let page = start; page < CLOUD_MAX_PAGES; page++) {
      const rows = await api.neCloudDrive(CLOUD_PAGE_SIZE, page * CLOUD_PAGE_SIZE)
      if (seq !== cloudSeq) return
      cloudSongs.value = mergeCloudPage(cloudSongs.value, rows)
      cloudPage.value = page + 1
      if (rows.length < CLOUD_PAGE_SIZE) { cloudDone.value = true; break }
    }
    if (seq === cloudSeq && !cloudDone.value && !cloudError.value) cloudError.value = '云盘超过当前 100 页的单次扫描上限，已保留读取到的歌曲。'
  } catch (e) { if (seq === cloudSeq) cloudError.value = (e as Error).message || '音乐云盘加载失败' }
  finally { if (seq === cloudSeq) cloudLoading.value = false }
}
function retryCloud() { if (cloudError.value && cloudSongs.value.length && !cloudDone.value) { cloudError.value = ''; void loadMoreCloud() } else void loadCloud(true) }
function cloudCancel() { cloudSeq += 1; cloudScan = null; cloudLoading.value = false }
function cloudActionItems(): MediaItem[] { return (cloudFiltering.value ? cloudFiltered.value : cloudSongs.value).map((c) => c.item) }
function cloudPlayAll() { const list = cloudActionItems(); if (list.length) void player.playQueue(list, 0) }
function cloudEnqueueShown() { const list = cloudActionItems(); if (list.length) player.enqueue(list) }
function cloudDownloadShown() { const list = cloudActionItems(); if (list.length) openBatchDialog(list, cloudFiltering.value ? '音乐云盘 · 当前筛选' : cloudPartial.value ? '音乐云盘 · 已载入' : '音乐云盘') }
function findLikedPlaylist(): PlaylistInfo | null {
  return myPlaylists.value.find((p) => (p as any).specialType === 5 || /喜欢/.test(p.name)) ?? null
}
async function ensureMyPlaylists(): Promise<void> {
  const uid = library.neteaseAccount?.uid ?? 0
  if (myPlaylists.value.length || !uid) return
  const token = mineGate.begin(uid)
  try {
    const list = await api.neUserPlaylists(uid, 1000, 0)
    if (mineGate.isCurrent(token, library.neteaseAccount?.uid ?? 0)) { myPlaylists.value = list; playlistLimit.value = 36 }
  } catch { /* handled by caller */ }
}
async function startIntelligence() {
  if (!library.neteaseAccount) { player.toast('请先登录网易云音乐后再开启心动模式', 'info'); return }
  if (intelligenceLoading.value) return
  await ensureMyPlaylists()
  const liked = findLikedPlaylist()
  if (!liked) { player.toast('未找到「我喜欢的音乐」歌单，无法确定心动模式的歌单', 'error'); return }
  let seed = 0
  const cur = player.current
  if (cur?.source === 'netease') seed = Number(cur.nativeId ?? cur.id.replace('ne:', ''))
  if (!seed && ne.activeTracks.length) seed = Number(ne.activeTracks[0].nativeId ?? ne.activeTracks[0].id.replace('ne:', ''))
  if (!seed && likedSongs.value.length) seed = Number(likedSongs.value[0].nativeId ?? likedSongs.value[0].id.replace('ne:', ''))
  if (!seed) { player.toast('请先播放一首歌曲作为心动模式的种子', 'info'); return }
  intelligenceLoading.value = true
  try {
    const list = await api.neIntelligence(seed, liked.id)
    if (list.length) {
      await player.playQueue(list, 0)
      player.toast('心动模式已开启（智能推荐）：' + liked.name + '（' + list.length + ' 首）', 'success')
    } else {
      player.toast('心动模式暂未获取到推荐歌曲，请稍后重试', 'info')
    }
  } catch (e) { player.toast((e as Error).message || '心动模式开启失败', 'error') } finally { intelligenceLoading.value = false }
}
function songIdOf(item: MediaItem): number { return Number(item.nativeId ?? item.id.replace('ne:', '')) }
function openBatchDialog(items: MediaItem[], label: string, fromSelection = false) {
  if (batchBusy.value) { player.toast('已有下载任务在进行中', 'info'); return }
  if (!isTauri()) return
  const list = items.filter(dlSelectable)
  if (!list.length) { player.toast('当前列表没有可下载的网易云歌曲', 'info'); return }
  // Always ask which tracks to include, even when the caller only has one or two; never download on a bare click.
  // Cross-list selection is already an explicit user choice: preselect exactly those rows.
  downloadDialog.value = { items: list, label, preselect: fromSelection }
}
async function confirmBatch(items: MediaItem[]) {
  if (!downloadDialog.value || !items.length) return
  const label = downloadDialog.value.label
  downloadDialog.value = null
  await batchDownload(items, label)
}
async function batchDownload(items: MediaItem[], label: string) {
  if (batchBusy.value) { player.toast('已有下载任务在进行中', 'info'); return }
  if (!isTauri()) return
  const list = items.filter((t) => t.source === 'netease' && songIdOf(t) > 0)
  if (!list.length) { player.toast('没有可下载的网易云歌曲', 'info'); return }
  const unique = Array.from(new Map(list.map((t) => [songIdOf(t), t])).values())
  const runId = ++batchRunSeq; activeBatchRun = runId
  batchBusy.value = true; batchState.value = emptyBatchState(unique.length, '准备下载…')
  player.toast('开始批量下载「' + label + '」共 ' + unique.length + ' 首（音频与可用歌词分别报告）', 'info')
  try {
    const res = await api.neDownloadBatch(unique.map((t) => ({ songId: songIdOf(t), name: t.subtitle + ' - ' + t.title })), quality.value, runId)
    if (unmounted || activeBatchRun !== runId) return
    batchState.value = finishBatchState(res)
    const copy = batchSummary(res)
    player.toast(copy.text, copy.kind)
    // A fully completed batch clears its selection. After cancellation or any failed audio,
    // keep the failed audio rows and the not-yet-processed tail selected for an explicit retry;
    // already saved songs are not submitted again. Rows with saved audio but unavailable lyrics
    // are not audio failures, so they need no retry for the audio.
    if (copy.allOk || (!res.cancelled && !res.failed.length)) dlClear()
    else {
      const failedIds = new Set(res.failed.map((item) => String(item.songId)))
      const remaining = remainingAfterBatch(unique, res.processed ?? (res.ok + res.failed.length), (item) => failedIds.has(String(songIdOf(item))))
      const next = new Set(remaining.map(dlKey))
      dlPick.value = next
      dlPickedItems.value = new Map(Array.from(dlPickedItems.value).filter(([key]) => next.has(key)))
    }
    downloadMsg.value = '下载目录：' + (downloadDir.value || (await api.neDownloadDirGet().catch(() => '')))
  } catch (e) {
    if (unmounted || activeBatchRun !== runId) return
    // Command-level failure: no authoritative count of published files is available. Do not
    // pretend every item succeeded or silently clear the selection; show an honest interrupted state.
    if (batchState.value) { batchState.value.current = ''; batchState.value.interrupted = true }
    player.toast((e as Error).message || '批量下载失败', 'error')
  } finally { if (activeBatchRun === runId) { activeBatchRun = 0; batchBusy.value = false } }
}
function cancelBatch() { void api.neDownloadCancel().catch(() => {}); player.toast('将在当前歌曲结束后停止批量下载', 'info') }
async function loadMoreSearch() {
  const kw = searchQuery.value.trim()
  if (!kw || searchingMore.value || searchCursor.value.done) return
  const id = searchId.value; const offset = searchCursor.value.offset
  searchingMore.value = true; searchMoreError.value = ''
  try {
    const more = await api.neSearch(kw, NE_SEARCH_MORE_PAGE, offset)
    if (id !== searchId.value) return
    const merged = mergeNetEaseSearch(results.value, more)
    results.value = merged.rows; searchLimit.value = merged.rows.length
    searchCursor.value = advanceSearchCursor(offset, NE_SEARCH_MORE_PAGE, more.length, merged.added)
  } catch (e) {
    if (id === searchId.value) searchMoreError.value = (e as Error).message || '加载更多歌曲失败'
  } finally { if (id === searchId.value) searchingMore.value = false }
}
async function refreshDiscover() { await ne.refresh(); const hot = ne.hotSearches; if (!hot.length && isTauri()) { try { ne.hotSearches = await api.neHotSearch() } catch { /* discovery list remains usable */ } } }
function openDownloadDirSettings() { player.toast('可在「设置 → 下载与歌词」中自定义下载目录', 'info') }
async function downloadSong(item: MediaItem) {
  const id = Number(item.nativeId ?? item.id.replace('ne:', ''))
  if (!id || downloadBusy.value) return
  downloadBusy.value = String(id); downloadMsg.value = ''
  try { const saved = await api.neDownload(id, quality.value, item.subtitle + ' - ' + item.title); downloadMsg.value = '音频已保存到：' + saved.path; const copy = singleDownloadOutcome(item.title, saved); player.toast(copy.text, copy.kind) } catch (e) { player.toast((e as Error).message || '下载失败', 'error') } finally { downloadBusy.value = '' }
}
watch(() => ne.activePlaylist?.id, () => { visibleCount.value = 30; pageSize.value = 50 })
watch(visibleCount, (v, old) => { if (old && v < old && pageSize.value > v) pageSize.value = v })
onMounted(async () => {
  await ne.init(); if (account.value) { void loadMine(); void loadLiked() }
  if (isTauri() && !ne.toplists.length && !ne.loading) { try { const top = await api.neToplist(); if (top.length) ne.toplists = top } catch { /* error state already rendered */ } }
  if (isTauri()) {
    api.neDownloadDirGet().then((d) => { downloadDir.value = d }).catch(() => {})
    try {
      const unlisten = await listen<(DownloadProgress & { runId?: number })>('ne-download-progress', (p) => {
        if (!batchBusy.value || !batchState.value || p.runId !== activeBatchRun) return
        batchState.value = applyBatchProgress(batchState.value, p, true)
      })
      // If the view was unmounted while listen() was still resolving, release immediately.
      if (unmounted) unlisten(); else stopDownloadProgress = unlisten
    } catch { /* ignore unavailable progress events; terminal result is authoritative */ }
  }
})
watch(account, async (a, prev) => {
  const prevUid = prev?.uid ?? 0
  const nextUid = a?.uid ?? 0
  const switched = accountChanged(prevUid, nextUid)
  if (switched) {
    // Drop every account-scoped list immediately and invalidate all in-flight requests from the old account.
    mineGate.invalidate(); likedGate.invalidate(); profileGate.invalidate()
    myPlaylists.value = []; recommendedSongs.value = []; likedSongs.value = []; playlistQuery.value = ''; playlistKind.value = 'all'; playlistLimit.value = 36; loadingMine.value = false
    profile.value = null; profileError.value = ''; profileLoading.value = false
    cloudCancel(); cloudSongs.value = []; cloudError.value = ''; cloudDone.value = false; cloudPage.value = 0; cloudResetView()
    dlClear()
  }
  if (a) {
    void loadProfile(a.uid)
    if (switched) {
      await loadMine(); void loadLiked(); if (tab.value === 'cloud') void loadCloud(true)
    }
  }
}, { immediate: true })
async function handleGlobalHeartbeat() { await ensureMyPlaylists(); if (library.neteaseAccount) { await startIntelligence() } else { player.toast('请先登录网易云音乐后再开启心动模式', 'info') } }
onMounted(() => window.addEventListener('wplayer:open-heartbeat', handleGlobalHeartbeat as EventListener))
onBeforeUnmount(() => { unmounted = true; stopDownloadProgress?.(); stopDownloadProgress = null; window.removeEventListener('wplayer:open-heartbeat', handleGlobalHeartbeat as EventListener); cloudCancel() })
</script>

<template>
  <div class="view ne-view">
    <header class="page-head">
      <div>
        <div class="eyebrow mono rose">NETEASE CLOUD MUSIC</div>
        <h1><span class="ne-logo"><Cloud :size="24" /></span> 网易云音乐</h1>
        <p class="muted desc">发现好音乐 · 逐字歌词 · 320k / 无损 / Hi-Res · 由 Rust 原生适配 ncm-api-rs</p>
      </div>
      <div class="row gap-8">
        <div v-if="account" class="account-chip"><img v-if="account.avatarUrl" :src="account.avatarUrl" alt="" referrerpolicy="no-referrer" /><span>{{ account.nickname }}</span><button title="退出登录" @click="loginOut"><LogOut :size="13" /></button></div>
        <button v-else class="btn primary" @click="nav.openLogin('netease')"><LogIn :size="15" /> 扫码 / 手机登录</button>
      </div>
    </header>

    <!-- Search hero -->
    <div class="search-hero glass">
      <div class="search-input"><Search :size="19" /><input v-model="keyword" placeholder="搜索歌曲、歌手、专辑… 例如「晴天 周杰伦」" spellcheck="false" @keydown.enter="onSearchKeydown" /><button v-if="searching" class="btn primary sm" disabled><LoaderCircle :size="14" class="spin" /></button><button v-else-if="tab === 'search' && didSearch" class="btn sm" title="清除当前搜索并回到热搜" @click="resetSearch">清除</button><button v-if="!searching" class="btn primary sm" @click="doSearch">搜索</button></div>
      <div class="hot-row" v-if="ne.hotSearches.length"><Flame :size="13" class="hot-ic" /><button v-for="(h, i) in ne.hotSearches.slice(0, 10)" :key="h" class="hot-chip" @click="hotClick(h)"><span class="hot-idx mono">{{ i + 1 }}</span>{{ h }}</button></div>
    </div>

    <!-- Sub tabs -->
    <div class="subtabs">
      <button class="subtab" :class="{ on: tab === 'discover' }" @click="tab = 'discover'"><Sparkles :size="15" /> 为你推荐</button>
      <button class="subtab" :class="{ on: tab === 'charts' }" @click="tab = 'charts'"><TrendingUp :size="15" /> 官方榜单</button>
      <button v-if="tab === 'playlist' && ne.activePlaylist" class="subtab" :class="{ on: true }" @click="tab = 'playlist'"><Disc3 :size="15" /> {{ ne.activePlaylist.name }}</button>
      <button class="subtab" :class="{ on: tab === 'search' }" @click="resetSearch(); tab = 'search'"><Search :size="15" /> {{ searching ? '正在搜索…' : results.length || didSearch ? '搜索结果' : '热搜排行' }}</button>
      <button class="subtab" :class="{ on: tab === 'account' }" @click="tab = 'account'; if (account) { void loadMine(); void loadLiked() }"><Heart :size="15" /> 我的音乐</button>
      <button class="subtab" :class="{ on: tab === 'cloud' }" @click="tab = 'cloud'; void loadCloud()"><Cloud :size="15" /> 音乐云盘</button>
      <button v-if="tab === 'similar'" class="subtab" :class="{ on: true }" @click="tab = 'similar'"><Music2 :size="15" /> 相似歌曲</button>
      <div class="grow"></div>
<div class="quality"><span class="muted">音质</span><select :value="quality" @change="setQuality(($event.target as HTMLSelectElement).value)"><option v-for="q in qualities" :key="q.v" :value="q.v">{{ q.l }}</option></select></div>
    </div>

    <div v-if="pickedCount" class="batch-picked glass"><CheckSquare :size="15" /><span>已勾选 <b>{{ pickedCount }}</b> 首网易云歌曲</span><div class="grow"></div><button class="btn sm primary" :disabled="batchBusy" @click="openPickedDialog"><Download :size="14" /> 下载已选 {{ pickedCount }} 首</button><button class="btn sm" :disabled="batchBusy" @click="dlClear">清空已选</button></div>
    <div v-if="batchState" class="batch-bar glass">
      <div class="batch-line"><LoaderCircle v-if="batchBusy" :size="15" class="spin" /><CheckCircle2 v-else :size="15" /><span class="batch-text"><template v-if="batchBusy">正在下载 {{ batchState.done }} / {{ batchState.total }}：{{ batchState.current }}</template><template v-else>{{ batchStateLabel(batchState, false) }}</template></span><div class="grow"></div><span v-if="downloadDir" class="muted batch-dir ellipsis" :title="downloadDir">保存至 {{ downloadDir }}</span><button v-if="batchBusy" class="btn sm" @click="cancelBatch">停止</button><button v-else class="icon-btn" title="关闭" @click="batchState = null"><X :size="14" /></button></div>
      <div class="batch-track"><div class="batch-fill" :style="{ width: (batchState.total ? Math.round(batchState.done / batchState.total * 100) : 0) + '%' }"></div></div>
    </div>
    <BatchDownloadPicker v-if="downloadDialog" :key="downloadDialog.label + ':' + downloadDialog.items.length + ':' + Boolean(downloadDialog.preselect)" :items="downloadDialog.items" :label="downloadDialog.label" :preselect="downloadDialog.preselect" :busy="batchBusy" @close="downloadDialog = null" @confirm="confirmBatch" />
    <div v-if="!isTauri()" class="empty"><div class="empty-icon"><Cloud :size="28" /></div><h3>请通过桌面端打开</h3><p>网易云音乐声源由 Rust 后端直接请求官方接口，需要在 WPlayer 桌面应用中使用。</p></div>
    <div v-else-if="ne.loading && !ne.recommended.length && !ne.toplists.length" class="loading-row"><LoaderCircle :size="24" class="spin" /><span>正在连接网易云音乐…</span></div>

    <template v-else>
      <!-- Discover -->
      <template v-if="tab === 'discover'">
        <div v-if="ne.error" class="err-banner glass"><span>{{ ne.error }}</span><button class="btn sm" @click="ne.refresh()"><RefreshCw :size="14" /> 重试</button></div>
        <section v-if="ne.recommended.length" class="block">
          <div class="section-head"><div><div class="eyebrow">FOR YOU</div><h2><Sparkles :size="19" /> 推荐歌单</h2></div><span class="muted sub">根据你的口味实时生成</span></div>
          <div class="card-grid">
            <MediaCard v-for="p in ne.recommended" :key="p.id" :item="{ id: 'ne:pl:' + p.id, source: 'netease', kind: 'audio', title: p.name, subtitle: p.creator, coverUrl: p.coverUrl, durationMs: 0, badges: [p.trackCount + ' 首'], nativeId: String(p.id), artists: [] } as any" @play="openPlaylist(p.id)" @add="openPlaylist(p.id)" />
          </div>
        </section>
        <section v-if="ne.toplists.length" class="block">
          <div class="section-head"><div><div class="eyebrow">CHARTS</div><h2><TrendingUp :size="19" /> 排行榜速览</h2></div><button class="link-btn" @click="tab = 'charts'">查看全部榜单 <ArrowUpRight :size="14" /></button></div>
          <div class="chart-strip">
            <button v-for="(c, i) in ne.toplists.slice(0, 8)" :key="c.id" class="chart-tile glass" @click="openPlaylist(c.id)">
              <div class="chart-cover"><img v-if="c.coverUrl" :src="c.coverUrl" alt="" loading="lazy" referrerpolicy="no-referrer" /><span class="chart-rank mono">0{{ i + 1 }}</span><span class="chart-play"><Play :size="18" fill="currentColor" /></span></div>
              <div class="chart-name ellipsis">{{ c.name }}</div>
              <div class="muted chart-sub ellipsis">{{ c.updateFrequency || c.creator }}</div>
            </button>
          </div>
        </section>
        <div v-if="!ne.recommended.length && !ne.toplists.length && !ne.loading" class="empty"><div class="empty-icon"><Radio :size="28" /></div><h3>暂时没有拿到推荐</h3><p>可能是网络或接口风控导致，点击重试即可。</p><button class="btn primary" @click="ne.refresh()"><RefreshCw :size="15" /> 重新加载</button></div>
      </template>

      <!-- Charts: official cover, update cadence and real top-track previews (when the service returns them). -->
      <template v-else-if="tab === 'charts'">
        <div class="section-head">
          <div><div class="eyebrow">OFFICIAL CHARTS</div><h2><TrendingUp :size="19" /> 官方榜单</h2></div>
          <div class="chart-head-tools"><span class="muted sub">共 {{ ne.toplists.length }} 个榜单 · 榜单以网易云官方更新为准</span><button class="btn sm" :disabled="ne.chartsLoading" @click="ne.refreshCharts()"><RefreshCw :size="13" :class="{ spin: ne.chartsLoading }" /> {{ ne.chartsLoading ? '刷新中…' : '刷新榜单' }}</button></div>
        </div>
        <div v-if="ne.chartsError" class="err-banner glass"><span>{{ ne.chartsError }}<template v-if="ne.toplists.length">；已保留上次加载的榜单。</template></span><button class="btn sm" @click="ne.refreshCharts()"><RefreshCw :size="14" /> 重试</button></div>
        <div v-if="ne.toplists.length" class="chart-grid">
          <button v-for="(c, i) in ne.toplists" :key="c.id" class="chart-card glass" :aria-label="'打开榜单：' + c.name" @click="openPlaylist(c.id)">
            <div class="cc-head">
              <div class="cc-cover"><img v-if="c.coverUrl" :src="c.coverUrl" alt="" loading="lazy" referrerpolicy="no-referrer" /><Disc3 v-else :size="26" /></div>
              <div class="cc-ident">
                <span class="mono cc-index">CHART {{ String(i + 1).padStart(2, '0') }}</span>
                <div class="cc-name ellipsis">{{ c.name }}</div>
                <div class="cc-cadence"><span v-if="c.updateFrequency" class="cc-fresh">{{ c.updateFrequency }}</span><span class="muted">{{ c.trackCount }} 首</span></div>
              </div>
              <span class="cc-go"><ArrowUpRight :size="16" /></span>
            </div>
            <div v-if="c.topTracks?.length" class="cc-preview" aria-label="榜单前三首预览">
              <div v-for="(t, j) in c.topTracks" :key="j" class="cc-track"><span class="mono cc-pos">{{ j + 1 }}</span><span class="cc-song ellipsis">{{ t.name }}</span><span class="cc-artist ellipsis">{{ t.artist || '—' }}</span></div>
            </div>
            <div v-else class="cc-preview cc-empty">官方暂未提供本榜的曲目预览<small>打开榜单查看完整曲目</small></div>
            <div class="cc-foot"><span class="muted"><Play :size="11" fill="currentColor" /> {{ c.playCount ? fmtCount(c.playCount) + ' 次播放' : '查看完整榜单' }}</span><span class="cc-open">查看榜单 <ArrowUpRight :size="13" /></span></div>
          </button>
        </div>
        <div v-else class="empty small"><p>暂时没有榜单数据，请点击刷新重试。</p><button class="btn sm" @click="ne.refreshCharts()"><RefreshCw :size="14" /> 刷新榜单</button></div>
      </template>

      <!-- Playlist detail -->
      <template v-else-if="tab === 'playlist'">
        <template v-if="ne.activePlaylist">
          <div class="pl-hero glass">
            <div class="pl-cover"><img v-if="ne.activePlaylist.coverUrl" :src="ne.activePlaylist.coverUrl" alt="" referrerpolicy="no-referrer" /><Disc3 v-else :size="48" /></div>
            <div class="pl-info">
              <div class="eyebrow">{{ ne.toplists.some((c) => c.id === ne.activePlaylist?.id) ? 'OFFICIAL CHART' : 'PLAYLIST' }} · {{ ne.activePlaylist.updateFrequency || '精选歌单' }}</div>
              <h2>{{ ne.activePlaylist.name }}</h2>
              <div class="pl-creator"><span class="mono">{{ ne.activePlaylist.creator }}</span><span class="sep">·</span><span>{{ ne.activePlaylist.trackCount }} 首</span><span class="sep">·</span><span>播放 {{ fmtCount(ne.activePlaylist.playCount) }}</span></div>
              <p v-if="ne.activePlaylist.description" class="pl-desc muted">{{ ne.activePlaylist.description }}</p>
              <div class="row gap-8">
                                <button class="btn primary" @click="playAll"><Play :size="16" fill="currentColor" /> 播放全部 {{ ne.activeTracks.length }} 首</button>
                <button class="btn" @click="shufflePlay"><ListMusic :size="15" /> 随机播放</button>
                <button class="btn" @click="player.enqueue(ne.activeTracks)">加入播放队列</button>
                <button class="btn" :disabled="batchBusy || ne.tracksLoading" title="先选择歌曲，再批量保存音频与歌词" @click="openBatchDialog(ne.activeTracks, ne.activePlaylist.name)"><LoaderCircle v-if="batchBusy" :size="14" class="spin" /><Download v-else :size="15" /> {{ batchBusy ? '批量下载中…' : '批量下载（含歌词）' }}</button>
                <button class="btn" :disabled="intelligenceLoading" @click="startIntelligence"><LoaderCircle v-if="intelligenceLoading" :size="14" class="spin" /><Sparkles v-else :size="15" /> 心动模式</button>
                <button v-if="ne.activeTracks[0]" class="btn" :disabled="similarLoading" @click="ne.activeTracks[0] && loadSimilar(ne.activeTracks[0])"><Sparkles :size="14" /> 相似歌曲</button>
                <button class="btn ghost" @click="api.openExternal('https://music.163.com/#/playlist?id=' + ne.activePlaylist.id).catch(() => {})">网页查看 ↗</button>
              </div>
            </div>
          </div>
          <div class="glass list-card" style="margin-top:16px">
            <div class="list-bar-inline"><span class="muted selection-note">{{ pickedCount ? '已勾选 ' + pickedCount + ' 首 · 可跨歌单/搜索累积' : '勾选歌曲后可仅下载所选；也可以点击「批量下载」再挑选。' }}</span><div class="grow"></div></div>
            <div v-if="ne.tracksLoading" class="loading-row"><LoaderCircle :size="22" class="spin" /><span>正在载入曲目…</span></div>
            <TrackRow v-for="(t, i) in visibleTracks" v-else :key="t.id + i" :item="t" :index="i" show-index show-cover show-album :download-mode="true" @play="playItem" @add="addItem" />
            <div v-if="!ne.tracksLoading && ne.activeTracks.length > visibleTracks.length" class="load-more-row"><span class="muted">已显示 {{ visibleTracks.length }} / {{ ne.activeTracks.length }} 首</span><button class="btn sm" @click="showMorePlaylist"><ChevronDown :size="14" /> 加载更多 50 首</button></div>
          </div>
        </template>
        <div v-else class="empty"><div class="empty-icon"><Disc3 :size="28" /></div><h3>还没有选择歌单</h3><p>从「为你推荐」或「官方榜单」里挑一张开始吧。</p></div>
      </template>

      <!-- Search results -->
      <template v-else-if="tab === 'search'">
        <!-- No submitted query: this tab is a discovery board, not an empty table. -->
        <template v-if="!didSearch && !searching">
          <div class="section-head"><div><div class="eyebrow">TRENDING SEARCHES</div><h2><Flame :size="19" class="hot-ic" /> 网易云热搜排行</h2></div><button class="btn sm" :disabled="ne.loading" @click="refreshDiscover"><RefreshCw :size="13" :class="{ spin: ne.loading }" /> 刷新热搜</button></div>
          <div v-if="ne.hotSearches.length" class="hot-board glass">
            <button v-for="(word, i) in ne.hotSearches" :key="word" class="hot-rank" @click="hotClick(word)"><span class="hot-pos mono" :class="{ top: i < 3 }">{{ String(i + 1).padStart(2, '0') }}</span><span class="grow hot-word">{{ word }}</span><span class="hot-go">搜索 <ArrowUpRight :size="14" /></span></button>
          </div>
          <div v-else class="empty small"><div class="empty-icon"><Flame :size="28" /></div><h3>暂时没有拿到热搜</h3><p>请刷新重试，或直接在上方输入歌名、歌手开始搜索。</p><button class="btn primary sm" @click="refreshDiscover"><RefreshCw :size="13" /> 刷新热搜</button></div>
        </template>
        <template v-else>
        <div class="section-head"><div><div class="eyebrow">SEARCH RESULTS</div><h2><Search :size="19" /> 「{{ searchQuery }}」的搜索结果</h2></div><span class="muted sub" v-if="!searching && !searchError">{{ results.length }} 首歌曲</span></div>
        <div v-if="searching" class="loading-row"><LoaderCircle :size="22" class="spin" /><span>正在搜索…</span></div>
        <div v-else-if="searchError" class="empty"><div class="empty-icon"><Search :size="28" /></div><h3>没有找到结果</h3><p>{{ searchError }}</p></div>
        <div v-else class="glass list-card">
          <div class="list-bar-inline"><button class="btn primary sm" @click="results.length && player.playQueue(results, 0)"><Play :size="14" fill="currentColor" /> 播放全部 {{ results.length }} 首</button><button class="btn sm" @click="player.enqueue(results)"><ListPlus :size="14" /> 加入队列</button><button class="btn sm" :disabled="batchBusy" @click="openBatchDialog(results, searchQuery)"><Download :size="14" /> 选择歌曲下载</button></div>
          <TrackRow v-for="(t, i) in results" :key="t.id + i" :item="t" :index="i" show-index show-cover show-album @play="t => playFromList(results, t)" @add="addItem" />
          <div class="similar-entry"><button class="btn sm" :disabled="!results.length || similarLoading" @click="results[0] && loadSimilar(results[0])"><Sparkles :size="13" /> 与「{{ results[0]?.title ?? '' }}」相似歌曲</button></div>
          <div v-if="searchMoreError" class="search-more-error glass"><span>{{ searchMoreError }}</span><button class="btn sm" :disabled="searchingMore" @click="loadMoreSearch"><RefreshCw :size="13" /> 重试加载更多</button></div>
          <div v-else-if="!searchCursor.done" class="load-more-row"><span class="muted">已显示 {{ results.length }} 首</span><button class="btn sm" :disabled="searchingMore" @click="loadMoreSearch"><LoaderCircle v-if="searchingMore" :size="14" class="spin" /><ChevronDown v-else :size="14" /> 加载更多结果</button></div>
          <div v-else class="load-more-row"><span class="muted">已加载全部 {{ results.length }} 首可返回结果</span></div>
        </div>
        </template>
      </template>

      <!-- Similar songs (from a song seed or the search results) -->
      <template v-else-if="tab === 'similar'">
        <div class="section-head"><div><div class="eyebrow">SIMILAR DISCOVERY</div><h2><Music2 :size="19" /> 和「{{ similarFor }}」相似</h2></div><button v-if="searchSeedSong" class="btn sm" :disabled="similarLoading" @click="loadSimilar(searchSeedSong)"><Sparkles :size="13" /> 换用当前歌曲</button></div>
        <div v-if="similarLoading" class="loading-row"><LoaderCircle :size="22" class="spin" /><span>正在发现相似歌曲…</span></div>
        <template v-else-if="similarSongs.length">
          <div class="glass list-card"><div class="list-bar-inline"><button class="btn primary sm" @click="player.playQueue(similarSongs, 0)"><Play :size="14" fill="currentColor" /> 播放全部 {{ similarSongs.length }} 首</button><button class="btn sm" @click="player.enqueue(similarSongs)"><ListPlus :size="14" /> 加入队列</button><button class="btn sm" @click="openBatchDialog(similarSongs, similarFor)"><Download :size="14" /> 选择歌曲下载</button></div>
          <TrackRow v-for="(t, i) in similarSongs" :key="t.id" :item="t" :index="i" show-index show-cover show-album :download-mode="true" @play="t => playFromList(similarSongs, t)" @add="addItem" /></div>
        </template>
        <div v-else class="empty small"><div class="empty-icon"><Music2 :size="28" /></div><h3>听听相似的旋律</h3><p>先在网易云搜索结果中打开一首歌，再点击「相似歌曲」；也可以选择当前正在播放的歌曲作种子。</p><button v-if="searchSeedSong" class="btn primary sm" :disabled="similarLoading" @click="loadSimilar(searchSeedSong)"><Sparkles :size="13" /> 发现当前歌曲的相似曲目</button></div>
      </template>

      <!-- Cloud drive: progressive loading, filters/sorting over what has been fetched, explicit completeness. -->
      <template v-else-if="tab === 'cloud'">
        <div class="section-head">
          <div><div class="eyebrow">CLOUD DRIVE</div><h2><Cloud :size="19" /> 音乐云盘</h2></div>
          <div class="row gap-8"><span class="muted sub">{{ cloudLoading ? (cloudSongs.length ? '已载入 ' + cloudSongs.length + ' 首 · 后台加载中…' : '正在加载…') : cloudDone ? '已载入全部 ' + cloudSongs.length + ' 首' : cloudSongs.length ? '已载入 ' + cloudSongs.length + ' 首（尚未加载完）' : '尚未载入' }}</span><button class="btn sm" :disabled="cloudLoading" @click="loadCloud(true)"><RefreshCw :size="13" :class="{ spin: cloudLoading }" /> 刷新</button></div>
        </div>
        <div v-if="!account" class="empty"><div class="empty-icon"><Cloud :size="28" /></div><h3>登录后查看你的音乐云盘</h3><p>云盘歌曲由网易云账号同步，登录后即可查看。</p><button class="btn primary" @click="nav.openLogin('netease')"><LogIn :size="15" /> 登录网易云</button></div>
        <div v-else-if="cloudLoading && !cloudSongs.length" class="loading-row"><LoaderCircle :size="22" class="spin" /><span>正在读取云盘第一页…</span></div>
        <template v-else-if="cloudSongs.length">
          <div v-if="cloudError" class="err-banner glass"><span>{{ cloudError }}<template v-if="cloudPartial"> 已保留已读取的歌曲，可重试续传。</template></span><button class="btn sm" @click="retryCloud"><RefreshCw :size="14" /> {{ cloudPartial ? '重试续传' : '重试' }}</button></div>
          <div class="cloud-summary glass">
            <div class="cloud-stat"><b>{{ cloudStatsView.count }}</b><span>已读取歌曲</span></div>
            <div class="cloud-stat"><b>{{ formatCloudSize(cloudStatsView.totalBytes) }}</b><span>已读取总大小</span></div>
            <div class="cloud-stat"><b>{{ cloudStatsView.latestAdded ? formatCloudAdded(cloudStatsView.latestAdded) : '—' }}</b><span>最近添加日期</span></div>
            <div class="cloud-stat"><b>{{ cloudStatsView.sq }} <small>/ {{ cloudStatsView.vip }} / {{ cloudStatsView.mv }}</small></b><span>SQ / VIP / MV 标记</span></div>
            <div class="grow"></div>
            <button v-if="cloudLoading && cloudPartial" class="btn sm" @click="cloudCancel"><X :size="13" /> 暂停加载</button>
            <button v-else-if="cloudPartial" class="btn sm primary" @click="loadMoreCloud"><RefreshCw :size="13" /> 继续加载</button>
          </div>
          <div class="cloud-tools glass">
            <div class="pl-filter cloud-search"><Search :size="15" /><input v-model="cloudQuery" placeholder="搜索已载入的云盘歌曲、歌手、专辑…" aria-label="搜索已载入的云盘歌曲" spellcheck="false" /><button v-if="cloudQuery" title="清除云盘搜索" @click="cloudQuery = ''"><X :size="14" /></button></div>
            <div class="pl-seg" aria-label="按音质和标识筛选"><button :class="{ on: cloudFilter === 'all' }" @click="cloudFilter = 'all'">全部 {{ cloudCounts.all }}</button><button :class="{ on: cloudFilter === 'sq' }" @click="cloudFilter = 'sq'">SQ {{ cloudCounts.sq }}</button><button :class="{ on: cloudFilter === 'vip' }" @click="cloudFilter = 'vip'">VIP {{ cloudCounts.vip }}</button><button :class="{ on: cloudFilter === 'mv' }" @click="cloudFilter = 'mv'">MV {{ cloudCounts.mv }}</button></div>
            <label class="cloud-sort"><span class="muted">排序</span><select v-model="cloudSort" aria-label="云盘排序"><option v-for="s in CLOUD_SORT_OPTIONS" :key="s.value" :value="s.value">{{ s.label }}</option></select></label>
          </div>
          <div v-if="cloudFiltering && !cloudPartial" class="cloud-note muted">当前搜索与筛选只覆盖已载入的 {{ cloudSongs.length }} 首；刷新会重置筛选并从头扫描。</div>
          <div v-if="cloudPartial" class="cloud-note cloud-pending"><LoaderCircle v-if="cloudLoading" :size="13" class="spin" /><Cloud v-else :size="13" /><span v-if="cloudLoading">仍在读取后续页，当前搜索结果和总数可能继续增加。</span><span v-else>扫描已暂停，后续页尚未读取；当前列表不代表云盘全集。</span></div>
          <div class="cloud-actions">
            <button class="btn primary sm" :disabled="!cloudActionCount" @click="cloudPlayAll"><Play :size="14" fill="currentColor" /> {{ cloudFiltering ? '播放筛选结果' : cloudPartial ? '播放已载入' : '播放全部' }} {{ cloudActionCount }} 首</button>
            <button class="btn sm" :disabled="!cloudActionCount" @click="cloudEnqueueShown"><ListPlus :size="14" /> {{ cloudFiltering ? '筛选结果加入队列' : cloudPartial ? '已载入歌曲加入队列' : '全部加入队列' }}</button>
            <button class="btn sm" :disabled="batchBusy || !cloudActionCount" @click="cloudDownloadShown"><Download :size="14" /> {{ cloudFiltering ? '下载筛选结果' : cloudPartial ? '下载已载入歌曲' : '选择歌曲下载' }}</button>
            <span v-if="cloudActionsScoped" class="muted cloud-match">{{ cloudFiltering ? '匹配 ' + cloudFiltered.length + ' 首' : '已载入 ' + cloudSongs.length + ' 首' }}<template v-if="cloudPartial">（云盘尚未扫描完）</template></span>
          </div>
          <div v-if="cloudShown.length" class="glass list-card">
            <div v-for="(c, i) in cloudShown" :key="c.songId" class="cloud-row-wrap">
              <TrackRow :item="c.item" :index="i" :download-mode="true" show-index show-cover show-album @play="t => playFromList(cloudShown.map(x => x.item), t)" @add="addItem" />
              <div class="cloud-meta" :title="'云盘文件：' + c.fileName + ' · 添加日期：' + formatCloudAdded(c.addedAt ?? 0)"><span v-if="c.item.badges?.includes('SQ')" class="cloud-badge">SQ</span><span class="mono">{{ formatCloudSize(c.fileSize) }}</span><span v-if="cloudSort === 'recent' || cloudSort === 'oldest'" class="mono">{{ formatCloudAdded(c.addedAt ?? 0) }}</span></div>
            </div>
            <div v-if="cloudFiltered.length > cloudVisible" class="load-more-row"><span class="muted">已显示 {{ cloudShown.length }} / {{ cloudFiltered.length }} 首</span><button class="btn sm" @click="cloudVisible += 50"><ChevronDown :size="14" /> 显示更多 50 首</button></div>
          </div>
          <div v-else-if="cloudFiltering" class="empty small"><div class="empty-icon"><Search :size="26" /></div><p>已载入的云盘歌曲中没有匹配项。</p><button class="btn sm" @click="cloudQuery = ''; cloudFilter = 'all'"><X :size="14" /> 清除搜索和筛选</button></div>
          <div v-if="cloudPartial" class="cloud-more"><button class="btn" :disabled="cloudLoading" @click="loadMoreCloud"><LoaderCircle v-if="cloudLoading" :size="15" class="spin" /><Cloud v-else :size="15" /> {{ cloudLoading ? '正在读取后续页…' : '继续读取全部云盘' }}</button></div>
        </template>
        <div v-else-if="cloudError" class="err-banner glass"><span>{{ cloudError }}</span><button class="btn sm" @click="retryCloud"><RefreshCw :size="14" /> 重试</button></div>
        <div v-else class="empty small"><div class="empty-icon"><Cloud :size="28" /></div><p>云盘中还没有歌曲，上传到网易云音乐云盘后点「刷新」即可看到。</p><button class="btn sm" @click="loadCloud(true)"><RefreshCw :size="14" /> 刷新</button></div>
      </template>

      <!-- Account -->
      <template v-else>
        <div v-if="!account" class="empty"><div class="empty-icon"><Heart :size="28" /></div><h3>登录后解锁你的网易云</h3><p>同步你的歌单、我喜欢的音乐、每日推荐与云盘，享受更高音质。</p><button class="btn primary" @click="nav.openLogin('netease')"><LogIn :size="15" /> 扫码 / 手机登录</button></div>
        <template v-else>
          <div class="account-hero glass">
            <img class="acc-avatar" v-if="account.avatarUrl" :src="account.avatarUrl" alt="" referrerpolicy="no-referrer" />
            <div class="acc-main">
              <div class="eyebrow">NETEASE ACCOUNT</div>
              <h2>{{ account.nickname }} <span v-if="profile && profile.level > 0" class="acc-level" title="网易云音乐等级">Lv.{{ profile.level }}</span></h2>
              <div class="muted">UID {{ account.uid }} · {{ account.vipType > 0 ? '黑胶会员' : '普通用户' }}<template v-if="profile && profile.createdDays > 0"> · 已注册 {{ profile.createdDays }} 天</template></div>
              <p v-if="profile && profile.signature" class="acc-signature" :title="profile.signature">{{ profile.signature }}</p>
            </div>
            <div class="acc-profile" aria-label="网易云账号公开资料">
              <template v-if="profile">
                <div class="acc-stat"><b>{{ fmtCount(profile.fans) }}</b><span>粉丝</span></div>
                <div class="acc-stat"><b>{{ fmtCount(profile.follows) }}</b><span>关注</span></div>
                <div class="acc-stat"><b>{{ fmtCount(profile.playlists) }}</b><span>歌单</span></div>
                <div class="acc-stat" title="网易云账号累计听歌数（服务端公开统计，不是本地播放次数）"><b>{{ fmtCount(profile.listenedSongs) }}</b><span>累计听歌</span></div>
              </template>
              <button v-else-if="profileError" class="btn sm" @click="loadProfile(account.uid)">资料暂不可用 · 重试</button>
              <span v-else-if="profileLoading" class="muted acc-loading"><LoaderCircle :size="14" class="spin" /> 正在读取账号资料…</span>
            </div>
          </div>
          <div v-if="downloadMsg" class="muted small" style="margin:8px 4px">{{ downloadMsg }}</div>
          <section v-if="recommendedSongs.length" class="block">
            <div class="section-head"><div><div class="eyebrow">DAILY MIX</div><h2><Sparkles :size="19" /> 每日推荐歌曲</h2></div><div class="row gap-8"><button class="btn sm primary" @click="player.playQueue(recommendedSongs, 0)"><Play :size="13" fill="currentColor" /> 播放全部</button><button class="btn sm" :disabled="batchBusy" @click="openBatchDialog(recommendedSongs, '每日推荐')"><Download :size="13" /> 选择歌曲下载</button></div></div>
            <div class="glass list-card"><TrackRow v-for="(t, i) in visibleRecommended" :key="t.id" :item="t" :index="i" show-cover :download-mode="true" @play="t => playFromList(recommendedSongs, t)" @add="addItem" /><div v-if="recommendedSongs.length > visibleRecommended.length" class="load-more-row"><button class="btn sm" @click="visibleCount += 50"><ChevronDown :size="14" /> 显示更多</button></div></div>
          </section>
          <section v-if="likedSongs.length" class="block">
            <div class="section-head"><div><div class="eyebrow">LIKED SONGS</div><h2><Heart :size="19" /> 我喜欢的音乐</h2></div><div class="row gap-8"><button class="btn sm primary" @click="player.playQueue(likedSongs, 0)"><Play :size="13" fill="currentColor" /> 播放全部 {{ likedSongs.length }} 首</button><button class="btn sm" :disabled="batchBusy" @click="openBatchDialog(likedSongs, '我喜欢的音乐')"><Download :size="13" /> 选择歌曲下载</button></div></div>
            <div class="glass list-card"><TrackRow v-for="(t, i) in visibleLiked" :key="t.id + i" :item="t" :index="i" show-cover :download-mode="true" @play="t => playFromList(likedSongs, t)" @add="addItem" /><div v-if="likedSongs.length > visibleLiked.length" class="load-more-row"><span class="muted">已显示 {{ visibleLiked.length }} / {{ likedSongs.length }} 首</span><button class="btn sm" @click="showMoreLiked"><ChevronDown :size="14" /> 加载更多 50 首</button></div></div>
          </section>
          <section class="block">
            <div class="section-head"><div><div class="eyebrow">MY PLAYLISTS</div><h2><ListMusic :size="19" /> 我的歌单</h2></div><span class="muted sub">已获取 {{ myPlaylists.length }} 个</span></div>
            <div class="playlist-tools glass">
              <div class="pl-filter"><Search :size="15" /><input v-model="playlistQuery" placeholder="搜索我的歌单…" spellcheck="false" /><button v-if="playlistQuery" title="清除歌单筛选" @click="playlistQuery = ''"><X :size="14" /></button></div>
              <div class="pl-seg"><button :class="{ on: playlistKind === 'all' }" @click="playlistKind = 'all'">全部 {{ myPlaylists.length }}</button><button :class="{ on: playlistKind === 'created' }" @click="playlistKind = 'created'">创建的歌单</button><button :class="{ on: playlistKind === 'collected' }" @click="playlistKind = 'collected'">收藏的歌单</button></div>
              <span class="muted pl-result">匹配 {{ filteredMyPlaylists.length }} 个</span>
              <button class="btn sm" title="重新同步我的歌单" :disabled="loadingMine" @click="loadMine"><RefreshCw :size="13" :class="{ spin: loadingMine }" /> 同步</button>
            </div>
            <div v-if="loadingMine && !myPlaylists.length" class="loading-row"><LoaderCircle :size="22" class="spin" /><span>正在同步我的歌单…</span></div>
            <template v-else-if="shownMyPlaylists.length">
              <div class="card-grid">
                <div v-for="p in shownMyPlaylists" :key="p.id" class="my-pl-item">
                  <MediaCard :item="{ id: 'ne:pl:' + p.id, source: 'netease', kind: 'audio', title: p.name, subtitle: p.creator, coverUrl: p.coverUrl, durationMs: 0, badges: [p.trackCount + ' 首'], nativeId: String(p.id), artists: [] } as any" @play="openOwnedPlaylist(p.id)" @add="openOwnedPlaylist(p.id)" />
                  <span v-if="playlistIsLiked(p)" class="pl-owned">我喜欢的音乐</span>
                  <span v-else-if="playlistOwned(p)" class="pl-owned own">我创建的</span>
                  <span v-else class="pl-owned">收藏的歌单</span>
                </div>
              </div>
              <div v-if="filteredMyPlaylists.length > shownMyPlaylists.length" class="load-more-row"><span class="muted">已显示 {{ shownMyPlaylists.length }} / {{ filteredMyPlaylists.length }} 个</span><button class="btn sm" @click="playlistLimit += 36"><ChevronDown :size="14" /> 加载更多歌单</button></div>
            </template>
            <div v-else class="empty small"><div class="empty-icon"><ListMusic :size="28" /></div><p>{{ myPlaylists.length ? '没有符合条件的歌单，试试其他关键词或筛选。' : '暂未获取到歌单。点「同步」重试，或检查网易云登录状态。' }}</p><button v-if="!myPlaylists.length && !loadingMine" class="btn sm" @click="loadMine"><RefreshCw :size="13" /> 重新同步</button></div>
          </section>
        </template>
      </template>
    </template>

  </div>
</template>

<style scoped>
.ne-view { height: 100%; overflow-y: auto; padding: 10px 30px 40px 18px; }
.page-head { display: flex; align-items: flex-end; justify-content: space-between; gap: 16px; margin: 6px 4px 16px; flex-wrap: wrap; }
.eyebrow { font-family: var(--font-mono); font-size: 10.5px; letter-spacing: 0.22em; color: var(--accent-a); margin-bottom: 6px; }
.eyebrow.rose { color: #ff6f8f; }
.page-head h1 { margin: 0; font-size: 32px; font-weight: 760; letter-spacing: -0.025em; display: flex; align-items: center; gap: 12px; }
.ne-logo { width: 46px; height: 46px; border-radius: 15px; display: grid; place-items: center; color: #fff; background: linear-gradient(140deg, #ff4d6d, #c41e4a); box-shadow: 0 10px 28px -8px rgba(255,77,109,0.65); }
.desc { margin: 8px 0 0; font-size: 13px; }
.account-chip { display: inline-flex; align-items: center; gap: 8px; height: 38px; padding: 0 6px 0 6px; border-radius: 99px; background: var(--glass-2); border: 1px solid var(--glass-stroke); font-size: 13px; font-weight: 600; }
.account-chip img { width: 28px; height: 28px; border-radius: 50%; object-fit: cover; }
.account-chip button { width: 26px; height: 26px; border-radius: 50%; display: grid; place-items: center; color: var(--text-low); }
.account-chip button:hover { background: var(--glass-2); color: #ff8a9c; }
.search-hero { padding: 16px 18px; border-radius: 24px; margin-bottom: 14px; }
.search-input { display: flex; align-items: center; gap: 12px; color: var(--text-low); }
.search-input input { flex: 1; min-width: 0; height: 44px; background: transparent; border: none; outline: none; font-size: 16px; font-weight: 500; color: var(--text-hi); user-select: text; }
.search-input input::placeholder { color: var(--text-low); }
.hot-row { display: flex; align-items: center; gap: 6px; margin-top: 12px; flex-wrap: wrap; }
.hot-ic { color: #ff8a5c; margin-right: 2px; }
.hot-chip { display: inline-flex; align-items: center; gap: 5px; height: 28px; padding: 0 11px; border-radius: 99px; font-size: 12.5px; color: var(--text-mid); background: var(--glass-1); border: 1px solid transparent; transition: all var(--dur-fast); }
.hot-chip:hover { color: var(--text-hi); background: var(--glass-2); border-color: var(--glass-stroke); }
.hot-idx { font-size: 10.5px; color: #ff8a5c; font-weight: 700; }
.subtabs { display: flex; align-items: center; gap: 4px; margin-bottom: 14px; flex-wrap: wrap; }
.subtab { display: inline-flex; align-items: center; gap: 6px; height: 36px; padding: 0 14px; border-radius: 99px; font-size: 13px; font-weight: 600; color: var(--text-low); transition: all var(--dur-fast); max-width: 240px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.subtab:hover { color: var(--text-hi); background: var(--glass-1); }
.subtab.on { color: #fff; background: linear-gradient(110deg, #ff4d6d, #b3266b); box-shadow: 0 8px 22px -8px rgba(255,77,109,0.6); }
.subtab:disabled { opacity: 0.4; }
.quality { display: flex; align-items: center; gap: 8px; font-size: 12px; height: 34px; padding: 0 12px; border-radius: 99px; background: var(--glass-1); border: 1px solid var(--glass-stroke); }
.quality select { background: transparent; border: none; outline: none; color: var(--text-hi); font-size: 12.5px; font-weight: 600; cursor: pointer; }
.quality select option { background: #10162e; }
.loading-row { display: flex; align-items: center; justify-content: center; gap: 10px; padding: 40px; color: var(--text-low); font-size: 13px; }
.err-banner { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 12px 16px; border-radius: 16px; color: #ffb4c0; font-size: 13px; margin-bottom: 12px; }
.block { margin-top: 6px; }
.eyebrow { margin-bottom: 4px; }
.section-head .sub { font-size: 12.5px; }
.link-btn { display: inline-flex; align-items: center; gap: 5px; font-size: 12.5px; font-weight: 600; color: var(--text-mid); padding: 6px 12px; border-radius: 99px; }
.link-btn:hover { background: var(--glass-2); color: var(--text-hi); }
.card-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(168px, 1fr)); gap: 20px 18px; }
.chart-strip { display: grid; grid-template-columns: repeat(4, 1fr); gap: 16px; }
.chart-tile { padding: 10px; border-radius: 20px; text-align: left; transition: transform var(--dur-med) var(--ease-out), background var(--dur-fast); }
.chart-tile:hover { transform: translateY(-4px); background: var(--glass-2); }
.chart-cover { position: relative; aspect-ratio: 1; border-radius: 14px; overflow: hidden; background: linear-gradient(140deg, #3a1630, #141026); }
.chart-cover img { width: 100%; height: 100%; object-fit: cover; }
.chart-rank { position: absolute; left: 10px; top: 8px; font-size: 22px; font-weight: 700; color: #fff; text-shadow: 0 2px 12px rgba(0,0,0,0.7); }
.chart-play { position: absolute; right: 10px; bottom: 10px; width: 38px; height: 38px; border-radius: 50%; display: grid; place-items: center; color: #050a14; background: linear-gradient(135deg, #ff6b8a, #ff9d6b); opacity: 0; transform: translateY(6px); transition: all 0.3s var(--ease-spring); }
.chart-tile:hover .chart-play { opacity: 1; transform: none; }
.chart-name { margin-top: 10px; font-size: 14px; font-weight: 650; }
.chart-sub { font-size: 12px; margin-top: 2px; }
.chart-head-tools { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
.chart-head-tools .spin { animation: spin 1s linear infinite; }
.chart-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(292px, 1fr)); gap: 14px; align-items: stretch; }
.chart-card { display: flex; flex-direction: column; min-width: 0; padding: 16px 16px 12px; border-radius: 22px; text-align: left; color: var(--text-hi); border: 1px solid var(--glass-stroke); transition: transform var(--dur-fast), border-color var(--dur-fast), background var(--dur-fast); }
.chart-card:hover { transform: translateY(-2px); border-color: color-mix(in srgb, var(--accent-a) 36%, var(--glass-stroke)); background: var(--glass-2); }
.chart-card:focus-visible { outline: 2px solid var(--accent-a); outline-offset: 2px; }
.cc-head { display: flex; align-items: center; gap: 12px; min-width: 0; }
.cc-cover { width: 66px; height: 66px; flex: 0 0 66px; border-radius: 15px; overflow: hidden; display: grid; place-items: center; background: linear-gradient(140deg, #3a1630, #141026); box-shadow: 0 8px 18px -10px rgba(0,0,0,.65); }
.cc-cover img { width: 100%; height: 100%; object-fit: cover; }
.cc-ident { flex: 1; min-width: 0; }
.cc-index { display: block; font-size: 9.5px; letter-spacing: .09em; color: var(--text-low); margin-bottom: 4px; }
.cc-name { font-size: 15.5px; font-weight: 700; color: var(--text-hi); }
.cc-cadence { display: flex; align-items: center; flex-wrap: wrap; gap: 4px 8px; font-size: 11px; margin-top: 5px; }
.cc-fresh { color: var(--accent-a); }
.cc-go { display: grid; place-items: center; flex: 0 0 26px; height: 26px; border-radius: 9px; color: var(--text-low); background: var(--glass-1); }
.chart-card:hover .cc-go { color: var(--text-hi); background: color-mix(in srgb, var(--accent-a) 16%, transparent); }
.cc-preview { display: flex; flex-direction: column; gap: 2px; flex: 1; min-height: 92px; margin-top: 13px; padding: 7px 0 6px; border-top: 1px solid var(--glass-stroke); }
.cc-track { display: flex; align-items: center; gap: 8px; height: 26px; min-width: 0; font-size: 12px; }
.cc-pos { width: 13px; flex: 0 0 13px; color: var(--accent-a); font-size: 11px; }
.cc-song { flex: 1 1 52%; min-width: 0; color: var(--text-hi); font-weight: 560; }
.cc-artist { flex: 0 1 42%; max-width: 42%; min-width: 0; color: var(--text-low); font-size: 11px; text-align: right; }
.cc-empty { align-items: flex-start; justify-content: center; gap: 5px; padding-left: 3px; font-size: 12px; color: var(--text-low); }
.cc-empty small { font-size: 11px; color: var(--text-low); opacity: .82; }
.cc-foot { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding-top: 8px; font-size: 11px; border-top: 1px solid var(--glass-stroke); }
.cc-foot > span { display: inline-flex; align-items: center; gap: 4px; min-width: 0; }
.cc-foot .cc-open { color: var(--text-mid); white-space: nowrap; }
.chart-list { display: flex; flex-direction: column; gap: 8px; }
.chart-row { display: flex; align-items: center; gap: 14px; padding: 10px 16px; border-radius: 18px; transition: background var(--dur-fast), transform var(--dur-fast); }
.chart-row:hover { background: var(--glass-2); transform: translateX(3px); }
.cr-idx { width: 28px; font-size: 13px; color: var(--text-low); font-weight: 600; }
.cr-cover { width: 54px; height: 54px; border-radius: 12px; overflow: hidden; display: grid; place-items: center; background: linear-gradient(140deg, #3a1630, #141026); color: rgba(255,255,255,0.7); flex-shrink: 0; }
.cr-cover img { width: 100%; height: 100%; object-fit: cover; }
.cr-name { font-size: 14.5px; font-weight: 650; color: var(--text-hi); }
.cr-desc { font-size: 12px; margin-top: 3px; }
.cr-meta { display: flex; flex-direction: column; align-items: flex-end; gap: 3px; font-size: 12px; min-width: 76px; }
.cr-meta span { display: inline-flex; align-items: center; gap: 4px; }
.cr-go { color: var(--text-low); display: grid; place-items: center; width: 30px; height: 30px; }
.pl-hero { display: flex; gap: 24px; padding: 24px; border-radius: 28px; align-items: center; }
.pl-cover { width: 200px; height: 200px; border-radius: 22px; overflow: hidden; flex-shrink: 0; display: grid; place-items: center; background: linear-gradient(140deg, #ff4d6d, #5a1a4a); color: rgba(255,255,255,0.8); box-shadow: 0 24px 50px -16px rgba(0,0,0,0.65); }
.pl-cover img { width: 100%; height: 100%; object-fit: cover; }
.pl-info { min-width: 0; flex: 1; }
.pl-info h2 { margin: 0 0 8px; font-size: clamp(22px, 2.4vw, 32px); font-weight: 760; letter-spacing: -0.02em; }
.pl-creator { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; font-size: 13px; color: var(--text-mid); margin-bottom: 10px; }
.pl-creator .sep { opacity: 0.4; }
.pl-desc { font-size: 12.5px; line-height: 1.7; margin: 0 0 14px; max-height: 64px; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 3; -webkit-box-orient: vertical; }
.list-card { border-radius: 24px; padding: 8px 6px 10px; }
.list-bar-inline { display: flex; gap: 8px; padding: 10px 12px 8px; }
.account-hero { display: flex; align-items: center; gap: 18px; padding: 22px 24px; border-radius: 26px; }
.acc-avatar { width: 76px; height: 76px; border-radius: 50%; object-fit: cover; border: 2px solid var(--glass-stroke-strong); }
.account-hero h2 { margin: 0 0 4px; font-size: 24px; font-weight: 750; }
.account-hero { flex-wrap: wrap; }
.acc-main { min-width: 180px; flex: 1 1 240px; }
.acc-level { display: inline-block; padding: 2px 8px; margin-left: 5px; border-radius: 99px; font-size: 11px; font-weight: 700; vertical-align: middle; color: var(--accent-a); background: color-mix(in srgb, var(--accent-a) 12%, transparent); border: 1px solid color-mix(in srgb, var(--accent-a) 22%, transparent); }
.acc-signature { margin: 8px 0 0; font-size: 12.5px; line-height: 1.65; color: var(--text-mid); max-width: 600px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.acc-profile { display: flex; align-items: center; justify-content: flex-end; flex: 1 1 320px; gap: 10px; min-height: 48px; }
.acc-stat { display: flex; flex-direction: column; align-items: center; gap: 3px; min-width: 68px; padding: 9px 12px; border-radius: 16px; background: var(--glass-1); border: 1px solid var(--glass-stroke); }
.acc-stat b { font-size: 17px; line-height: 1.15; font-weight: 760; color: var(--text-hi); font-variant-numeric: tabular-nums; }
.acc-stat span { font-size: 11px; color: var(--text-low); white-space: nowrap; }
.acc-loading { display: inline-flex; align-items: center; gap: 7px; font-size: 12px; }
@media (max-width: 1220px) { .acc-profile { justify-content: flex-start; } }
.empty.small { padding: 30px 12px; font-size: 13px; }
.cm-backdrop { position: fixed; inset: 0; z-index: 140; background: rgba(3,5,12,0.45); backdrop-filter: blur(4px); display: flex; justify-content: flex-end; }
.cm-drawer { width: min(460px, 92vw); height: 100%; display: flex; flex-direction: column; border-left: 1px solid var(--glass-stroke); border-radius: 28px 0 0 28px; box-shadow: var(--shadow-deep); }
.cm-head { display: flex; align-items: flex-start; gap: 12px; padding: 22px 20px 14px 24px; border-bottom: 1px solid var(--glass-stroke); }
.cm-head h3 { margin: 2px 0; font-size: 18px; font-weight: 700; }
.cm-body { flex: 1; overflow-y: auto; padding: 12px 14px 24px; display: flex; flex-direction: column; gap: 4px; }
.cm-item { display: flex; gap: 12px; padding: 12px 10px; border-radius: 14px; }
.cm-item:hover { background: var(--glass-1); }
.cm-item img, .cm-ava { width: 36px; height: 36px; border-radius: 50%; object-fit: cover; flex-shrink: 0; display: grid; place-items: center; background: var(--glass-2); color: var(--accent-a); }
.cm-user { font-size: 12.5px; color: var(--accent-a); font-weight: 600; display: flex; align-items: baseline; gap: 6px; flex-wrap: wrap; }
.cm-time { font-size: 11px; font-weight: 400; }
.cm-text { margin-top: 4px; font-size: 13.5px; line-height: 1.65; color: var(--text-hi); user-select: text; white-space: pre-wrap; word-break: break-word; }
.cm-likes { display: flex; align-items: center; gap: 4px; font-size: 11.5px; margin-top: 6px; }
.drawer-enter-active, .drawer-leave-active { transition: opacity 0.28s; }
.drawer-enter-active .cm-drawer, .drawer-leave-active .cm-drawer { transition: transform 0.34s var(--ease-out); }
.drawer-enter-from, .drawer-leave-to { opacity: 0; }
.drawer-enter-from .cm-drawer, .drawer-leave-to .cm-drawer { transform: translateX(60px); }
@media (max-width: 1200px) { .chart-strip { grid-template-columns: repeat(2, 1fr); } }
.load-more-row { display: flex; align-items: center; justify-content: center; gap: 12px; padding: 14px 10px; font-size: 12px; }
.search-more-error { display: flex; align-items: center; justify-content: space-between; gap: 10px; flex-wrap: wrap; margin: 10px auto 4px; padding: 10px 14px; border-radius: 14px; font-size: 12.5px; color: #ffb3c0; }
.batch-bar { position: sticky; top: 0; z-index: 20; padding: 10px 14px; border-radius: 16px; margin-bottom: 12px; }
.batch-picked { position: sticky; top: 0; z-index: 22; display: flex; align-items: center; gap: 9px; padding: 9px 12px 9px 16px; margin-bottom: 10px; border-radius: 16px; border: 1px solid color-mix(in srgb, var(--accent-a) 30%, transparent); background: color-mix(in srgb, var(--accent-a) 10%, rgba(9, 14, 28, 0.92)); color: var(--text-hi); font-size: 12.5px; box-shadow: var(--shadow-soft); }
.batch-line { display: flex; align-items: center; gap: 8px; font-size: 12.5px; color: var(--text-hi); }
.batch-text { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.batch-dir { max-width: 260px; font-size: 11px; }
.batch-track { height: 4px; border-radius: 99px; background: var(--glass-2); margin-top: 8px; overflow: hidden; }
.batch-fill { height: 100%; border-radius: 99px; background: linear-gradient(90deg, #ff4d6d, #ffb36b); transition: width 0.3s ease; }
.art-shade { display: none; }
.ne-view .card-grid { grid-template-columns: repeat(auto-fill, minmax(176px, 1fr)); gap: 22px 18px; }
.ne-view .list-card { overflow: visible; }
.ne-view .list-card .trow { content-visibility: auto; contain-intrinsic-size: auto 60px; }
.list-card { max-height: none; }
.playlist-bulk { display: flex; flex-wrap: wrap; gap: 8px; }
.selection-note { font-size: 12px; padding-left: 4px; }
.hot-board { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px 14px; padding: 14px; border-radius: 24px; }
.hot-rank { display: flex; align-items: center; gap: 12px; min-width: 0; padding: 11px 14px; border-radius: 14px; text-align: left; color: var(--text-mid); transition: background var(--dur-fast), color var(--dur-fast); }
.hot-rank:hover { background: var(--glass-2); color: var(--text-hi); }
.hot-pos { width: 26px; flex-shrink: 0; font-size: 12px; font-weight: 650; color: var(--text-low); }
.hot-pos.top { color: var(--accent-c); }
.hot-word { min-width: 0; font-size: 14px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.hot-go { display: inline-flex; align-items: center; gap: 3px; flex-shrink: 0; font-size: 11.5px; color: var(--text-low); }
@media (max-width: 1050px) { .hot-board { grid-template-columns: 1fr; } }
.similar-entry { display: flex; justify-content: flex-end; padding: 10px 12px 4px; }
/* Cloud library: summary/filter controls and per-file metadata that stays clear of row actions. */
.cloud-summary { display: flex; align-items: center; flex-wrap: wrap; gap: 8px 20px; padding: 12px 16px; margin-bottom: 10px; border-radius: 20px; }
.cloud-stat { display: flex; flex-direction: column; gap: 3px; min-width: 74px; }
.cloud-stat b { font-size: 16px; font-weight: 720; line-height: 1.25; color: var(--text-hi); font-variant-numeric: tabular-nums; white-space: nowrap; }
.cloud-stat b small { font-size: 12px; font-weight: 550; color: var(--text-low); }
.cloud-stat span { font-size: 11px; color: var(--text-low); }
.cloud-tools { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; padding: 10px 12px; margin-bottom: 9px; border-radius: 18px; }
.cloud-search { max-width: 380px; height: 32px; }
.cloud-search input::placeholder { color: var(--text-low); }
.cloud-sort { display: flex; align-items: center; gap: 6px; font-size: 11.5px; }
.cloud-sort select { height: 30px; padding: 0 8px; border-radius: 9px; background: var(--glass-1); border: 1px solid var(--glass-stroke); color: var(--text-hi); font: inherit; outline: none; cursor: pointer; }
.cloud-sort select:focus-visible { border-color: var(--accent-a); }
.cloud-note { display: flex; align-items: center; gap: 6px; font-size: 11.5px; line-height: 1.65; margin: 0 4px 9px; }
.cloud-pending { color: var(--text-mid); }
.cloud-actions { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; margin-bottom: 11px; }
.cloud-actions .btn:disabled, .cloud-more .btn:disabled { opacity: .48; cursor: default; transform: none; }
.cloud-match { font-size: 11.5px; margin-left: 2px; }
.cloud-row-wrap { position: relative; }
.cloud-meta { position: absolute; right: 54px; top: 50%; transform: translateY(-50%); display: flex; align-items: center; gap: 8px; max-width: 190px; font-size: 10.5px; color: var(--text-low); pointer-events: none; white-space: nowrap; opacity: .9; transition: opacity var(--dur-fast); }
.cloud-row-wrap:hover .cloud-meta { opacity: 0; }
.cloud-badge { padding: 1px 5px; border-radius: 4px; font-size: 9px; font-weight: 750; letter-spacing: .03em; color: var(--accent-a); background: color-mix(in srgb, var(--accent-a) 12%, transparent); }
.cloud-more { display: flex; justify-content: center; padding: 14px 0 2px; }
@media (max-width: 1040px) { .cloud-meta { display: none; } }

.playlist-tools { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; margin-bottom: 14px; padding: 8px 10px; border-radius: 16px; }
.pl-filter { display: flex; align-items: center; gap: 7px; flex: 1 1 190px; height: 34px; background: var(--glass-1); border: 1px solid var(--glass-stroke); border-radius: 99px; padding: 0 10px; color: var(--text-low); }
.pl-filter input { flex: 1; min-width: 0; background: transparent; border: none; outline: none; color: var(--text-hi); font-size: 12.5px; user-select: text; }
.pl-seg { display: flex; align-items: center; gap: 2px; padding: 3px; border-radius: 99px; background: var(--glass-1); }
.pl-seg button { padding: 5px 10px; border-radius: 99px; font-size: 11.5px; font-weight: 550; color: var(--text-low); transition: background var(--dur-fast), color var(--dur-fast); }
.pl-seg button:hover, .pl-seg button.on { color: var(--text-hi); background: var(--glass-3); }
.pl-result { font-size: 11.5px; padding: 0 4px; }
.my-pl-item { position: relative; min-width: 0; }
.pl-owned { position: absolute; left: 10px; bottom: 63px; font-size: 10px; padding: 2px 7px; border-radius: 99px; background: rgba(8, 11, 22, 0.82); color: #f6c6d3; pointer-events: none; }
.pl-owned.own { color: #a5eddf; }
.ne-view .my-pl-item .art-actions { display: none; }
</style>
