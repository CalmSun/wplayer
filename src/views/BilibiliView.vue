<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Search, Play, ListPlus, LoaderCircle, Flame, Trophy, LogIn, LogOut, RefreshCw, Tv, ArrowUpRight, MonitorPlay, Clock3, Sparkles, Users } from 'lucide-vue-next'
import { api, isTauri, type MediaItem } from '@/api'
import { usePlayerStore } from '@/stores/player'
import { useLibraryStore } from '@/stores/library'
import MediaCard from '@/components/MediaCard.vue'

const player = usePlayerStore()
const library = useLibraryStore()
const emit = defineEmits<{ login: [provider: 'bilibili'] }>()

const tab = ref<'popular' | 'ranking' | 'search'>('popular')
const popular = ref<MediaItem[]>([])
const ranking = ref<MediaItem[]>([])
const results = ref<MediaItem[]>([])
const keyword = ref('')
const loading = ref(false)
const searching = ref(false)
const error = ref('')
const searchError = ref('')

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
  try { results.value = await api.biliSearch(kw, 24, 1); if (!results.value.length) searchError.value = '没有找到相关视频，换个关键词试试' } catch (e) { searchError.value = (e as Error).message; results.value = [] } finally { searching.value = false }
}
function play(item: MediaItem) { void player.playItem(item) }
function enqueue(item: MediaItem) { player.enqueue([item], true) }
function playAll() { const list = tab.value === 'ranking' ? ranking.value : tab.value === 'search' ? results.value : popular.value; if (list.length) void player.playQueue(list, 0) }
async function logout() { try { await api.biliLogout(); player.toast('已退出哔哩哔哩', 'success') } catch (e) { player.toast((e as Error).message, 'error') } await library.refreshBiliNav() }
const navInfo = computed(() => library.biliNav)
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
        <button v-else class="btn primary bili-btn" @click="emit('login', 'bilibili')"><LogIn :size="15" /> 扫码登录</button>
      </div>
    </header>

    <div class="search-hero glass">
      <div class="search-input"><Search :size="19" /><input v-model="keyword" placeholder="搜索 B 站视频… 例如「周杰伦 晴天 MV」" spellcheck="false" @keydown.enter="doSearch" /><button v-if="searching" class="btn primary sm bili-btn" disabled><LoaderCircle :size="14" class="spin" /></button><button v-else class="btn primary sm bili-btn" @click="doSearch">搜索视频</button></div>
    </div>

    <div class="subtabs">
      <button class="subtab" :class="{ on: tab === 'popular' }" @click="tab = 'popular'"><Flame :size="15" /> 热门</button>
      <button class="subtab" :class="{ on: tab === 'ranking' }" @click="tab = 'ranking'"><Trophy :size="15" /> 排行榜</button>
      <button class="subtab" :class="{ on: tab === 'search' }" @click="tab = 'search'"><Search :size="15" /> 搜索结果</button>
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

      <!-- Search -->
      <template v-else>
        <div class="section-head"><div><div class="eyebrow">SEARCH RESULTS</div><h2><Search :size="19" /> 「{{ keyword }}」的视频</h2></div><span class="muted sub" v-if="!searching && !searchError">{{ results.length }} 条结果</span></div>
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
.search-input { display: flex; align-items: center; gap: 12px; color: var(--text-low); }
.search-input input { flex: 1; min-width: 0; height: 44px; background: transparent; border: none; outline: none; font-size: 16px; font-weight: 500; color: var(--text-hi); user-select: text; }
.search-input input::placeholder { color: var(--text-low); }
.subtabs { display: flex; align-items: center; gap: 6px; margin-bottom: 6px; }
.subtab { display: inline-flex; align-items: center; gap: 6px; height: 36px; padding: 0 15px; border-radius: 99px; font-size: 13px; font-weight: 600; color: var(--text-low); transition: all var(--dur-fast); }
.subtab:hover { color: var(--text-hi); background: var(--glass-1); }
.subtab.on { color: #fff; background: linear-gradient(110deg, #00a1d6, #fb7299); box-shadow: 0 8px 22px -8px rgba(0,161,214,0.55); }
.loading-row { display: flex; align-items: center; justify-content: center; gap: 10px; padding: 48px; color: var(--text-low); font-size: 13px; }
.video-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 20px 18px; }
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
</style>
