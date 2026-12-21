<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { Search, Play, Pause, ListPlus, Heart, LoaderCircle, Flame, TrendingUp, Sparkles, Radio, RefreshCw, Cloud, LogIn, ChevronLeft, Disc3, ArrowUpRight, MessageCircle, Clock3, Music2, ListMusic, LogOut } from 'lucide-vue-next'
import { api, isTauri, type MediaItem, type PlaylistInfo, type NeComment } from '@/api'
import { useNeteaseStore } from '@/stores/netease'
import { usePlayerStore } from '@/stores/player'
import { useLibraryStore } from '@/stores/library'
import { useNavStore } from '@/stores/nav'
import MediaCard from '@/components/MediaCard.vue'
import TrackRow from '@/components/TrackRow.vue'

const ne = useNeteaseStore()
const player = usePlayerStore()
const library = useLibraryStore()
const nav = useNavStore()

const tab = ref<'discover' | 'charts' | 'playlist' | 'search' | 'account' | 'cloud'>('discover')
const keyword = ref('')
const results = ref<MediaItem[]>([])
const searching = ref(false)
const searchError = ref('')
const commentsFor = ref<MediaItem | null>(null)
const comments = ref<NeComment[]>([])
const commentsLoading = ref(false)
const commentsOpen = ref(false)
const quality = ref(localStorage.getItem('wplayer.neteaseQuality') || 'exhigh')
const qualities = [{ v: 'standard', l: '标准 128k' }, { v: 'higher', l: '较高 192k' }, { v: 'exhigh', l: '极高 320k' }, { v: 'lossless', l: '无损 SQ' }, { v: 'hires', l: 'Hi-Res' }]
const myPlaylists = ref<PlaylistInfo[]>([])
const loadingMine = ref(false)
const recommendedSongs = ref<MediaItem[]>([])
const likedSongs = ref<MediaItem[]>([])
const cloudSongs = ref<any[]>([])
const cloudLoading = ref(false)
const cloudError = ref('')
const intelligenceLoading = ref(false)
const downloadBusy = ref('')
const downloadMsg = ref('')

function fmtCount(n: number) { return n >= 1e8 ? (n / 1e8).toFixed(1) + '亿' : n >= 1e4 ? (n / 1e4).toFixed(1) + '万' : String(n) }
function fmtTime(ms: number) { const d = new Date(ms); return d.toLocaleDateString('zh-CN', { year: 'numeric', month: 'short', day: 'numeric' }) }

async function doSearch() {
  const kw = keyword.value.trim(); if (!kw) return
  tab.value = 'search'; searching.value = true; searchError.value = ''
  try { results.value = await api.neSearch(kw, 40, 0); if (!results.value.length) searchError.value = '没有找到相关歌曲，换个关键词试试' } catch (e) { searchError.value = (e as Error).message; results.value = [] } finally { searching.value = false }
}
async function hotClick(kw: string) { keyword.value = kw; await doSearch() }
async function openPlaylist(id: number) { tab.value = 'playlist'; await ne.openPlaylist(id) }
function playAll() { const list = ne.activeTracks; if (list.length) void player.playQueue(list, 0) }
function shufflePlay() { const list = ne.activeTracks; if (!list.length) return; void player.playQueue(list, Math.floor(Math.random() * list.length)); player.shuffle = true }
function playItem(item: MediaItem) { void player.playItem(item) }
function addItem(item: MediaItem) { player.enqueue([item], true) }
async function openComments(item: MediaItem) {
  commentsFor.value = item; commentsOpen.value = true; commentsLoading.value = true; comments.value = []
  try { comments.value = await api.neComments(Number(item.nativeId ?? item.id.replace('ne:', '')), 40, 0) } catch (e) { player.toast((e as Error).message, 'error') } finally { commentsLoading.value = false }
}
async function loadMine() {
  if (!library.neteaseAccount) return
  loadingMine.value = true
  try { myPlaylists.value = await api.neUserPlaylists(library.neteaseAccount.uid) } catch { /* ignore */ }
  loadingMine.value = false
  try { recommendedSongs.value = await api.neRecommendSongs() } catch { /* requires login */ }
}
function setQuality(q: string) { quality.value = q; localStorage.setItem('wplayer.neteaseQuality', q); player.toast('已切换网易云音质偏好：' + (qualities.find((x) => x.v === q)?.l ?? q), 'success') }
async function loginOut() { try { await api.neLogout(); player.toast('已退出网易云音乐，可扫码登录其他账号', 'success') } catch (e) { player.toast((e as Error).message, 'error') } library.likedIds = []; await library.refreshNeteaseAccount() }
const account = computed(() => library.neteaseAccount)


async function loadLiked(force = false) {
  if (!library.neteaseAccount) return
  try { likedSongs.value = await api.neLikedSongs(library.neteaseAccount.uid) } catch (e) { if (force) player.toast((e as Error).message, 'error'); likedSongs.value = [] }
}
async function loadCloud(force = false) {
  if (!isTauri()) return
  if (cloudLoading.value && !force) return
  cloudLoading.value = true; cloudError.value = ''
  try { cloudSongs.value = await api.neCloudAll(); if (!cloudSongs.value.length && force) player.toast('音乐云盘为空，或接口需要重新登录', 'info') } catch (e) { cloudError.value = (e as Error).message || '音乐云盘加载失败'; player.toast(cloudError.value, 'error'); cloudSongs.value = [] } finally { cloudLoading.value = false }
}
function findLikedPlaylist(): PlaylistInfo | null {
  return myPlaylists.value.find((p) => (p as any).specialType === 5 || /喜欢/.test(p.name)) ?? null
}
async function ensureMyPlaylists(): Promise<void> {
  if (myPlaylists.value.length || !library.neteaseAccount) return
  try { myPlaylists.value = await api.neUserPlaylists(library.neteaseAccount.uid) } catch { /* handled by caller */ }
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
async function downloadSong(item: MediaItem) {
  const id = Number(item.nativeId ?? item.id.replace('ne:', ''))
  if (!id || downloadBusy.value) return
  downloadBusy.value = String(id); downloadMsg.value = ''
  try { const path = await api.neDownload(id, quality.value, item.title + ' - ' + item.subtitle); downloadMsg.value = '已下载到：' + path; player.toast('下载完成（已同时保存歌词）：' + item.title, 'success') } catch (e) { player.toast((e as Error).message || '下载失败', 'error') } finally { downloadBusy.value = '' }
}
onMounted(async () => { await ne.init(); if (account.value) { void loadMine(); void loadLiked() } })
watch(account, async (a, prev) => { if (a && !prev) { await loadMine(); void loadLiked(); if (tab.value === 'cloud') void loadCloud(true) } })
async function handleGlobalHeartbeat() { await ensureMyPlaylists(); if (library.neteaseAccount) { await startIntelligence() } else { player.toast('请先登录网易云音乐后再开启心动模式', 'info') } }
onMounted(() => window.addEventListener('wplayer:open-heartbeat', handleGlobalHeartbeat as EventListener))
onBeforeUnmount(() => window.removeEventListener('wplayer:open-heartbeat', handleGlobalHeartbeat as EventListener))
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
        <button v-if="account && player.current?.source === 'netease'" class="btn sm" :disabled="!!downloadBusy" title="下载当前播放歌曲到下载目录（同时保存歌词）" @click="downloadSong(player.current!)"><LoaderCircle v-if="!!downloadBusy" :size="13" class="spin" /><Cloud v-else :size="13" /> 下载当前歌曲</button>
        <div v-if="account" class="account-chip"><img v-if="account.avatarUrl" :src="account.avatarUrl" alt="" referrerpolicy="no-referrer" /><span>{{ account.nickname }}</span><button title="退出登录" @click="loginOut"><LogOut :size="13" /></button></div>
        <button v-else class="btn primary" @click="nav.openLogin('netease')"><LogIn :size="15" /> 扫码 / 手机登录</button>
      </div>
    </header>

    <!-- Search hero -->
    <div class="search-hero glass">
      <div class="search-input"><Search :size="19" /><input v-model="keyword" placeholder="搜索歌曲、歌手、专辑… 例如「晴天 周杰伦」" spellcheck="false" @keydown.enter="doSearch" /><button v-if="searching" class="btn primary sm" disabled><LoaderCircle :size="14" class="spin" /></button><button v-else class="btn primary sm" @click="doSearch">搜索</button></div>
      <div class="hot-row" v-if="ne.hotSearches.length"><Flame :size="13" class="hot-ic" /><button v-for="(h, i) in ne.hotSearches.slice(0, 10)" :key="h" class="hot-chip" @click="hotClick(h)"><span class="hot-idx mono">{{ i + 1 }}</span>{{ h }}</button></div>
    </div>

    <!-- Sub tabs -->
    <div class="subtabs">
      <button class="subtab" :class="{ on: tab === 'discover' }" @click="tab = 'discover'"><Sparkles :size="15" /> 为你推荐</button>
      <button class="subtab" :class="{ on: tab === 'charts' }" @click="tab = 'charts'"><TrendingUp :size="15" /> 官方榜单</button>
      <button class="subtab" :class="{ on: tab === 'playlist' && ne.activePlaylist }" @click="tab = 'playlist'" :disabled="!ne.activePlaylist"><Disc3 :size="15" /> {{ ne.activePlaylist?.name ?? '歌单详情' }}</button>
      <button class="subtab" :class="{ on: tab === 'search' }" @click="tab = 'search'"><Search :size="15" /> 搜索结果</button>
      <button class="subtab" :class="{ on: tab === 'account' }" @click="tab = 'account'; if (account) { void loadMine(); void loadLiked() }"><Heart :size="15" /> 我的音乐</button>
      <button class="subtab" :class="{ on: tab === 'cloud' }" @click="tab = 'cloud'; void loadCloud()"><Cloud :size="15" /> 音乐云盘</button>
      <div class="grow"></div>
      <div class="quality"><span class="muted">音质</span><select v-model="quality" @change="setQuality(quality)"><option v-for="q in qualities" :key="q.v" :value="q.v">{{ q.l }}</option></select></div>
    </div>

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

      <!-- Charts -->
      <template v-else-if="tab === 'charts'">
        <div class="section-head"><div><div class="eyebrow">OFFICIAL CHARTS</div><h2><TrendingUp :size="19" /> 官方榜单</h2></div><span class="muted sub">共 {{ ne.toplists.length }} 个榜单</span></div>
        <div class="chart-list">
          <button v-for="(c, i) in ne.toplists" :key="c.id" class="chart-row glass" @click="openPlaylist(c.id)">
            <span class="mono cr-idx">{{ String(i + 1).padStart(2, '0') }}</span>
            <div class="cr-cover"><img v-if="c.coverUrl" :src="c.coverUrl" alt="" loading="lazy" referrerpolicy="no-referrer" /><Disc3 v-else :size="22" /></div>
            <div class="grow" style="min-width:0;text-align:left"><div class="cr-name ellipsis">{{ c.name }}</div><div class="muted cr-desc ellipsis">{{ c.description || c.creator }}</div></div>
            <div class="cr-meta"><span class="muted">{{ c.trackCount }} 首</span><span class="muted"><Play :size="11" fill="currentColor" /> {{ fmtCount(c.playCount) }}</span></div>
            <span class="cr-go"><ArrowUpRight :size="16" /></span>
          </button>
        </div>
      </template>

      <!-- Playlist detail -->
      <template v-else-if="tab === 'playlist'">
        <template v-if="ne.activePlaylist">
          <div class="pl-hero glass">
            <div class="pl-cover"><img v-if="ne.activePlaylist.coverUrl" :src="ne.activePlaylist.coverUrl" alt="" referrerpolicy="no-referrer" /><Disc3 v-else :size="48" /></div>
            <div class="pl-info">
              <div class="eyebrow">PLAYLIST · {{ ne.activePlaylist.updateFrequency || '精选歌单' }}</div>
              <h2>{{ ne.activePlaylist.name }}</h2>
              <div class="pl-creator"><span class="mono">{{ ne.activePlaylist.creator }}</span><span class="sep">·</span><span>{{ ne.activePlaylist.trackCount }} 首</span><span class="sep">·</span><span>播放 {{ fmtCount(ne.activePlaylist.playCount) }}</span></div>
              <p v-if="ne.activePlaylist.description" class="pl-desc muted">{{ ne.activePlaylist.description }}</p>
              <div class="row gap-8">
                <button class="btn primary" @click="playAll"><Play :size="16" fill="currentColor" /> 播放全部</button>
                <button class="btn" @click="shufflePlay"><ListMusic :size="15" /> 随机播放</button>
                <button class="btn" @click="player.enqueue(ne.activeTracks)">加入播放队列</button>
                <button class="btn" :disabled="intelligenceLoading" @click="startIntelligence"><LoaderCircle v-if="intelligenceLoading" :size="14" class="spin" /><Sparkles v-else :size="15" /> 心动模式</button>
                <button class="btn ghost" @click="api.openExternal('https://music.163.com/#/playlist?id=' + ne.activePlaylist.id).catch(() => {})">网页查看 ↗</button>
              </div>
            </div>
          </div>
          <div class="glass list-card" style="margin-top:16px">
            <div v-if="ne.tracksLoading" class="loading-row"><LoaderCircle :size="22" class="spin" /><span>正在载入曲目…</span></div>
            <TrackRow v-for="(t, i) in ne.activeTracks" v-else :key="t.id + i" :item="t" :index="i" show-index show-cover show-album @play="playItem" @add="addItem" />
          </div>
        </template>
        <div v-else class="empty"><div class="empty-icon"><Disc3 :size="28" /></div><h3>还没有选择歌单</h3><p>从「为你推荐」或「官方榜单」里挑一张开始吧。</p></div>
      </template>

      <!-- Search results -->
      <template v-else-if="tab === 'search'">
        <div class="section-head"><div><div class="eyebrow">SEARCH RESULTS</div><h2><Search :size="19" /> 「{{ keyword }}」的搜索结果</h2></div><span class="muted sub" v-if="!searching && !searchError">{{ results.length }} 首歌曲</span></div>
        <div v-if="searching" class="loading-row"><LoaderCircle :size="22" class="spin" /><span>正在搜索…</span></div>
        <div v-else-if="searchError" class="empty"><div class="empty-icon"><Search :size="28" /></div><h3>没有找到结果</h3><p>{{ searchError }}</p></div>
        <div v-else class="glass list-card">
          <div class="list-bar-inline"><button class="btn primary sm" @click="results.length && player.playQueue(results, 0)"><Play :size="14" fill="currentColor" /> 播放全部 {{ results.length }} 首</button><button class="btn sm" @click="player.enqueue(results)"><ListPlus :size="14" /> 加入队列</button></div>
          <TrackRow v-for="(t, i) in results" :key="t.id + i" :item="t" :index="i" show-index show-cover show-album @play="playItem" @add="addItem" />
        </div>
      </template>

      <!-- Cloud drive -->
      <template v-else-if="tab === 'cloud'">
        <div class="section-head"><div><div class="eyebrow">CLOUD DRIVE</div><h2><Cloud :size="19" /> 音乐云盘</h2></div><div class="row gap-8"><span class="muted sub">{{ cloudLoading ? '正在加载…' : cloudSongs.length + ' 首' }}</span><button class="btn sm" :disabled="cloudLoading" @click="loadCloud(true)"><RefreshCw :size="13" :class="{ spin: cloudLoading }" /> 刷新</button></div></div>
        <div v-if="!account" class="empty"><div class="empty-icon"><Cloud :size="28" /></div><h3>登录后查看你的音乐云盘</h3><p>云盘歌曲由网易云账号同步，登录后即可查看。</p><button class="btn primary" @click="nav.openLogin('netease')"><LogIn :size="15" /> 登录网易云</button></div>
        <div v-else-if="cloudLoading && !cloudSongs.length" class="loading-row"><LoaderCircle :size="22" class="spin" /><span>正在读取云盘（共全部页）…</span></div>
        <div v-else-if="cloudError" class="err-banner glass"><span>{{ cloudError }}</span><button class="btn sm" @click="loadCloud(true)"><RefreshCw :size="14" /> 重试</button></div>
        <template v-else-if="cloudSongs.length">
          <div class="row gap-8" style="margin-bottom:12px">
            <button class="btn primary sm" @click="player.playQueue(cloudSongs.map(c => c.item), 0)"><Play :size="14" fill="currentColor" /> 播放全部 {{ cloudSongs.length }} 首</button>
            <button class="btn sm" @click="player.enqueue(cloudSongs.map(c => c.item))"><ListPlus :size="14" /> 加入队列</button>
          </div>
          <div class="glass list-card">
            <TrackRow v-for="(c, i) in cloudSongs" :key="c.songId + '-' + i" :item="c.item" :index="i" show-index show-cover show-album @play="playItem" @add="addItem" />
          </div>
        </template>
        <div v-else class="empty small"><div class="empty-icon"><Cloud :size="28" /></div><p>云盘中还没有歌曲，上传到网易云音乐云盘后点「刷新」即可看到。</p><button class="btn sm" @click="loadCloud(true)"><RefreshCw :size="14" /> 刷新</button></div>
      </template>

      <!-- Account -->
      <template v-else>
        <div v-if="!account" class="empty"><div class="empty-icon"><Heart :size="28" /></div><h3>登录后解锁你的网易云</h3><p>同步你的歌单、我喜欢的音乐、每日推荐与云盘，享受更高音质。</p><button class="btn primary" @click="nav.openLogin('netease')"><LogIn :size="15" /> 扫码 / 手机登录</button></div>
        <template v-else>
          <div class="account-hero glass">
            <img class="acc-avatar" v-if="account.avatarUrl" :src="account.avatarUrl" alt="" referrerpolicy="no-referrer" />
            <div><div class="eyebrow">NETEASE ACCOUNT</div><h2>{{ account.nickname }}</h2><div class="muted">UID {{ account.uid }} · {{ account.vipType > 0 ? '黑胶会员' : '普通用户' }}</div></div>
          </div>
          <div v-if="downloadMsg" class="muted small" style="margin:8px 4px">{{ downloadMsg }}</div>
          <section v-if="recommendedSongs.length" class="block">
            <div class="section-head"><div><div class="eyebrow">DAILY MIX</div><h2><Sparkles :size="19" /> 每日推荐歌曲</h2></div><button class="btn sm primary" @click="player.playQueue(recommendedSongs, 0)"><Play :size="13" fill="currentColor" /> 播放全部</button></div>
            <div class="glass list-card"><TrackRow v-for="(t, i) in recommendedSongs.slice(0, 12)" :key="t.id" :item="t" :index="i" show-cover @play="playItem" @add="addItem" /></div>
          </section>
          <section v-if="likedSongs.length" class="block">
            <div class="section-head"><div><div class="eyebrow">LIKED SONGS</div><h2><Heart :size="19" /> 我喜欢的音乐</h2></div><button class="btn sm primary" @click="player.playQueue(likedSongs, 0)"><Play :size="13" fill="currentColor" /> 播放全部 {{ likedSongs.length }} 首</button></div>
            <div class="glass list-card"><TrackRow v-for="(t, i) in likedSongs.slice(0, 30)" :key="t.id + i" :item="t" :index="i" show-cover @play="playItem" @add="addItem" /></div>
          </section>
          <section class="block">
            <div class="section-head"><div><div class="eyebrow">MY PLAYLISTS</div><h2><ListMusic :size="19" /> 我的歌单</h2></div><span class="muted sub">{{ myPlaylists.length }} 个</span></div>
            <div v-if="loadingMine" class="loading-row"><LoaderCircle :size="22" class="spin" /></div>
            <div v-else-if="myPlaylists.length" class="card-grid">
              <MediaCard v-for="p in myPlaylists" :key="p.id" :item="{ id: 'ne:pl:' + p.id, source: 'netease', kind: 'audio', title: p.name, subtitle: p.creator, coverUrl: p.coverUrl, durationMs: 0, badges: [p.trackCount + ' 首'], nativeId: String(p.id), artists: [] } as any" @play="openPlaylist(p.id)" @add="openPlaylist(p.id)" />
            </div>
            <div v-else class="empty small"><p>暂未获取到歌单，可能是登录态或接口限制。</p></div>
          </section>
        </template>
      </template>
    </template>

    <!-- Comments drawer -->
    <Teleport to="body">
      <Transition name="drawer">
        <div v-if="commentsOpen" class="cm-backdrop" @pointerdown.self="commentsOpen = false">
          <aside class="cm-drawer glass-strong">
            <div class="cm-head"><div class="grow" style="min-width:0"><div class="eyebrow">COMMENTS</div><h3 class="ellipsis">{{ commentsFor?.title }}</h3><div class="muted ellipsis">{{ commentsFor?.subtitle }}</div></div><button class="icon-btn" @click="commentsOpen = false">✕</button></div>
            <div class="cm-body">
              <div v-if="commentsLoading" class="loading-row"><LoaderCircle :size="22" class="spin" /><span>正在加载评论…</span></div>
              <div v-else-if="comments.length === 0" class="empty small"><MessageCircle :size="26" /><p>暂时没有拿到评论，可能需要在网易云客户端内查看。</p></div>
              <div v-for="c in comments" :key="c.id" class="cm-item">
                <img v-if="c.avatar" :src="c.avatar" alt="" referrerpolicy="no-referrer" loading="lazy" /><div v-else class="cm-ava"><MessageCircle :size="15" /></div>
                <div class="grow" style="min-width:0"><div class="cm-user"><span>{{ c.user }}</span><span v-if="c.repliedUser" class="muted"> 回复 {{ c.repliedUser }}</span><span class="muted cm-time">{{ fmtTime(c.timeMs) }}</span></div><div class="cm-text">{{ c.content }}</div><div class="cm-likes muted"><Heart :size="12" /> {{ c.likedCount }}</div></div>
              </div>
            </div>
          </aside>
        </div>
      </Transition>
    </Teleport>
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
</style>