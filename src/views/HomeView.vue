<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Play, Shuffle, FolderPlus, Sparkles, Clock3, HardDrive, Cloud, Tv, ChevronRight, Music2, Disc3, Radio, ArrowUpRight, ListPlus, LoaderCircle, RefreshCw, MonitorPlay, AudioLines, History } from 'lucide-vue-next'
import { usePlayerStore } from '@/stores/player'
import { useLibraryStore } from '@/stores/library'
import { useNavStore } from '@/stores/nav'
import { api, isTauri, type MediaItem, type PlaylistInfo } from '@/api'
import MediaCard from '@/components/MediaCard.vue'
import { countedListening, listeningToMedia, listeningDayLabel, listeningTime } from '@/lib/listeningHistory'
import TrackRow from '@/components/TrackRow.vue'

const player = usePlayerStore()
const library = useLibraryStore()
const nav = useNavStore()

const recommended = ref<PlaylistInfo[]>([])
const toplists = ref<PlaylistInfo[]>([])
const biliHot = ref<MediaItem[]>([])
const neHotSongs = ref<MediaItem[]>([])
const loadingNe = ref(false)
const loadingBili = ref(false)
const neError = ref('')
const biliError = ref('')
const hour = new Date().getHours()
const greeting = hour < 5 ? '夜深了，让极光陪你' : hour < 11 ? '早上好' : hour < 14 ? '中午好' : hour < 18 ? '下午好' : '晚上好'
const today = new Date().toLocaleDateString('zh-CN', { month: 'long', day: 'numeric', weekday: 'long' })

const recentTracks = computed(() => [...library.tracks].filter((t) => t.lastPlayedAt).sort((a, b) => (b.lastPlayedAt ?? 0) - (a.lastPlayedAt ?? 0)).slice(0, 6))
const recentItems = computed<MediaItem[]>(() => recentTracks.value.map((t) => library.trackToItem(t)))
const recentHistory = computed(() => countedListening(library.listeningHistory).slice(0, 4))
const historyCount = computed(() => countedListening(library.listeningHistory).length)
// Journal stores only remote URLs or null. Reuse current library cover for local items so
// embedded data URIs are never duplicated in SQLite or loaded en masse into the Home DOM.
function historyCover(row: (typeof recentHistory.value)[number]): string | null {
  if (row.source === 'local') {
    const t = row.kind === 'video' ? library.videos.find((x) => x.id === row.itemId) : library.tracks.find((x) => x.id === row.itemId)
    return (t as { cover?: string | null } | undefined)?.cover ?? null
  }
  return row.coverUrl ?? null
}
function playHistory(row: (typeof recentHistory.value)[number]) {
  if (row.source === 'local') {
    if (row.kind === 'video') { const v = library.videos.find((x) => x.id === row.itemId); if (v) { void player.playItem(library.videoToItem(v)); return } }
    else { const t = library.tracks.find((x) => x.id === row.itemId); if (t) { void player.playItem(library.trackToItem(t)); return } }
    player.toast('这条本地记录的文件已不在曲库中', 'info'); return
  }
  void player.playItem(listeningToMedia(row))
}
const albums = computed(() => library.albums.slice(0, 12))
const heroItems = computed<MediaItem[]>(() => {
  // A mix of sources for the "one soundfield" hero shuffle: recent local, hot NetEase, popular Bilibili.
  return [...recentItems.value, ...neHotSongs.value.slice(0, 10), ...biliHot.value.slice(0, 8)]
})
const continueItem = computed(() => recentItems.value[0] ?? null)
const hasContent = computed(() => library.hasLocal || recommended.value.length > 0 || toplists.value.length > 0 || biliHot.value.length > 0)

async function loadOnline() {
  if (!isTauri()) return
  loadingNe.value = true; loadingBili.value = true
  const [rec, top, hot, pop] = await Promise.allSettled([api.neRecommended(), api.neToplist(), api.neHotSearch(), api.biliPopular(12)])
  if (rec.status === 'fulfilled') recommended.value = rec.value
  if (top.status === 'fulfilled') toplists.value = top.value.slice(0, 8)
  if (hot.status === 'fulfilled' && hot.value.length) {
    // Grab a chart's first tracks as fresh picks (anonymous friendly).
    const chart = toplists.value.find((t) => t.name.includes('热歌')) ?? toplists.value[0]
    if (chart) { try { const [, tracks] = await api.nePlaylist(chart.id); neHotSongs.value = tracks.slice(0, 12) } catch (e) { neError.value = (e as Error).message } }
  }
  loadingNe.value = false
  if (pop.status === 'fulfilled') { biliHot.value = pop.value; biliError.value = '' } else { biliError.value = (pop as PromiseRejectedResult).reason?.message ?? '加载失败' }
  loadingBili.value = false
}
async function shuffleAll() {
  const pool = heroItems.value.length ? heroItems.value : library.tracks.map((t) => library.trackToItem(t))
  if (!pool.length) { player.toast('曲库还是空的，先添加音乐文件夹或登录在线声源', 'info'); return }
  const idx = Math.floor(Math.random() * pool.length)
  await player.playQueue(pool, idx)
  player.shuffle = true
}
async function addFolder() { const rep = await library.addFolders(); if (rep) player.toast(`扫描完成：新增 ${rep.audioAdded} 首音乐、${rep.videoAdded} 个视频`, 'success') }
function openHistory() { nav.openLocalHistory() }
function playItem(item: MediaItem) { void player.playItem(item) }
function playAll(items: MediaItem[], index = 0) { void player.playQueue(items, index) }
function enqueue(item: MediaItem) { player.enqueue([item], true) }
function openPlaylist(p: PlaylistInfo) { nav.go('netease'); import('@/stores/netease').then(({ useNeteaseStore }) => { const s = useNeteaseStore(); void s.openPlaylist(p.id) }) }
function openAlbum(a: { name: string; artist: string }) { nav.openLocalAlbum({ name: a.name, artist: a.artist }) }
onMounted(() => { void loadOnline(); if (isTauri()) void library.refreshHistory() })
</script>

<template>
  <div class="view home-view">
    <!-- Hero -->
    <section class="hero glass fade-up">
      <div class="hero-glow"></div>
      <div class="hero-copy">
        <div class="hero-eyebrow mono"><span class="dot-live"></span> AURORA SOUNDFIELD · {{ today }}</div>
        <h1>{{ greeting }}，<span class="gradient-text">欢迎来到 wplayer</span></h1>
        <p class="hero-sub">本地音乐与视频、网易云音乐、哔哩哔哩——三种声源在同一片极光下流转。按 <kbd>Ctrl K</kbd> 随时唤起全域搜索。</p>
        <div class="hero-actions">
          <button class="btn primary lg" @click="shuffleAll"><Shuffle :size="16" /> 一键漫游声场</button>
          <button class="btn lg" @click="playItem(continueItem!)" v-if="continueItem"><Play :size="16" fill="currentColor" /> 继续听 · {{ continueItem.title }}</button>
          <button class="btn lg" @click="addFolder"><FolderPlus :size="16" /> 添加本地文件夹</button>
        </div>
        <div class="hero-stats">
          <div class="stat" @click="nav.openLocalTab('songs')"><HardDrive :size="14" /><b>{{ library.tracks.length }}</b><span>首本地音乐</span></div>
          <div class="stat" @click="nav.openLocalTab('videos')"><MonitorPlay :size="14" /><b>{{ library.videos.length }}</b><span>个本地视频</span></div>
          <div class="stat"><Cloud :size="14" /><b>{{ recommended.length || '—' }}</b><span>张云推荐歌单</span></div>
          <div class="stat"><Tv :size="14" /><b>{{ biliHot.length || '—' }}</b><span>条 B 站热门</span></div>
        </div>
      </div>
      <div class="hero-visual" aria-hidden="true">
        <div class="orb orb-1"></div><div class="orb orb-2"></div><div class="orb orb-3"></div>
        <div class="vinyl">
          <div class="vinyl-ring"></div>
          <div class="vinyl-core"><AudioLines :size="44" /></div>
        </div>
        <div class="hero-eq"><i v-for="(v, i) in player.spectrum.slice(0, 32)" :key="i" :style="{ height: (8 + v * 92) + '%' }"></i></div>
      </div>
    </section>

    <!-- Durable listening journal: local and NetEase tracks plus local videos actually played. -->
    <section v-if="recentHistory.length" class="block fade-up listening-recent">
      <div class="section-head">
        <div><div class="eyebrow">LISTENING JOURNAL</div><h2><Clock3 :size="20" /> 最近听过的</h2></div>
        <button class="link-btn" @click="openHistory"><History :size="13" /> 全部播放记录 · {{ historyCount }}</button>
      </div>
      <div class="glass recent-list">
        <div v-for="r in recentHistory" :key="r.id" class="recent-row">
          <button class="rr-main" :title="'播放 ' + r.title" @click="playHistory(r)"><span class="rr-ico"><img v-if="historyCover(r)" :src="historyCover(r)!" alt="" loading="lazy" referrerpolicy="no-referrer" /><MonitorPlay v-else-if="r.kind === 'video'" :size="16" /><Music2 v-else :size="16" /></span><span class="rr-text"><b class="ellipsis">{{ r.title }}</b><small class="ellipsis">{{ r.subtitle || '未知歌手' }}</small></span><span class="rr-when mono">{{ listeningDayLabel(r.playedAt) }} {{ listeningTime(r.playedAt) }}</span><Play :size="14" fill="currentColor" /></button>
        </div>
      </div>
    </section>

    <!-- Local recent (quick access from current library) -->
    <section v-if="recentItems.length" class="block fade-up">
      <div class="section-head">
        <div><div class="eyebrow">JUMP BACK IN</div><h2><Clock3 :size="20" /> 最近播放</h2></div>
        <button class="link-btn" @click="playAll(recentItems)">播放全部 <Play :size="13" fill="currentColor" /></button>
      </div>
      <div class="card-grid">
        <MediaCard v-for="it in recentItems" :key="it.id" :item="it" :show-sub="true" @play="playItem" @add="enqueue" />
      </div>
    </section>

    <!-- Empty onboarding -->
    <section v-if="!library.hasLocal && !loadingNe && !loadingBili" class="onboard fade-up">
      <div class="onboard-card glass" @click="addFolder">
        <div class="ob-icon teal"><FolderPlus :size="24" /></div>
        <h3>导入本地曲库</h3>
        <p>选择音乐与视频文件夹，Rust 标签引擎会读取封面、专辑、歌手与音质，并建立 SQLite 曲库。</p>
        <span class="ob-cta">选择文件夹 <ChevronRight :size="14" /></span>
      </div>
      <div class="onboard-card glass" @click="nav.go('netease')">
        <div class="ob-icon rose"><Cloud :size="24" /></div>
        <h3>探索网易云音乐</h3>
        <p>搜索歌曲、浏览热歌榜单与推荐歌单，逐字歌词、翻译与罗马音实时对齐。</p>
        <span class="ob-cta">打开网易云 <ChevronRight :size="14" /></span>
      </div>
      <div class="onboard-card glass" @click="nav.go('bilibili')">
        <div class="ob-icon cyan"><Tv :size="24" /></div>
        <h3>刷哔哩哔哩热门</h3>
        <p>在极光影院里观看热门视频，弹幕、字幕、画中画与全屏沉浸一应俱全。</p>
        <span class="ob-cta">打开哔哩哔哩 <ChevronRight :size="14" /></span>
      </div>
    </section>

    <!-- NetEase recommendations -->
    <section class="block fade-up" v-if="isTauri() && (recommended.length > 0 || loadingNe)">
      <div class="section-head">
        <div><div class="eyebrow">NETEASE CLOUD MUSIC</div><h2><Cloud :size="20" class="rose" /> 网易云 · 为你推荐</h2></div>
        <button class="link-btn" @click="nav.go('netease')">进入网易云 <ArrowUpRight :size="14" /></button>
      </div>
      <div v-if="loadingNe && recommended.length === 0" class="card-grid"><div v-for="i in 6" :key="i" class="skeleton sk-card"></div></div>
      <div v-else class="card-grid">
        <MediaCard v-for="p in recommended.slice(0, 6)" :key="p.id"  :item="{ id: 'ne:pl:' + p.id, source: 'netease', kind: 'audio', title: p.name, subtitle: p.creator, coverUrl: p.coverUrl, durationMs: 0, badges: [p.trackCount + ' 首'], nativeId: String(p.id) } as any" @play="openPlaylist(p)" @add="openPlaylist(p)" />
      </div>
    </section>

    <!-- NetEase hot songs -->
    <section class="block fade-up" v-if="neHotSongs.length > 0">
      <div class="section-head">
        <div><div class="eyebrow">TRENDING NOW</div><h2><Sparkles :size="20" class="teal" /> 网易云 · 热歌精选</h2></div>
        <button class="link-btn" @click="playAll(neHotSongs)"><Play :size="13" fill="currentColor" /> 播放全部</button>
      </div>
      <div class="two-col">
        <div class="glass list-card">
          <TrackRow v-for="(s, i) in neHotSongs.slice(0, 6)" :key="s.id" :item="s" :index="i" show-cover @play="playItem" @add="enqueue" />
        </div>
        <div class="glass list-card">
          <TrackRow v-for="(s, i) in neHotSongs.slice(6, 12)" :key="s.id" :item="s" :index="i + 6" show-cover @play="playItem" @add="enqueue" />
        </div>
      </div>
    </section>

    <!-- Bilibili hot -->
    <section class="block fade-up" v-if="isTauri() && (biliHot.length > 0 || loadingBili)">
      <div class="section-head">
        <div><div class="eyebrow">BILIBILI POPULAR</div><h2><Tv :size="20" class="cyan" /> 哔哩哔哩 · 热门</h2></div>
        <button class="link-btn" @click="nav.go('bilibili')">进入哔哩哔哩 <ArrowUpRight :size="14" /></button>
      </div>
      <div v-if="loadingBili && biliHot.length === 0" class="video-grid"><div v-for="i in 4" :key="i" class="skeleton sk-video"></div></div>
      <div v-else class="video-grid">
        <MediaCard v-for="v in biliHot.slice(0, 8)" :key="v.id" :item="v" compact @play="playItem" @add="enqueue" />
      </div>
    </section>

    <!-- Local albums -->
    <section class="block fade-up" v-if="albums.length > 0">
      <div class="section-head">
        <div><div class="eyebrow">ON THIS DEVICE</div><h2><Disc3 :size="20" class="violet" /> 本地专辑</h2></div>
        <button class="link-btn" @click="nav.openLocalTab('songs')">全部本地音乐 <ArrowUpRight :size="14" /></button>
      </div>
      <div class="card-grid wide">
        <div v-for="a in albums.slice(0, 6)" :key="a.name + a.artist" class="album-tile glass" @click="openAlbum(a)">
          <div class="album-cover">
            <img v-if="a.cover" :src="a.cover" alt="" />
            <div v-else class="art-fallback"><Disc3 :size="34" /></div>
          </div>
          <div class="album-meta"><div class="ellipsis album-name">{{ a.name }}</div><div class="ellipsis muted album-artist">{{ a.artist }} · {{ a.trackCount }} 首</div></div>
        </div>
      </div>
    </section>

    <footer class="home-foot">
      <div class="foot-line"><b>WPlayer</b> · 极光声场 · 用 Rust 打造的统一播放器</div>
      <div class="muted tiny">本地优先 · 无遥测 · 开源 MIT OR Apache-2.0 · 数据来自各在线平台公开接口</div>
    </footer>
  </div>
</template>

<style scoped>
.home-view { height: 100%; overflow-y: auto; padding: 8px 30px 40px 18px; }
.hero { position: relative; display: flex; align-items: stretch; gap: 20px; padding: 34px 38px; border-radius: 32px; overflow: hidden; margin-top: 6px; min-height: 262px; }
.hero-glow { position: absolute; inset: 0; background: radial-gradient(60% 120% at 85% 50%, color-mix(in srgb, var(--accent-b) 26%, transparent), transparent 70%), radial-gradient(40% 90% at 0% 100%, color-mix(in srgb, var(--accent-a) 16%, transparent), transparent 70%); pointer-events: none; }
.hero-copy { position: relative; z-index: 2; flex: 1; min-width: 0; max-width: 720px; }
.hero-eyebrow { display: inline-flex; align-items: center; gap: 8px; font-size: 10.5px; letter-spacing: 0.2em; color: var(--text-low); margin-bottom: 12px; }
.dot-live { width: 7px; height: 7px; border-radius: 50%; background: var(--accent-a); box-shadow: 0 0 10px var(--accent-a); animation: pulse 1.8s infinite; }
@keyframes pulse { 50% { opacity: 0.4; } }
.hero h1 { margin: 0; font-size: clamp(26px, 3.2vw, 42px); font-weight: 750; letter-spacing: -0.03em; line-height: 1.18; }
.hero-sub { margin: 14px 0 0; font-size: 14px; line-height: 1.7; color: var(--text-mid); max-width: 560px; }
.hero-sub kbd { font-family: var(--font-mono); font-size: 11px; padding: 2px 7px; border-radius: 6px; background: var(--glass-2); border: 1px solid var(--glass-stroke); color: var(--text-hi); }
.hero-actions { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 22px; }
.btn.lg { height: 44px; padding: 0 20px; font-size: 14px; }
.hero-stats { display: flex; flex-wrap: wrap; gap: 10px 22px; margin-top: 24px; }
.stat { display: inline-flex; align-items: baseline; gap: 5px; font-size: 12.5px; color: var(--text-low); cursor: pointer; transition: color var(--dur-fast); }
.stat:hover { color: var(--text-hi); }
.stat :deep(svg) { align-self: center; color: var(--accent-a); }
.stat b { font-family: var(--font-mono); font-size: 17px; color: var(--text-hi); font-weight: 600; margin-left: 3px; }
.hero-visual { position: relative; width: 250px; flex-shrink: 0; display: grid; place-items: center; }
.orb { display: none; }
/* A static coherent glow replaces three animated blur layers: calmer and no repaint per frame. */
.hero-visual { background: radial-gradient(ellipse 48% 46% at 48% 48%, color-mix(in srgb, var(--accent-a) 26%, transparent), transparent 75%), radial-gradient(ellipse 55% 55% at 76% 68%, color-mix(in srgb, var(--accent-b) 23%, transparent), transparent 76%); }
@keyframes float { 50% { transform: translate(10px, -12px) scale(1.08); } }
.vinyl { position: relative; width: 176px; height: 176px; border-radius: 50%; background: radial-gradient(circle, #0b0e1c 0 21%, #26314e 21.5% 22%, #0e1322 22.5% 45%, #1b233c 45.5% 46%, #0b0f1e 46.5% 100%); box-shadow: 0 20px 46px -16px rgba(0,0,0,0.72), inset 0 0 0 1px rgba(255,255,255,0.08); display: grid; place-items: center; }
.vinyl-ring { position: absolute; inset: 10px; border-radius: 50%; border: 1px dashed rgba(255,255,255,0.1); }
.vinyl-core { width: 72px; height: 72px; border-radius: 50%; display: grid; place-items: center; background: linear-gradient(135deg, var(--accent-a), var(--accent-b)); color: #050a14; box-shadow: 0 0 34px -4px var(--accent-b); }
.hero-eq { position: absolute; bottom: -6px; left: 50%; transform: translateX(-50%); display: flex; align-items: flex-end; gap: 3px; height: 34px; padding: 5px 12px; border-radius: 12px; background: rgba(8,10,22,0.55); backdrop-filter: blur(10px); border: 1px solid rgba(255,255,255,0.1); }
.hero-eq i { width: 3px; border-radius: 2px; background: linear-gradient(to top, var(--accent-a), var(--accent-b)); transition: height 80ms linear; }
.block { margin-top: 6px; }
.eyebrow { font-family: var(--font-mono); font-size: 10px; letter-spacing: 0.22em; color: var(--accent-a); margin-bottom: 4px; }
.rose { color: #ff7a94; } .teal { color: var(--accent-a); } .cyan { color: #5fd0ff; } .violet { color: var(--accent-b); }
.link-btn { display: inline-flex; align-items: center; gap: 6px; font-size: 12.5px; font-weight: 600; color: var(--text-mid); padding: 6px 12px; border-radius: 99px; transition: all var(--dur-fast); }
.link-btn:hover { background: var(--glass-2); color: var(--text-hi); }
.card-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(168px, 1fr)); gap: 20px 18px; }
.card-grid.wide { grid-template-columns: repeat(auto-fill, minmax(280px, 1fr)); gap: 14px; }
.sk-card { aspect-ratio: 1 / 1.24; border-radius: 20px; }
.sk-video { aspect-ratio: 16/10; border-radius: 18px; }
.onboard { display: grid; grid-template-columns: repeat(3, 1fr); gap: 16px; margin-top: 24px; }
.onboard-card { padding: 24px; border-radius: 24px; cursor: pointer; transition: transform var(--dur-med) var(--ease-out), border-color var(--dur-fast), background var(--dur-fast); }
.onboard-card:hover { transform: translateY(-4px); border-color: var(--glass-stroke-strong); background: var(--glass-2); }
.ob-icon { width: 50px; height: 50px; border-radius: 16px; display: grid; place-items: center; margin-bottom: 14px; }
.ob-icon.teal { background: color-mix(in srgb, var(--accent-a) 16%, transparent); color: var(--accent-a); }
.ob-icon.rose { background: rgba(255,110,150,0.14); color: #ff7a94; }
.ob-icon.cyan { background: rgba(80,200,255,0.14); color: #5fd0ff; }
.onboard-card h3 { margin: 0 0 6px; font-size: 17px; font-weight: 680; }
.onboard-card p { margin: 0 0 14px; font-size: 12.5px; line-height: 1.7; color: var(--text-mid); }
.ob-cta { display: inline-flex; align-items: center; gap: 4px; font-size: 12.5px; font-weight: 650; color: var(--accent-a); }
.two-col { display: grid; grid-template-columns: 1fr 1fr; gap: 16px; }
.list-card { padding: 10px; border-radius: 24px; }
.video-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(228px, 1fr)); gap: 18px; }
.album-tile { display: flex; align-items: center; gap: 14px; padding: 10px; border-radius: 18px; cursor: pointer; transition: background var(--dur-fast), transform var(--dur-fast); }
.album-tile:hover { background: var(--glass-2); transform: translateY(-2px); }
.album-cover { width: 62px; height: 62px; border-radius: 12px; overflow: hidden; flex-shrink: 0; background: linear-gradient(140deg, color-mix(in srgb, var(--accent-a) 26%, #111), color-mix(in srgb, var(--accent-b) 28%, #111)); }
.album-cover img { width: 100%; height: 100%; object-fit: cover; }
.art-fallback { width: 100%; height: 100%; display: grid; place-items: center; color: rgba(255,255,255,0.8); }
.album-meta { min-width: 0; }
.album-name { font-size: 14px; font-weight: 650; }
.album-artist { font-size: 12px; margin-top: 3px; }
.listening-recent { margin-top: 22px; }
.recent-list { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 4px 10px; padding: 10px; border-radius: 24px; }
.recent-row { min-width: 0; }
.rr-main { display: flex; align-items: center; gap: 10px; width: 100%; min-width: 0; padding: 8px 10px; border-radius: 14px; text-align: left; color: var(--text-mid); transition: background var(--dur-fast), color var(--dur-fast); }
.rr-main:hover { background: var(--glass-2); color: var(--text-hi); }
.rr-ico { width: 34px; height: 34px; flex: 0 0 34px; display: grid; place-items: center; border-radius: 10px; overflow: hidden; background: var(--glass-2); color: var(--accent-a); }
.rr-ico img { width: 100%; height: 100%; object-fit: cover; }
.rr-text { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
.rr-text b { font-size: 12.5px; font-weight: 620; color: var(--text-hi); }
.rr-text small { font-size: 11px; color: var(--text-low); }
.rr-when { font-size: 10.5px; color: var(--text-low); white-space: nowrap; }
@media (max-width: 1050px) { .recent-list { grid-template-columns: 1fr; } .rr-when { display: none; } }
.home-foot { margin-top: 46px; text-align: center; padding: 22px 0 6px; border-top: 1px solid var(--glass-stroke); font-size: 12.5px; color: var(--text-low); }
.foot-line { margin-bottom: 4px; color: var(--text-mid); }
.tiny { font-size: 11px; }
@media (max-width: 1250px) { .hero-visual { display: none; } .onboard { grid-template-columns: 1fr; } }
@media (max-width: 1050px) { .two-col { grid-template-columns: 1fr; } }
</style>
