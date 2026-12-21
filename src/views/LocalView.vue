<script setup lang="ts">
import { computed, ref } from 'vue'
import { FolderPlus, RefreshCw, Search, Play, Shuffle, ListMusic, HardDrive, Music2, Disc3, Users, MonitorPlay, LoaderCircle, ChevronDown, Clock3, FileAudio, Trash2, X } from 'lucide-vue-next'
import { useLibraryStore } from '@/stores/library'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'
import { api, isTauri, type MediaItem, type Track } from '@/api'
import TrackRow from '@/components/TrackRow.vue'

const library = useLibraryStore()
const player = usePlayerStore()
const nav = useNavStore()
const tab = ref<'songs' | 'albums' | 'artists' | 'videos'>('songs')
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
function playVideo(v: any) { void player.playItem(library.videoToItem(v)) }
function fmtTime(ms: number) { const s = Math.floor(ms / 1000); return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0') }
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
        <div v-for="a in library.artists" :key="a.name" class="artist-card glass" @click="query = a.name; tab = 'songs'">
          <div class="artist-avatar">
            <img v-if="a.cover" :src="a.cover" alt="" loading="lazy" />
            <span v-else>{{ a.name.slice(0, 1) }}</span>
          </div>
          <div class="grow" style="min-width:0"><div class="artist-name ellipsis">{{ a.name }}</div><div class="muted artist-sub">{{ a.trackCount }} 首歌曲 · {{ a.albumCount }} 张专辑</div></div>
        </div>
      </div>

      <!-- Videos -->
      <template v-else>
        <div class="list-bar"><div class="row gap-8"><button class="btn primary sm" @click="filteredVideos[0] && playVideo(filteredVideos[0])"><Play :size="14" fill="currentColor" /> 播放视频</button></div><span class="muted count-text">{{ filteredVideos.length }} 个视频</span></div>
        <div v-if="filteredVideos.length" class="video-grid">
          <div v-for="v in filteredVideos" :key="v.id" class="video-card glass" @dblclick="playVideo(v)">
            <div class="vc-thumb" @click="playVideo(v)">
              <MonitorPlay :size="40" />
              <span class="vc-format chip">{{ v.format }}</span>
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
.vc-path { font-size: 10.5px; margin-top: 5px; opacity: 0.7; }
</style>
