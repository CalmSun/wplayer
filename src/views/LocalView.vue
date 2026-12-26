<script setup lang="ts">
import { computed, onBeforeUnmount, onDeactivated, onMounted, ref, watch } from 'vue'
import { FolderPlus, RefreshCw, Search, Play, Shuffle, ListMusic, HardDrive, Music2, Disc3, Users, MonitorPlay, LoaderCircle, ChevronDown, Clock3, FileAudio, Trash2, X, History, RotateCcw } from 'lucide-vue-next'
import { useLibraryStore } from '@/stores/library'
import { usePlayerStore } from '@/stores/player'
import { useNavStore, type LocalLibraryTab } from '@/stores/nav'
import { api, isTauri, type ListeningEntry, type MediaItem, type Track } from '@/api'
import { countedListening, listeningPlayable, listeningDayLabel, listeningTime, listeningSummary } from '@/lib/listeningHistory'
import TrackRow from '@/components/TrackRow.vue'
import { formatVideoResumeTime, videoResumePositionMs } from '@/lib/videoProgress'

const library = useLibraryStore()
const player = usePlayerStore()
const nav = useNavStore()
const tab = ref<LocalLibraryTab>('songs')
const query = ref('')
const sortBy = ref<'title' | 'artist' | 'album' | 'duration' | 'added'>('artist')
const selectedAlbum = ref<{ name: string; artist: string } | null>(null)

const filteredTracks = computed(() => {
  const q = query.value.trim().toLowerCase()
  let list = library.tracks.filter((t) => !q || t.title.toLowerCase().includes(q) || t.artist.toLowerCase().includes(q) || t.album.toLowerCase().includes(q))
  if (selectedAlbum.value) list = list.filter((t) => t.album === selectedAlbum.value!.name && t.artist === selectedAlbum.value!.artist)
  const s = [...list]
  switch (sortBy.value) {
    case 'title': s.sort((a, b) => a.title.localeCompare(b.title, 'zh')); break
    case 'album': s.sort((a, b) => (a.album || '').localeCompare(b.album || '', 'zh') || (a.trackNo ?? 0) - (b.trackNo ?? 0)); break
    case 'duration': s.sort((a, b) => b.durationMs - a.durationMs); break
    case 'added': s.sort((a, b) => b.addedAt - a.addedAt); break
    default: s.sort((a, b) => a.artist.localeCompare(b.artist, 'zh') || (a.album || '').localeCompare(b.album || '', 'zh') || (a.trackNo ?? 0) - (b.trackNo ?? 0))
  }
  return s
})
const filteredVideos = computed(() => { const q = query.value.trim().toLowerCase(); return library.videos.filter((v) => !q || v.title.toLowerCase().includes(q)) })
function videoResumeMs(v: { id: string; durationMs?: number }): number { return videoResumePositionMs(player.videoProgress[v.id], v.durationMs || 0) }
function videoResumePct(v: { id: string; durationMs?: number }): number { const dur = v.durationMs || player.videoProgress[v.id]?.durationMs || 0; const ms = videoResumeMs(v); return ms > 0 && dur > 0 ? Math.max(1, Math.min(100, Math.round(ms / dur * 100))) : 0 }
const totalDuration = computed(() => library.tracks.reduce((a, b) => a + b.durationMs, 0))
const totalSize = computed(() => library.tracks.reduce((a, b) => a + b.fileSize, 0) + library.videos.reduce((a, b) => a + b.fileSize, 0))
const fmtSize = (n: number) => n > 1e9 ? (n / 1e9).toFixed(1) + ' GB' : (n / 1e6).toFixed(0) + ' MB'
const fmtDur = (ms: number) => { const m = Math.round(ms / 60000); return m >= 60 ? Math.floor(m / 60) + ' 小时 ' + (m % 60) + ' 分钟' : m + ' 分钟' }

function trackItem(t: Track): MediaItem { return library.trackToItem(t) }
function playTrack(t: Track) { const list = filteredTracks.value.map(trackItem); const i = list.findIndex((x) => x.id === t.id); void player.playQueue(list, i >= 0 ? i : 0) }
function playAll() { const list = filteredTracks.value.map(trackItem); if (list.length) void player.playQueue(list, 0) }
function shuffleAll() { const list = filteredTracks.value.map(trackItem); if (!list.length) return; void player.playQueue(list, Math.floor(Math.random() * list.length)); player.shuffle = true }
function addNext(t: Track) { player.enqueue([trackItem(t)], true) }
function enqueueAll() { player.enqueue(filteredTracks.value.map(trackItem)); }
async function addFolders() { const rep = await library.addFolders(); if (rep) player.toast(`扫描完成：新增 ${rep.audioAdded} 首音乐、${rep.videoAdded} 个视频，跳过 ${rep.skipped} 个`, 'success') }
async function rescan() { const rep = await library.scan(); if (rep) player.toast(`曲库已同步：新增 ${rep.audioAdded + rep.videoAdded}，移除 ${rep.removed}`, 'success') }
function openAlbum(a: { name: string; artist: string }) { selectedAlbum.value = a; tab.value = 'songs'; query.value = '' }
// Choosing an artist from the Artists tab starts a new library view. An album filter left from an earlier
// visit would otherwise be combined with the artist's name and hide every song outside that album.
function openArtist(name: string) { selectedAlbum.value = null; query.value = name; tab.value = 'songs' }
function playVideo(v: any) { void player.playItem(library.videoToItem(v)) }
function fmtTime(ms: number) { const s = Math.floor(ms / 1000); return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0') }

// ── Local listening journal (qualified native plays) ───────────────────────
const historyRows = computed(() => countedListening(library.listeningHistory))
const historySummary = computed(() => listeningSummary(library.listeningHistory))
const historyKind = ref<'all' | 'audio' | 'video' | 'netease'>('all')
const historyLimit = ref(40)
const historyGroups = computed(() => {
  const q = query.value.trim().toLowerCase()
  const rows = historyRows.value.filter((r) => {
    if (historyKind.value === 'netease' ? r.source !== 'netease' : historyKind.value !== 'all' && r.kind !== historyKind.value) return false
    if (!q) return true
    return [r.title, r.subtitle, r.album ?? '', r.source === 'local' ? '本地' : r.source === 'netease' ? '网易云' : 'B站'].some((s) => s.toLowerCase().includes(q))
  })
  const groups: { label: string; rows: ListeningEntry[] }[] = []
  for (const r of rows) {
    const label = listeningDayLabel(r.playedAt)
    let g = groups[groups.length - 1]
    if (!g || g.label !== label) { g = { label, rows: [] }; groups.push(g) }
    g.rows.push(r)
  }
  return groups
})
const historyFlat = computed(() => historyGroups.value.flatMap((g) => g.rows))
const historyShown = computed(() => historyFlat.value.slice(0, historyLimit.value))
const historyShownIds = computed(() => new Set(historyShown.value.map((r) => r.id)))
const historyVisibleGroups = computed(() => historyGroups.value.map((g) => ({ label: g.label, rows: g.rows.filter((r) => historyShownIds.value.has(r.id)) })).filter((g) => g.rows.length))
watch([query, historyKind], () => { historyLimit.value = 40 })
function historyCover(r: ListeningEntry): string | null {
  if (r.source === 'local') return library.tracks.find((t) => t.id === r.itemId)?.cover ?? null
  return r.coverUrl ?? null
}
function sourceLabel(r: ListeningEntry): string { return r.source === 'local' ? '本地' : r.source === 'netease' ? '网易云' : 'B站' }
function historyPlayable(row: ListeningEntry): MediaItem | null {
  if (row.source === 'local') {
    // Local journal snapshots may be audio or video; resolve each against its actual library table.
    if (row.kind === 'video') { const v = library.videos.find((x) => x.id === row.itemId); return v ? library.videoToItem(v) : null }
    const t = library.tracks.find((x) => x.id === row.itemId); return t ? library.trackToItem(t) : null
  }
  return listeningPlayable(row, () => null)
}
function replayHistory(row: ListeningEntry) {
  const item = historyPlayable(row)
  if (!item) { player.toast(row.kind === 'video' ? '这条本地视频已不在曲库中，无法重播' : '这条本地歌曲已不在曲库中，无法重播', 'info'); return }
  void player.playItem(item)
}
function replayHistoryAll() {
  const list: MediaItem[] = []; const seen = new Set<string>()
  for (const r of historyFlat.value) { const item = historyPlayable(r); if (item && !seen.has(r.source + ':' + r.itemId)) { seen.add(r.source + ':' + r.itemId); list.push(item) } }
  if (list.length) void player.playQueue(list, 0)
  else player.toast('暂无可重播的曲目', 'info')
}
const historyConfirmClear = ref(false)
let confirmTimer = 0
function resetHistoryConfirm() {
  historyConfirmClear.value = false
  window.clearTimeout(confirmTimer)
  confirmTimer = 0
}
watch(tab, resetHistoryConfirm)
// LocalView is cached by keep-alive. Leaving for another page must revoke the destructive confirmation even
// though the selected history tab stays mounted for when the user comes back.
onDeactivated(resetHistoryConfirm)
async function clearHistory() {
  if (!historyConfirmClear.value) {
    historyConfirmClear.value = true
    window.clearTimeout(confirmTimer)
    confirmTimer = window.setTimeout(() => { historyConfirmClear.value = false; confirmTimer = 0 }, 4000)
    return
  }
  resetHistoryConfirm(); await library.clearHistory()
  if (!library.historyError) player.toast('播放记录已清空；曲库歌曲和累计计数未改变', 'info')
}
function openHistoryFromHome() { tab.value = 'history'; query.value = ''; historyKind.value = 'all'; historyLimit.value = 40; void library.refreshHistory() }
// A router-driven first visit mounts this view after Home has already made its request. Consume the
// sticky request once on mount; an ordinary visit starts with counter 0 and keeps the default songs tab.
watch(() => nav.localHistorySeed, () => { if (nav.view === 'local' && nav.consumeLocalHistoryRequest()) openHistoryFromHome() }, { immediate: true })
// Home album tiles hand over the chosen identity through the store as well. Apply it when this view first
// mounts or is cached, and ignore ordinary visits because no album is pending.
watch(() => nav.localAlbumSeed, () => { if (nav.view !== 'local') return; const album = nav.consumeLocalAlbumRequest(); if (album) openAlbum(album) }, { immediate: true })
// Home statistics and "all local music" shortcuts can request a concrete tab (notably videos). Each request
// starts a clean unfiltered view so a previously selected album or search cannot hide the requested list.
watch(() => nav.localTabSeed, () => {
  if (nav.view !== 'local') return
  const requested = nav.consumeLocalTabRequest()
  if (!requested) return
  selectedAlbum.value = null; query.value = ''
  if (requested === 'history') openHistoryFromHome()
  else tab.value = requested
}, { immediate: true })
// Player.initPlaybackHistory listens to the native wplayer:history-changed event and refreshes
// library history/counters. LocalView only needs to react when it becomes visible.
watch(tab, (value) => { if (value === 'history' && isTauri()) void library.refreshHistory() })
onMounted(() => { if (isTauri()) void library.refreshHistory() })
onBeforeUnmount(resetHistoryConfirm)
</script>

<template>
  <div class="view local-view">
    <header class="page-head">
      <div>
        <div class="eyebrow mono">LOCAL LIBRARY</div>
        <h1>本地曲库 <span class="count-pill mono">{{ library.tracks.length + library.videos.length }}</span></h1>
        <p class="muted desc">你的私人收藏，完全离线可用 · {{ fmtDur(totalDuration) }} 音乐 · {{ fmtSize(totalSize) }} 磁盘占用</p>
      </div>
      <div class="row gap-8">
        <button class="btn" @click="rescan" :disabled="library.scanning"><LoaderCircle v-if="library.scanning" :size="15" class="spin" /><RefreshCw v-else :size="15" /> 重新扫描</button>
        <button class="btn primary" @click="addFolders"><FolderPlus :size="15" /> 添加文件夹</button>
      </div>
    </header>

    <!-- Folder chips -->
    <div v-if="library.folders.length" class="folders">
      <span class="folder-label muted"><HardDrive :size="13" /> 已监视文件夹</span>
      <span v-for="f in library.folders" :key="f" class="folder-chip mono" :title="f">{{ f }}</span>
    </div>

    <!-- Toolbar -->
    <div class="toolbar glass">
      <div class="tabs">
        <button class="tab" :class="{ on: tab === 'songs' }" @click="tab = 'songs'"><Music2 :size="15" /> 歌曲 <span class="n">{{ library.tracks.length }}</span></button>
        <button class="tab" :class="{ on: tab === 'albums' }" @click="tab = 'albums'"><Disc3 :size="15" /> 专辑 <span class="n">{{ library.albums.length }}</span></button>
        <button class="tab" :class="{ on: tab === 'artists' }" @click="tab = 'artists'"><Users :size="15" /> 艺术家 <span class="n">{{ library.artists.length }}</span></button>
        <button class="tab" :class="{ on: tab === 'videos' }" @click="tab = 'videos'"><MonitorPlay :size="15" /> 视频 <span class="n">{{ library.videos.length }}</span></button>
        <button class="tab" :class="{ on: tab === 'history' }" @click="tab = 'history'"><History :size="15" /> 播放记录 <span class="n">{{ historyRows.length }}</span></button>
      </div>
      <div class="grow"></div>
      <div class="search-box"><Search :size="15" /><input v-model="query" placeholder="筛选本地曲目…" spellcheck="false" /><button v-if="query" @click="query = ''"><X :size="14" /></button></div>
      <div v-if="tab === 'songs'" class="sort-box">
        <Clock3 :size="14" />
        <select v-model="sortBy"><option value="artist">按艺术家</option><option value="title">按标题</option><option value="album">按专辑</option><option value="duration">按时长</option><option value="added">按添加时间</option></select>
        <ChevronDown :size="13" class="sel-arrow" />
      </div>
    </div>

    <!-- Empty -->
    <div v-if="!library.hasLocal" class="empty big-empty">
      <div class="empty-icon"><FolderPlus :size="32" /></div>
      <h3>曲库还是空的</h3>
      <p>选择一个包含音乐或视频的文件夹，WPlayer 会用 Rust 的标签引擎扫描 MP3、FLAC、WAV、OGG、M4A 等音频，以及 MP4、MKV、WebM、MOV 等视频，并把它们收纳进本地 SQLite 曲库。你的文件不会被上传或修改。</p>
      <button class="btn primary" @click="addFolders"><FolderPlus :size="15" /> 选择文件夹</button>
      <p class="hint muted">也支持拖入文件夹或直接粘贴路径到设置页的曲库目录。</p>
    </div>

    <template v-else>
      <!-- Songs -->
      <template v-if="tab === 'songs'">
        <div class="list-bar">
          <div class="row gap-8">
            <button class="btn primary sm" @click="playAll"><Play :size="14" fill="currentColor" /> 播放全部</button>
            <button class="btn sm" @click="shuffleAll"><Shuffle :size="14" /> 随机播放</button>
            <button class="btn sm" @click="enqueueAll"><ListMusic :size="14" /> 加入队列</button>
          </div>
          <div v-if="selectedAlbum" class="album-filter"><Disc3 :size="14" /> {{ selectedAlbum.artist }} · {{ selectedAlbum.name }} <button @click="selectedAlbum = null"><X :size="13" /></button></div>
          <span class="muted count-text">{{ filteredTracks.length }} 首 · {{ fmtDur(filteredTracks.reduce((a, b) => a + b.durationMs, 0)) }}</span>
        </div>
        <div class="glass list-card">
          <div class="list-head"><span class="h-idx">#</span><span class="h-cover"></span><span class="grow">标题 / 艺术家</span><span class="h-album">专辑</span><span class="h-actions"></span><span class="h-dur">时长</span></div>
          <TrackRow v-for="(t, i) in filteredTracks" :key="t.id" :item="trackItem(t)" :index="i" show-cover show-album @play="playTrack(t)" @add="addNext(t)" />
          <div v-if="filteredTracks.length === 0" class="empty small"><Music2 :size="26" /><p>没有匹配「{{ query }}」的歌曲</p></div>
        </div>
      </template>

      <!-- Albums -->
      <div v-else-if="tab === 'albums'" class="album-grid">
        <div v-for="a in library.albums" :key="a.name + a.artist" class="album-card" @click="openAlbum({ name: a.name, artist: a.artist })">
          <div class="album-art">
            <img v-if="a.cover" :src="a.cover" alt="" loading="lazy" />
            <div v-else class="art-fallback"><Disc3 :size="40" /></div>
            <span class="play-orb"><Play :size="20" fill="currentColor" style="margin-left:2px" /></span>
          </div>
          <div class="album-name ellipsis">{{ a.name }}</div>
          <div class="album-sub ellipsis muted">{{ a.artist }} · {{ a.trackCount }} 首<span v-if="a.year"> · {{ a.year }}</span></div>
        </div>
      </div>

      <!-- Artists -->
      <div v-else-if="tab === 'artists'" class="artist-grid">
        <div v-for="a in library.artists" :key="a.name" class="artist-card glass" @click="openArtist(a.name)">
          <div class="artist-avatar">
            <img v-if="a.cover" :src="a.cover" alt="" loading="lazy" />
            <span v-else>{{ a.name.slice(0, 1) }}</span>
          </div>
          <div class="grow" style="min-width:0"><div class="artist-name ellipsis">{{ a.name }}</div><div class="muted artist-sub">{{ a.trackCount }} 首歌曲 · {{ a.albumCount }} 张专辑</div></div>
        </div>
      </div>

      <!-- Listening history: only qualified plays from the native engines, separate from local library contents. -->
      <template v-else-if="tab === 'history'">
        <div class="history-summary glass">
          <div class="hs-copy"><div class="eyebrow">LISTENING JOURNAL</div><h3>听过的声音，留在这里</h3><p class="muted">只记录实际播放达到时长的本地/网易云歌曲与有画面的本地视频；在线视频不计入。记录保存在本机，不等同于网易云听歌排行。</p></div>
          <div class="hs-stats"><div><b>{{ historySummary.sessions }}</b><span>播放记录</span></div><div><b>{{ historySummary.unique }}</b><span>不同曲目</span></div><div><b>{{ historySummary.days }}</b><span>记录天数</span></div></div>
        </div>
        <div class="list-bar history-tools">
          <div class="row gap-8 history-actions"><button class="btn primary sm" :disabled="!historyFlat.length" @click="replayHistoryAll"><RotateCcw :size="14" /> 重播列表</button><button class="btn sm" :disabled="library.historyLoading" @click="library.refreshHistory()"><RefreshCw :size="14" :class="{ spin: library.historyLoading }" /> 刷新记录</button><button class="btn sm history-clear" :class="{ danger: historyConfirmClear }" :disabled="!historyRows.length || library.historyLoading" @click="clearHistory"><Trash2 :size="14" /> {{ historyConfirmClear ? '再次点击确认清空' : '清空记录' }}</button></div>
          <div class="history-filter"><button :class="{ on: historyKind === 'all' }" @click="historyKind = 'all'">全部</button><button :class="{ on: historyKind === 'audio' }" @click="historyKind = 'audio'">歌曲</button><button :class="{ on: historyKind === 'video' }" @click="historyKind = 'video'">视频</button><button :class="{ on: historyKind === 'netease' }" @click="historyKind = 'netease'">网易云</button></div>
        </div>
        <div v-if="library.historyError" class="err-banner glass"><span>{{ library.historyError }}</span><button class="btn sm" @click="library.refreshHistory()"><RefreshCw :size="14" /> 重试</button></div>
        <div v-if="library.historyLoading && !library.listeningHistory.length" class="loading-row"><LoaderCircle :size="20" class="spin" /> 正在读取本机播放记录…</div>
        <div v-else-if="!historyRows.length" class="empty small"><div class="empty-icon"><History :size="28" /></div><h3>还没有合格的播放记录</h3><p>播放本地或网易云歌曲达到时长，或播放有画面的本地视频后，记录会自动出现在这里。切歌前暂停、打开失败或短暂试听不会计数。</p><button class="btn primary sm" @click="tab = 'songs'"><Music2 :size="14" /> 去听本地音乐</button></div>
        <div v-else-if="!historyFlat.length" class="empty small"><div class="empty-icon"><Search :size="26" /></div><h3>没有匹配的播放记录</h3><p>尝试其他关键词，或切回全部类型。</p><button class="btn sm" @click="query = ''; historyKind = 'all'"><X :size="14" /> 清除筛选</button></div>
        <template v-else>
          <div v-for="g in historyVisibleGroups" :key="g.label" class="history-day">
            <div class="history-day-head"><span>{{ g.label }}</span><i></i><span class="muted">{{ g.rows.length }} 条</span></div>
            <div class="glass history-card">
              <template v-for="r in g.rows" :key="r.id">
                <div class="history-row" :class="{ unavailable: r.source === 'local' && !historyPlayable(r) }">
                  <button class="hr-play" :title="historyPlayable(r) ? '重播 ' + r.title : '此本地文件已不在曲库中'" :disabled="!historyPlayable(r)" @click="replayHistory(r)"><img v-if="historyCover(r)" :src="historyCover(r)!" alt="" loading="lazy" referrerpolicy="no-referrer" /><MonitorPlay v-else-if="r.kind === 'video'" :size="22" /><Music2 v-else :size="22" /><span class="hr-play-mask"><Play :size="17" fill="currentColor" /></span></button>
                  <div class="hr-main"><div class="hr-title ellipsis" :title="r.title">{{ r.title }}</div><div class="hr-sub ellipsis"><span class="hr-kind">{{ sourceLabel(r) }} · {{ r.kind === 'video' ? '视频' : '歌曲' }}</span><span>{{ r.subtitle || '未知歌手' }}</span><span v-if="r.album" class="hr-album">· {{ r.album }}</span></div></div>
                  <div class="hr-when"><span class="mono">{{ listeningTime(r.playedAt) }}</span><small v-if="r.source === 'local' && !historyPlayable(r)">文件已不在曲库</small><small v-else-if="r.kind === 'video'">看到 {{ fmtTime(r.positionMs) }} / {{ fmtTime(r.durationMs) }}</small><small v-else>累计播放 {{ library.tracks.find((t) => t.id === r.itemId)?.playCount ?? 1 }} 次</small></div>
                  <button v-if="historyPlayable(r)" class="hr-replay" title="播放这一项" @click="replayHistory(r)"><RotateCcw :size="14" /> 重播</button>
                </div>
              </template>
            </div>
          </div>
          <div v-if="historyFlat.length > historyLimit" class="load-more-row"><span class="muted">已显示 {{ historyShown.length }} / {{ historyFlat.length }} 条</span><button class="btn sm" @click="historyLimit += 40"><ChevronDown :size="14" /> 显示更多 40 条</button></div>
        </template>
      </template>

      <!-- Videos -->
      <template v-else>
        <div class="list-bar"><div class="row gap-8"><button class="btn primary sm" @click="filteredVideos[0] && playVideo(filteredVideos[0])"><Play :size="14" fill="currentColor" /> 播放视频</button></div><span class="muted count-text">{{ filteredVideos.length }} 个视频</span></div>
        <div v-if="filteredVideos.length" class="video-grid">
          <div v-for="v in filteredVideos" :key="v.id" class="video-card glass" @dblclick="playVideo(v)">
            <div class="vc-thumb" @click="playVideo(v)">
              <MonitorPlay :size="40" />
              <span class="vc-format chip">{{ v.format }}</span>
              <span v-if="videoResumeMs(v) > 0" class="vc-resume mono" :title="'上次看到 ' + formatVideoResumeTime(videoResumeMs(v)) + ' · 点击继续播放'"><RotateCcw :size="11" /> 已看到 {{ formatVideoResumeTime(videoResumeMs(v)) }}</span>
              <span v-if="videoResumePct(v) > 0" class="vc-resume-track" aria-hidden="true"><i :style="{ width: videoResumePct(v) + '%' }"></i></span>
              <span v-if="v.durationMs" class="vc-dur mono">{{ fmtTime(v.durationMs) }}</span>
              <span class="vc-play"><Play :size="24" fill="currentColor" /></span>
            </div>
            <div class="vc-meta">
              <div class="vc-title ellipsis" :title="v.title">{{ v.title }}</div>
              <div class="vc-sub muted ellipsis">{{ fmtSize(v.fileSize) }} · {{ v.playCount ? '播放 ' + v.playCount + ' 次' : '尚未播放' }}</div>
              <div class="vc-path mono muted ellipsis" :title="v.filePath">{{ v.filePath }}</div>
            </div>
          </div>
        </div>
        <div v-else class="empty small"><MonitorPlay :size="26" /><p>文件夹里还没有本地视频（MP4 / MKV / WebM / MOV 等）</p></div>
      </template>
    </template>
  </div>
</template>

<style scoped>
.local-view { height: 100%; overflow-y: auto; padding: 10px 30px 40px 18px; }
.page-head { display: flex; align-items: flex-end; justify-content: space-between; gap: 16px; margin: 6px 4px 16px; flex-wrap: wrap; }
.eyebrow { font-family: var(--font-mono); font-size: 10.5px; letter-spacing: 0.22em; color: var(--accent-a); margin-bottom: 6px; }
.page-head h1 { margin: 0; font-size: 32px; font-weight: 760; letter-spacing: -0.025em; display: flex; align-items: center; gap: 12px; }
.count-pill { font-size: 13px; font-weight: 500; padding: 3px 11px; border-radius: 99px; background: var(--glass-2); border: 1px solid var(--glass-stroke); color: var(--text-mid); }
.desc { margin: 8px 0 0; font-size: 13px; }
.folders { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin: 0 4px 14px; font-size: 12px; }
.folder-label { display: inline-flex; align-items: center; gap: 5px; }
.folder-chip { padding: 3px 10px; border-radius: 99px; background: var(--glass-1); border: 1px solid var(--glass-stroke); color: var(--text-mid); max-width: 300px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 11px; }
.toolbar { display: flex; align-items: center; gap: 10px; padding: 8px 10px; border-radius: 20px; margin-bottom: 16px; flex-wrap: wrap; }
.tabs { display: flex; gap: 4px; }
.tab { display: inline-flex; align-items: center; gap: 6px; height: 36px; padding: 0 14px; border-radius: 12px; font-size: 13px; font-weight: 600; color: var(--text-low); transition: all var(--dur-fast); }
.tab:hover { color: var(--text-hi); background: var(--glass-1); }
.tab.on { color: var(--text-hi); background: linear-gradient(110deg, color-mix(in srgb, var(--accent-a) 20%, transparent), color-mix(in srgb, var(--accent-b) 14%, transparent)); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent-a) 26%, transparent); }
.tab .n { font-family: var(--font-mono); font-size: 11px; opacity: 0.65; }
.search-box { display: flex; align-items: center; gap: 7px; height: 36px; padding: 0 12px; border-radius: 12px; background: var(--glass-1); border: 1px solid var(--glass-stroke); color: var(--text-low); width: 220px; }
.search-box input { flex: 1; min-width: 0; background: transparent; border: none; outline: none; font-size: 13px; color: var(--text-hi); user-select: text; }
.search-box button { display: grid; place-items: center; color: var(--text-low); }
.sort-box { position: relative; display: flex; align-items: center; gap: 6px; height: 36px; padding: 0 10px 0 12px; border-radius: 12px; background: var(--glass-1); border: 1px solid var(--glass-stroke); color: var(--text-low); font-size: 12.5px; }
.sort-box select { appearance: none; background: transparent; border: none; outline: none; color: var(--text-mid); padding-right: 16px; cursor: pointer; font-size: 12.5px; }
.sort-box select option { background: #10162e; color: #eef; }
.sel-arrow { position: absolute; right: 8px; pointer-events: none; }
.big-empty { margin-top: 40px; padding: 64px 20px; }
.big-empty .empty-icon { width: 88px; height: 88px; border-radius: 28px; }
.big-empty h3 { font-size: 21px; }
.big-empty p { max-width: 520px; font-size: 13.5px; }
.big-empty .btn { margin-top: 6px; }
.hint { font-size: 12px !important; }
.list-bar { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 10px; flex-wrap: wrap; }
.count-text { font-size: 12.5px; }
.album-filter { display: inline-flex; align-items: center; gap: 6px; padding: 4px 10px; border-radius: 99px; background: color-mix(in srgb, var(--accent-a) 14%, transparent); color: var(--accent-a); font-size: 12px; }
.list-card { border-radius: 24px; padding: 8px 6px 10px; }
.list-head { display: flex; align-items: center; gap: 12px; padding: 8px 12px 6px; font-size: 11px; letter-spacing: 0.08em; text-transform: uppercase; color: var(--text-faint); font-family: var(--font-mono); }
.h-idx { width: 30px; text-align: center; } .h-cover { width: 42px; } .h-album { width: 180px; } .h-actions { width: 96px; } .h-dur { width: 42px; text-align: right; }
.empty.small { padding: 34px 12px; font-size: 13px; }
.album-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(170px, 1fr)); gap: 24px 20px; }
.album-card { cursor: pointer; min-width: 0; }
.album-art { position: relative; aspect-ratio: 1; border-radius: 20px; overflow: hidden; background: var(--glass-1); box-shadow: 0 16px 36px -18px rgba(0,0,0,0.65); transition: transform 0.4s var(--ease-out), box-shadow 0.4s; }
.album-card:hover .album-art { transform: translateY(-5px); box-shadow: 0 26px 50px -20px color-mix(in srgb, var(--accent-b) 55%, rgba(0,0,0,0.7)); }
.album-art img { width: 100%; height: 100%; object-fit: cover; }
.art-fallback { width: 100%; height: 100%; display: grid; place-items: center; color: rgba(255,255,255,0.75); background: radial-gradient(circle at 30% 25%, color-mix(in srgb, var(--accent-a) 42%, #0c1124), color-mix(in srgb, var(--accent-b) 46%, #0c1124) 70%, #0a0e1e); }
.play-orb { position: absolute; right: 12px; bottom: 12px; width: 44px; height: 44px; border-radius: 50%; display: grid; place-items: center; color: #050a14; background: linear-gradient(135deg, var(--accent-a), var(--accent-b)); opacity: 0; transform: translateY(8px) scale(0.85); transition: all 0.35s var(--ease-spring); box-shadow: 0 10px 24px -6px rgba(0,0,0,0.6); }
.album-card:hover .play-orb { opacity: 1; transform: none; }
.album-name { margin-top: 12px; font-size: 14px; font-weight: 650; }
.album-sub { font-size: 12px; margin-top: 2px; }
.artist-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(240px, 1fr)); gap: 12px; }
.artist-card { display: flex; align-items: center; gap: 14px; padding: 12px 14px; border-radius: 18px; cursor: pointer; transition: transform var(--dur-fast), background var(--dur-fast); }
.artist-card:hover { transform: translateY(-2px); background: var(--glass-2); }
.artist-avatar { width: 50px; height: 50px; border-radius: 50%; overflow: hidden; flex-shrink: 0; display: grid; place-items: center; font-weight: 700; font-size: 19px; color: #fff; background: linear-gradient(135deg, color-mix(in srgb, var(--accent-a) 60%, #1a2244), color-mix(in srgb, var(--accent-b) 65%, #1a2244)); }
.artist-avatar img { width: 100%; height: 100%; object-fit: cover; }
.artist-name { font-size: 14px; font-weight: 650; }
.artist-sub { font-size: 12px; margin-top: 2px; }
.video-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(250px, 1fr)); gap: 16px; }
.video-card { border-radius: 20px; overflow: hidden; cursor: pointer; transition: transform var(--dur-med) var(--ease-out), background var(--dur-fast); }
.video-card:hover { transform: translateY(-3px); background: var(--glass-2); }
.vc-thumb { position: relative; aspect-ratio: 16/9; display: grid; place-items: center; background: radial-gradient(circle at 30% 30%, color-mix(in srgb, var(--accent-b) 45%, #0c1124), #0a0e1e 75%); color: rgba(255,255,255,0.7); }
.vc-format { position: absolute; left: 10px; top: 10px; }
.vc-dur { position: absolute; right: 10px; bottom: 10px; font-size: 11px; padding: 2px 7px; border-radius: 6px; background: rgba(0,0,0,0.6); color: #fff; }
.vc-play { position: absolute; width: 54px; height: 54px; border-radius: 50%; display: grid; place-items: center; color: #050a14; background: linear-gradient(135deg, var(--accent-a), var(--accent-b)); opacity: 0; transform: scale(0.8); transition: all 0.35s var(--ease-spring); padding-left: 3px; }
.video-card:hover .vc-play { opacity: 1; transform: none; }
.vc-meta { padding: 12px 14px 14px; }
.vc-title { font-size: 14px; font-weight: 650; }
.vc-sub { font-size: 12px; margin-top: 3px; }
.history-summary { display: flex; align-items: center; justify-content: space-between; gap: 20px; flex-wrap: wrap; padding: 18px 22px; margin-bottom: 12px; border-radius: 24px; }
.hs-copy { min-width: 240px; flex: 1 1 360px; }
.hs-copy h3 { margin: 0 0 6px; font-size: 20px; font-weight: 720; letter-spacing: -.01em; }
.hs-copy p { margin: 0; font-size: 12px; line-height: 1.75; max-width: 680px; }
.hs-stats { display: flex; gap: 12px; flex-wrap: wrap; }
.hs-stats > div { display: flex; flex-direction: column; align-items: center; min-width: 78px; gap: 3px; padding: 10px 14px; border-radius: 16px; background: var(--glass-1); border: 1px solid var(--glass-stroke); }
.hs-stats b { font-size: 22px; line-height: 1.15; font-weight: 740; color: var(--text-hi); font-variant-numeric: tabular-nums; }
.hs-stats span { font-size: 11px; color: var(--text-low); }
.history-tools { margin-bottom: 10px; gap: 10px; }
.history-actions { flex-wrap: wrap; gap: 8px; }
.history-clear.danger { color: #ffb1bb; border-color: rgba(255, 118, 135, .45); background: rgba(255, 100, 125, .12); }
.history-filter { display: flex; align-items: center; gap: 2px; padding: 3px; border-radius: 99px; background: var(--glass-1); border: 1px solid var(--glass-stroke); }
.history-filter button { padding: 4px 12px; border-radius: 99px; font-size: 12px; font-weight: 560; color: var(--text-low); transition: background var(--dur-fast), color var(--dur-fast); }
.history-filter button:hover, .history-filter button.on { background: var(--glass-3); color: var(--text-hi); }
.history-day { margin-bottom: 15px; }
.history-day-head { display: flex; align-items: center; gap: 9px; margin: 0 4px 7px; font-size: 12px; font-weight: 650; color: var(--text-mid); }
.history-day-head i { height: 1px; flex: 1; background: var(--glass-stroke); }
.history-day-head .muted { font-weight: 450; font-size: 11px; }
.history-card { border-radius: 22px; padding: 4px 8px; overflow: hidden; }
.history-row { display: flex; align-items: center; gap: 13px; min-height: 66px; padding: 8px 8px; border-radius: 14px; transition: background var(--dur-fast); }
.history-row:hover { background: var(--glass-2); }
.history-row.unavailable .hr-title { color: var(--text-low); }
.hr-play { position: relative; display: grid; place-items: center; width: 48px; height: 48px; flex: 0 0 48px; border-radius: 12px; overflow: hidden; color: rgba(255,255,255,.85); background: linear-gradient(140deg, color-mix(in srgb, var(--accent-a) 28%, #11182b), color-mix(in srgb, var(--accent-b) 26%, #0c1124)); }
.hr-play img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
.hr-play:disabled { opacity: .55; cursor: default; }
.hr-play-mask { position: absolute; inset: 0; display: grid; place-items: center; color: #fff; background: rgba(4, 8, 16, .46); opacity: 0; transition: opacity var(--dur-fast); }
.hr-play:hover:not(:disabled) .hr-play-mask { opacity: 1; }
.hr-main { flex: 1; min-width: 0; }
.hr-title { font-size: 14px; font-weight: 620; color: var(--text-hi); }
.hr-sub { display: flex; align-items: center; gap: 7px; flex-wrap: wrap; font-size: 11.5px; color: var(--text-low); margin-top: 5px; }
.hr-kind { padding: 1px 6px; border-radius: 5px; font-size: 10px; background: color-mix(in srgb, var(--accent-a) 12%, transparent); color: var(--accent-a); }
.hr-album { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 260px; }
.hr-when { display: flex; flex-direction: column; align-items: flex-end; flex: 0 0 auto; gap: 3px; font-size: 12px; color: var(--text-mid); }
.hr-when small { font-size: 10.5px; color: var(--text-low); white-space: nowrap; }
.hr-replay { display: inline-flex; align-items: center; gap: 5px; flex-shrink: 0; padding: 6px 10px; border-radius: 10px; font-size: 11.5px; color: var(--text-mid); transition: background var(--dur-fast), color var(--dur-fast); }
.hr-replay:hover { color: var(--text-hi); background: var(--glass-2); }
@media (max-width: 820px) { .hr-album, .hr-replay { display: none; } .hr-when { max-width: 100px; white-space: normal; } .hs-stats { width: 100%; } }
.vc-path { font-size: 10.5px; margin-top: 5px; opacity: 0.7; }

.vc-resume { position: absolute; left: 10px; top: 10px; z-index: 2; display: inline-flex; align-items: center; gap: 4px; font-size: 11px; padding: 3px 8px; border-radius: 6px; background: rgba(5,8,18,0.72); color: #ffe4c4; border: 1px solid rgba(255,196,128,0.38); backdrop-filter: blur(8px); }
.vc-resume-track { position: absolute; left: 0; right: 0; bottom: 0; height: 3px; z-index: 2; background: rgba(5,8,18,0.5); pointer-events: none; }
.vc-resume-track i { display: block; height: 100%; background: linear-gradient(90deg, #ffb86b, #ff7e5f); border-radius: 0 2px 2px 0; }
</style>
