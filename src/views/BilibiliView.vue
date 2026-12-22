<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Search, Play, ListPlus, LoaderCircle, Flame, Trophy, LogIn, LogOut, RefreshCw, Tv, ArrowUpRight, MonitorPlay, Clock3, Sparkles, Users, Bookmark, Star, FolderOpen } from 'lucide-vue-next'
import { api, isTauri, type MediaItem } from '@/api'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'
import { useLibraryStore } from '@/stores/library'
import MediaCard from '@/components/MediaCard.vue'

const player = usePlayerStore()
const nav = useNavStore()
const library = useLibraryStore()

const tabs2 = [
  { k: 'popular', label: '热门', icon: Flame }, { k: 'ranking', label: '排行榜', icon: Trophy }, { k: 'dynamic', label: '关注动态', icon: Sparkles },
  { k: 'following', label: '我的关注', icon: Users }, { k: 'history', label: '观看历史', icon: Clock3 }, { k: 'later', label: '稍后再看', icon: Bookmark },
  { k: 'favorites', label: '我的收藏', icon: Star }, { k: 'search', label: '搜索结果', icon: Search },
] as const
type TabKey = typeof tabs2[number]['k']
const tab = ref<TabKey>('popular')
const popular = ref<MediaItem[]>([])
const ranking = ref<MediaItem[]>([])
const results = ref<MediaItem[]>([])
const keyword = ref('')
const loading = ref(false)
const searching = ref(false)
const error = ref('')
const searchError = ref('')
const dynamic = ref<MediaItem[]>([])
const following = ref<any[]>([])
const history = ref<MediaItem[]>([])
const later = ref<MediaItem[]>([])
const favFolders = ref<any[]>([])
const extraLoading = ref(false)
const extraError = ref('')
const favFolder = ref<{ id: number; title: string } | null>(null)
const favItems = ref<MediaItem[]>([])
const searchOrder = ref('totalrank')
const searchDuration = ref(0)
const followBusy = ref(0)
const searchOrders = [{ v: 'totalrank', l: '综合排序' }, { v: 'click', l: '最多播放' }, { v: 'pubdate', l: '最新发布' }, { v: 'dm', l: '最多弹幕' }, { v: 'stow', l: '最多收藏' }]
const searchDurations = [{ v: 0, l: '全部时长' }, { v: 1, l: '10 分钟以下' }, { v: 2, l: '10–30 分钟' }, { v: 3, l: '30–60 分钟' }, { v: 4, l: '60 分钟以上' }]
const followingIds = ref<number[]>([])
const userVideos = ref<MediaItem[]>([])
const userVideosTitle = ref('')
const newFolderOpen = ref(false)
const newFolderTitle = ref('')
const newFolderPrivate = ref(false)
const folderBusy = ref(false)
const folderItems = ref<MediaItem[]>([])
const folderLoading = ref(false)

async function load() {
  if (!isTauri()) return
  loading.value = true; error.value = ''
  try {
    const [p, r] = await Promise.allSettled([api.biliPopular(24), api.biliRanking(24)])
    if (p.status === 'fulfilled') popular.value = p.value
    if (r.status === 'fulfilled') ranking.value = r.value
    if (p.status === 'rejected' && r.status === 'rejected') error.value = (p as PromiseRejectedResult).reason?.message ?? '加载失败'
  } finally { loading.value = false }
}
async function doSearch() {
  const kw = keyword.value.trim(); if (!kw) return
  tab.value = 'search'; searching.value = true; searchError.value = ''
  try { results.value = await api.biliSearchFiltered(kw, 24, 1, searchOrder.value, searchDuration.value); if (!results.value.length) searchError.value = '没有找到相关视频，换个关键词试试' } catch (e) { searchError.value = (e as Error).message; results.value = [] } finally { searching.value = false }
}
function play(item: MediaItem) { void player.playItem(item) }
function enqueue(item: MediaItem) { player.enqueue([item], true) }
function playAll() { const list = tab.value === 'ranking' ? ranking.value : tab.value === 'search' ? results.value : popular.value; if (list.length) void player.playQueue(list, 0) }
async function logout() { try { await api.biliLogout(); player.toast('已退出哔哩哔哩', 'success') } catch (e) { player.toast((e as Error).message, 'error') } await library.refreshBiliNav() }

async function toggleFollow(u: any) {
  if (!library.biliNav?.loggedIn) { player.toast('登录哔哩哔哩后才能关注', 'info'); return }
  const mid = Number(u.mid); if (!mid || followBusy.value) return
  followBusy.value = mid
  const isFollowing = followingIds.value.includes(mid) || u.followed === true
  try { await api.biliFollow(mid, !isFollowing); followingIds.value = isFollowing ? followingIds.value.filter((x) => x !== mid) : [...followingIds.value, mid]; player.toast(!isFollowing ? '已关注 ' + (u.uname || '') : '已取消关注 ' + (u.uname || ''), 'success') } catch (e) { player.toast((e as Error).message, 'error') } finally { followBusy.value = 0 }
}
async function openUserVideos(u: any) {
  userVideosTitle.value = u.uname || 'UP 主投稿'; tab.value = 'search'; searching.value = true; searchError.value = ''; results.value = []
  try { results.value = await api.biliUserVideos(Number(u.mid), 1); if (!results.value.length) searchError.value = '该 UP 主暂未公开投稿' } catch (e) { searchError.value = (e as Error).message } finally { searching.value = false }
}
const navInfo = computed(() => library.biliNav)
async function loadTab(k: TabKey) {
  tab.value = k
  if (!isTauri()) return
  extraError.value = ''
  if (k === 'dynamic' && !dynamic.value.length) { extraLoading.value = true; try { dynamic.value = await api.biliDynamic() } catch (e) { extraError.value = (e as Error).message } finally { extraLoading.value = false } }
  else if (k === 'following') { if (!library.biliNav?.mid) { extraError.value = '登录哔哩哔哩后可查看关注列表'; return } extraLoading.value = true; try { following.value = await api.biliFollowing(library.biliNav.mid) } catch (e) { extraError.value = (e as Error).message } finally { extraLoading.value = false } }
  else if (k === 'history') { extraLoading.value = true; try { history.value = await api.biliHistory(0) } catch (e) { extraError.value = (e as Error).message } finally { extraLoading.value = false } }
  else if (k === 'later') { extraLoading.value = true; try { later.value = await api.biliLater() } catch (e) { extraError.value = (e as Error).message } finally { extraLoading.value = false } }
  else if (k === 'favorites') { if (!library.biliNav?.mid) { extraError.value = '登录哔哩哔哩后可查看收藏夹'; return } extraLoading.value = true; try { favFolders.value = await api.biliFavoriteFolders(library.biliNav.mid, 2) } catch (e) { extraError.value = (e as Error).message } finally { extraLoading.value = false } }
}
async function openFavFolder(f: { id: number; title: string }) {
  favFolder.value = f; folderItems.value = []; extraError.value = ''; folderLoading.value = true
  try { folderItems.value = await api.biliFavoriteFolderItems(f.id, 1, 30); if (!folderItems.value.length) extraError.value = '这个收藏夹里暂时没有视频，可能已失效或为空。' } catch (e) { extraError.value = (e as Error).message || '读取收藏夹内容失败' } finally { folderLoading.value = false }
}
function closeFavFolder() { favFolder.value = null; folderItems.value = []; extraError.value = '' }
async function reloadFavFolders() { if (!library.biliNav?.mid) return; try { favFolders.value = await api.biliFavoriteFolders(library.biliNav.mid, 2) } catch (e) { extraError.value = (e as Error).message } }
async function createFolder() {
  if (!library.biliNav?.mid) { player.toast('登录哔哩哔哩后才能创建收藏夹', 'info'); return }
  const title = newFolderTitle.value.trim(); if (!title) { player.toast('请输入收藏夹名称', 'info'); return }
  if (folderBusy.value) return; folderBusy.value = true
  try { const f = await api.biliFavoriteFolderCreate(title, '', newFolderPrivate.value); await reloadFavFolders(); newFolderTitle.value = ''; newFolderOpen.value = false; player.toast('已创建收藏夹「' + (f.title || title) + '」', 'success') } catch (e) { player.toast((e as Error).message || '创建收藏夹失败', 'error') } finally { folderBusy.value = false }
}
async function deleteFolder(f: { id: number; title: string }) {
  if (folderBusy.value) return
  if (!window.confirm('确定删除收藏夹「' + f.title + '」吗？收藏夹内的 ' + ((f as any).mediaCount ?? 0) + ' 个视频会一并移除（不会删除视频本身）。')) return
  folderBusy.value = true
  try { await api.biliFavoriteFolderDelete(f.id); if (favFolder.value?.id === f.id) closeFavFolder(); await reloadFavFolders(); player.toast('已删除收藏夹「' + f.title + '」', 'success') } catch (e) { player.toast((e as Error).message || '删除收藏夹失败', 'error') } finally { folderBusy.value = false }
}
function playDynamic(item: MediaItem) { void player.playItem(item) }
onMounted(() => { void load() })
</script>

<template>
  <div class="view bili-view">
    <header class="page-head">
      <div>
        <div class="eyebrow mono cyan">BILIBILI</div>
        <h1><span class="bili-logo"><Tv :size="24" /></span> 哔哩哔哩</h1>
        <p class="muted desc">热门与排行 · 弹幕与字幕 · 画中画与全屏沉浸 · DASH 解析与本地代理均由 Rust 完成</p>
      </div>
      <div class="row gap-8">
        <div v-if="navInfo?.loggedIn" class="account-chip"><img v-if="navInfo.face" :src="navInfo.face" alt="" referrerpolicy="no-referrer" /><span>{{ navInfo.uname }}</span><button title="退出登录" @click="logout"><LogOut :size="13" /></button></div>
        <button v-else class="btn primary bili-btn" @click="nav.openLogin('bilibili')"><LogIn :size="15" /> 扫码登录</button>
      </div>
    </header>

    <div class="search-hero glass">
      <div class="search-input"><Search :size="19" /><input v-model="keyword" placeholder="搜索 B 站视频… 例如「周杰伦 晴天 MV」" spellcheck="false" @keydown.enter="doSearch" /><button v-if="searching" class="btn primary sm bili-btn" disabled><LoaderCircle :size="14" class="spin" /></button><button v-else class="btn primary sm bili-btn" @click="doSearch">搜索视频</button></div>
      <div class="search-filters"><span class="muted">排序</span><select v-model="searchOrder" @change="keyword.trim() && doSearch()"><option v-for="o in searchOrders" :key="o.v" :value="o.v">{{ o.l }}</option></select><span class="muted">时长</span><select v-model.number="searchDuration" @change="keyword.trim() && doSearch()"><option v-for="d in searchDurations" :key="d.v" :value="d.v">{{ d.l }}</option></select></div>
    </div>

    <div class="subtabs">
      <button v-for="t in tabs2" :key="t.k" class="subtab" :class="{ on: tab === t.k }" @click="loadTab(t.k)"><component :is="t.icon" :size="15" /> {{ t.label }}</button>
      <div class="grow"></div>
      <button class="btn sm" @click="load"><RefreshCw :size="14" :class="{ spin: loading }" /> 刷新</button>
    </div>

    <div v-if="!isTauri()" class="empty"><div class="empty-icon"><Tv :size="28" /></div><h3>请通过桌面端打开</h3><p>哔哩哔哩声源由 Rust 后端通过 WBI 签名与本地媒体代理驱动，需要在 WPlayer 桌面应用中使用。</p></div>
    <div v-else-if="loading && !popular.length && !ranking.length" class="loading-row"><LoaderCircle :size="24" class="spin" /><span>正在获取哔哩哔哩热门视频…</span></div>
    <div v-else-if="error && !popular.length && !ranking.length" class="empty"><div class="empty-icon"><Tv :size="28" /></div><h3>加载失败</h3><p>{{ error }}</p><button class="btn primary" @click="load"><RefreshCw :size="15" /> 重试</button></div>

    <template v-else>
      <!-- Popular -->
      <template v-if="tab === 'popular'">
        <div class="section-head"><div><div class="eyebrow">POPULAR NOW</div><h2><Flame :size="19" class="orange" /> 热门视频</h2></div><div class="row gap-8"><button class="btn primary sm bili-btn" @click="playAll"><Play :size="14" fill="currentColor" /> 连播全部</button><button class="btn sm" @click="player.enqueue(popular, true)"><ListPlus :size="14" /> 加入队列</button></div></div>
        <div class="video-grid">
          <MediaCard v-for="v in popular" :key="v.id" :item="v" compact @play="play" @add="enqueue" />
        </div>
      </template>

      <!-- Ranking -->
      <template v-else-if="tab === 'ranking'">
        <div class="section-head"><div><div class="eyebrow">TOP CHARTS</div><h2><Trophy :size="19" class="orange" /> 全站排行榜</h2></div><div class="row gap-8"><button class="btn primary sm bili-btn" @click="playAll"><Play :size="14" fill="currentColor" /> 连播全部</button></div></div>
        <div class="rank-grid">
          <div v-for="(v, i) in ranking" :key="v.id" class="rank-item glass" @dblclick="play(v)">
            <div class="rank-thumb" @click="play(v)">
              <img v-if="v.coverUrl" :src="v.coverUrl" alt="" loading="lazy" referrerpolicy="no-referrer" /><MonitorPlay v-else :size="30" />
              <span class="rank-num mono" :class="{ top: i < 3 }">{{ String(i + 1).padStart(2, '0') }}</span>
              <span class="rank-play"><Play :size="20" fill="currentColor" /></span>
            </div>
            <div class="rank-meta">
              <div class="rank-title ellipsis" :title="v.title">{{ v.title }}</div>
              <div class="rank-sub ellipsis"><Users :size="12" /> {{ v.subtitle }}</div>
              <div class="rank-badges"><span v-for="b in v.badges.slice(0, 3)" :key="b" class="chip cyan">{{ b }}</span></div>
            </div>
          </div>
        </div>
      </template>

      <!-- Dynamic -->
      <template v-else-if="tab === 'dynamic'">
        <div class="section-head"><div><div class="eyebrow">FOLLOWING FEED</div><h2><Sparkles :size="19" class="orange" /> 关注动态</h2></div></div>
        <div v-if="extraLoading" class="loading-row"><LoaderCircle :size="22" class="spin" /> 加载中…</div>
        <div v-else-if="extraError" class="empty"><p>{{ extraError }}</p></div>
        <div v-else-if="dynamic.length" class="video-grid"><MediaCard v-for="v in dynamic" :key="v.id" :item="v" compact @play="playDynamic" @add="enqueue" /></div>
        <div v-else class="empty"><div class="empty-icon"><Sparkles :size="28" /></div><h3>暂无关注动态</h3><p>登录 B 站账号并关注 UP 主后，这里会出现他们的最新视频。</p></div>
      </template>
      <!-- Following -->
      <template v-else-if="tab === 'following'">
        <div class="section-head"><div><div class="eyebrow">FOLLOWING</div><h2><Users :size="19" class="orange" /> 我的关注</h2></div><span class="muted sub" v-if="following.length">{{ following.length }} 位 UP 主</span></div>
        <div v-if="extraLoading" class="loading-row"><LoaderCircle :size="22" class="spin" /> 加载中…</div>
        <div v-else-if="extraError" class="empty"><p>{{ extraError }}</p></div>
        <div v-else class="follow-grid">
          <div v-for="u in following" :key="u.mid" class="follow-card glass"><img v-if="u.face" :src="u.face" alt="" referrerpolicy="no-referrer" /><div class="grow" style="min-width:0"><div class="follow-name ellipsis">{{ u.uname }}</div><div class="muted follow-sign ellipsis">{{ u.sign || '这个人很神秘，什么都没写' }}</div></div><button class="btn sm" @click="openUserVideos(u)">投稿</button><button class="btn sm" :class="{ danger: followingIds.includes(Number(u.mid)) }" :disabled="followBusy === Number(u.mid)" @click="toggleFollow(u)">{{ followingIds.includes(Number(u.mid)) ? '已取关' : '取关' }}</button></div>
        </div>
      </template>
      <!-- History -->
      <template v-else-if="tab === 'history'">
        <div class="section-head"><div><div class="eyebrow">WATCH HISTORY</div><h2><Clock3 :size="19" class="orange" /> 观看历史</h2></div><span class="muted sub" v-if="history.length">最近 {{ history.length }} 条</span></div>
        <div v-if="extraLoading" class="loading-row"><LoaderCircle :size="22" class="spin" /> 加载中…</div>
        <div v-else-if="extraError" class="empty"><p>{{ extraError }}</p></div>
        <div v-else-if="history.length" class="video-grid"><MediaCard v-for="v in history" :key="v.id + Math.random()" :item="v" compact @play="play" @add="enqueue" /></div>
        <div v-else class="empty"><div class="empty-icon"><Clock3 :size="28" /></div><h3>暂无观看历史</h3><p>登录后这里会显示你最近在 B 站看过的视频。</p></div>
      </template>
      <!-- Watch later -->
      <template v-else-if="tab === 'later'">
        <div class="section-head"><div><div class="eyebrow">WATCH LATER</div><h2><Bookmark :size="19" class="orange" /> 稍后再看</h2></div><span class="muted sub" v-if="later.length">{{ later.length }} 个视频</span></div>
        <div v-if="extraLoading" class="loading-row"><LoaderCircle :size="22" class="spin" /> 加载中…</div>
        <div v-else-if="extraError" class="empty"><p>{{ extraError }}</p></div>
        <div v-else-if="later.length" class="video-grid"><MediaCard v-for="v in later" :key="v.id" :item="v" compact @play="play" @add="enqueue" /></div>
        <div v-else class="empty"><div class="empty-icon"><Bookmark :size="28" /></div><h3>稍后再看是空的</h3><p>登录 B 站后，你在客户端加入「稍后再看」的视频会出现在这里。</p></div>
      </template>
      <!-- Favorites -->
      <template v-else-if="tab === 'favorites'">
        <div class="section-head"><div><div class="eyebrow">FAVORITES</div><h2><Star :size="19" class="orange" /> 我的收藏夹</h2></div><div class="row gap-8"><button class="btn sm" @click="newFolderOpen = !newFolderOpen">＋ 新建收藏夹</button><button class="btn sm" @click="reloadFavFolders"><RefreshCw :size="13" /> 刷新</button></div></div>
        <div v-if="newFolderOpen" class="glass" style="display:flex;gap:8px;align-items:center;flex-wrap:wrap;padding:10px 14px;border-radius:16px;margin-bottom:12px"><input v-model="newFolderTitle" placeholder="收藏夹名称（例如：学习资料）" spellcheck="false" style="flex:1;min-width:180px;height:36px;padding:0 12px;border-radius:10px;background:var(--glass-1);border:1px solid var(--glass-stroke);color:var(--text-hi);outline:none" @keydown.enter="createFolder" /><label class="muted small"><input v-model="newFolderPrivate" type="checkbox" /> 私密收藏夹</label><button class="btn primary sm bili-btn" :disabled="folderBusy" @click="createFolder">创建</button></div>
        <div v-if="extraLoading" class="loading-row"><LoaderCircle :size="22" class="spin" /> 加载中…</div>
        <div v-else-if="extraError" class="empty"><p>{{ extraError }}</p></div>
        <div v-else class="follow-grid">
          <div v-for="f in favFolders" :key="f.id" class="follow-card glass fav-card" role="button" tabindex="0" @click="openFavFolder(f)" @keydown.enter="openFavFolder(f)"><span class="fav-ico"><FolderOpen :size="18" /></span><div class="grow" style="min-width:0;text-align:left"><div class="follow-name ellipsis">{{ f.title }}</div><div class="muted follow-sign">{{ f.mediaCount }} 个视频</div></div><button class="btn sm" :disabled="folderBusy" title="删除此收藏夹" @click.stop="deleteFolder(f)">删除</button></div>
        </div>
        <div v-if="!extraLoading && !extraError && favFolders.length === 0" class="empty"><div class="empty-icon"><Star :size="28" /></div><h3>暂无收藏夹</h3><p>登录 B 站后你的收藏夹会显示在这里。</p></div>
        <div v-if="favFolder" style="margin-top:16px">
          <div class="section-head"><div><div class="eyebrow">FOLDER CONTENTS</div><h2><FolderOpen :size="18" class="orange" /> {{ favFolder.title }}</h2></div><button class="btn sm" @click="closeFavFolder">收起</button></div>
          <div v-if="folderLoading" class="loading-row"><LoaderCircle :size="22" class="spin" /> 正在读取收藏夹…</div>
          <div v-else-if="folderItems.length" class="video-grid"><MediaCard v-for="v in folderItems" :key="v.id" :item="v" compact @play="play" @add="enqueue" /></div>
          <div v-else class="empty small"><p>{{ extraError || '这个收藏夹里暂时没有视频' }}</p></div>
        </div>
      </template>
      <!-- Search -->
      <template v-else>
        <div class="section-head"><div><div class="eyebrow">SEARCH RESULTS</div><h2><Search :size="19" /> {{ userVideosTitle ? userVideosTitle + ' 的投稿' : '「' + keyword + '」的视频' }}</h2></div><span class="muted sub" v-if="!searching && !searchError">{{ results.length }} 条结果</span></div>
        <div v-if="searching" class="loading-row"><LoaderCircle :size="22" class="spin" /><span>正在搜索 B 站视频…</span></div>
        <div v-else-if="searchError" class="empty"><div class="empty-icon"><Search :size="28" /></div><h3>没有找到结果</h3><p>{{ searchError }}</p></div>
        <div v-else class="video-grid">
          <MediaCard v-for="v in results" :key="v.id" :item="v" compact @play="play" @add="enqueue" />
        </div>
      </template>
    </template>
  </div>
</template>

<style scoped>
.bili-view { height: 100%; overflow-y: auto; padding: 10px 30px 40px 18px; }
.page-head { display: flex; align-items: flex-end; justify-content: space-between; gap: 16px; margin: 6px 4px 16px; flex-wrap: wrap; }
.eyebrow { font-family: var(--font-mono); font-size: 10.5px; letter-spacing: 0.22em; color: #5fd0ff; margin-bottom: 4px; }
.page-head h1 { margin: 0; font-size: 32px; font-weight: 760; letter-spacing: -0.025em; display: flex; align-items: center; gap: 12px; }
.bili-logo { width: 46px; height: 46px; border-radius: 15px; display: grid; place-items: center; color: #fff; background: linear-gradient(140deg, #00a1d6, #fb7299); box-shadow: 0 10px 28px -8px rgba(0,161,214,0.65); }
.desc { margin: 8px 0 0; font-size: 13px; }
.btn.bili-btn { background: linear-gradient(110deg, #00c8ff, #fb7299); color: #06121f; }
.account-chip { display: inline-flex; align-items: center; gap: 8px; height: 38px; padding: 0 6px; border-radius: 99px; background: var(--glass-2); border: 1px solid var(--glass-stroke); font-size: 13px; font-weight: 600; }
.account-chip img { width: 28px; height: 28px; border-radius: 50%; object-fit: cover; }
.account-chip button { width: 26px; height: 26px; border-radius: 50%; display: grid; place-items: center; color: var(--text-low); }
.account-chip button:hover { color: #ff8a9c; background: var(--glass-2); }
.search-hero { padding: 14px 18px; border-radius: 24px; margin-bottom: 12px; }
.search-filters { display: flex; align-items: center; gap: 8px; margin-top: 10px; font-size: 12px; flex-wrap: wrap; }
.search-filters select { height: 30px; padding: 0 10px; border-radius: 99px; background: var(--glass-1); border: 1px solid var(--glass-stroke); color: var(--text-hi); font-size: 12px; outline: none; }
.search-input { display: flex; align-items: center; gap: 12px; color: var(--text-low); }
.search-input input { flex: 1; min-width: 0; height: 44px; background: transparent; border: none; outline: none; font-size: 16px; font-weight: 500; color: var(--text-hi); user-select: text; }
.search-input input::placeholder { color: var(--text-low); }
.subtabs { display: flex; align-items: center; gap: 6px; margin-bottom: 6px; }
.subtab { display: inline-flex; align-items: center; gap: 6px; height: 36px; padding: 0 15px; border-radius: 99px; font-size: 13px; font-weight: 600; color: var(--text-low); transition: all var(--dur-fast); }
.subtab:hover { color: var(--text-hi); background: var(--glass-1); }
.subtab.on { color: #fff; background: linear-gradient(110deg, #00a1d6, #fb7299); box-shadow: 0 8px 22px -8px rgba(0,161,214,0.55); }
.loading-row { display: flex; align-items: center; justify-content: center; gap: 10px; padding: 48px; color: var(--text-low); font-size: 13px; }
.video-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 22px 18px; }
.orange { color: #ff9a5c; }
.rank-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(330px, 1fr)); gap: 12px; }
.rank-item { display: flex; gap: 14px; padding: 10px; border-radius: 20px; cursor: pointer; transition: transform var(--dur-fast), background var(--dur-fast); align-items: center; }
.rank-item:hover { transform: translateY(-2px); background: var(--glass-2); }
.rank-thumb { position: relative; width: 150px; aspect-ratio: 16/9; border-radius: 12px; overflow: hidden; flex-shrink: 0; display: grid; place-items: center; background: radial-gradient(circle at 30% 30%, #1d5a8a, #0a1830 75%); color: rgba(255,255,255,0.7); }
.rank-thumb img { width: 100%; height: 100%; object-fit: cover; }
.rank-num { position: absolute; left: 8px; top: 6px; font-size: 17px; font-weight: 700; color: #fff; text-shadow: 0 2px 8px rgba(0,0,0,0.8); }
.rank-num.top { color: #ffcf6b; }
.rank-play { position: absolute; inset: 0; display: grid; place-items: center; background: rgba(5,10,20,0.35); color: #fff; opacity: 0; transition: opacity var(--dur-fast); }
.rank-thumb:hover .rank-play { opacity: 1; }
.rank-meta { min-width: 0; flex: 1; }
.rank-title { font-size: 14px; font-weight: 650; line-height: 1.4; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; white-space: normal; overflow: hidden; }
.rank-sub { display: flex; align-items: center; gap: 5px; font-size: 12px; color: var(--text-low); margin-top: 5px; }
.rank-badges { display: flex; gap: 5px; margin-top: 8px; flex-wrap: wrap; }
.chip.cyan { color: #6fd6ff; background: rgba(80,200,255,0.1); border-color: rgba(80,200,255,0.22); }
.follow-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 12px; }
.follow-card { display: flex; align-items: center; gap: 12px; padding: 12px 14px; border-radius: 18px; }
.follow-card img { width: 46px; height: 46px; border-radius: 50%; object-fit: cover; flex-shrink: 0; background: var(--glass-2); }
.follow-name { font-size: 14px; font-weight: 650; }
.follow-sign { font-size: 12px; margin-top: 2px; }
.fav-card { cursor: pointer; text-align: left; transition: transform var(--dur-fast), background var(--dur-fast); }
.fav-card:hover { transform: translateY(-2px); background: var(--glass-2); }
.fav-ico { width: 42px; height: 42px; border-radius: 13px; display: grid; place-items: center; flex-shrink: 0; color: var(--accent-a); background: color-mix(in srgb, var(--accent-a) 14%, transparent); }
</style>