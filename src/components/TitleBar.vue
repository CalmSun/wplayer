<script setup lang="ts">
import { computed, onMounted, onBeforeUnmount, ref } from 'vue'
import { Minus, Square, Copy, X, Search, Sun, Moon, PanelLeft, Maximize2, Minimize2, ListMusic, Settings, Cloud, Sparkles, MonitorUp, SlidersHorizontal } from 'lucide-vue-next'
import { isTauri } from '@/api'
import { useNavStore } from '@/stores/nav'
import { usePlayerStore } from '@/stores/player'
import { useLibraryStore } from '@/stores/library'
import { useUpdaterStore } from '@/stores/updater'
import { DownloadCloud } from 'lucide-vue-next'

const emit = defineEmits<{ login: [provider: 'netease' | 'bilibili'] }>()
const nav = useNavStore()
const player = usePlayerStore()
const library = useLibraryStore()
const updater = useUpdaterStore()
const maximized = ref(false)
let win: Awaited<ReturnType<typeof import('@tauri-apps/api/window').getCurrentWindow>> | null = null
let unlisten: (() => void) | null = null

async function getWin() { if (!win) { const { getCurrentWindow } = await import('@tauri-apps/api/window'); win = getCurrentWindow() } return win }
async function minimize() { (await getWin()).minimize() }
async function toggleMax() { const w = await getWin(); await w.toggleMaximize(); maximized.value = await w.isMaximized() }
async function close() { (await getWin()).close() }
async function toggleFull() { await nav.toggleFullPlayer() }

onMounted(async () => {
  if (!isTauri()) return
  try { const w = await getWin(); maximized.value = await w.isMaximized(); unlisten = await w.onResized(async () => { try { maximized.value = await w!.isMaximized() } catch { /* ignore */ } }) } catch { /* ignore */ }
})
onBeforeUnmount(() => unlisten?.())
</script>

<template>
  <header class="titlebar" data-tauri-drag-region>
    <div class="brand" data-tauri-drag-region>
      <button class="icon-btn small" title="显示/隐藏侧栏" @click="nav.toggleSidebar()"><PanelLeft :size="16" /></button>
      <div class="logo" data-tauri-drag-region>
        <span class="logo-bars"><i></i><i></i><i></i><i></i><i></i></span>
      </div>
      <div class="brand-text" data-tauri-drag-region>
        <span class="brand-name">WPlayer</span>
        <span class="brand-sub">极光声场</span>
      </div>
    </div>

    <div class="tb-center" data-tauri-drag-region>
      <button class="omni" @click="nav.paletteOpen = true; nav.bumpOverlay()">
        <Search :size="15" />
        <span class="grow ellipsis">搜索本地、网易云、哔哩哔哩…</span>
        <kbd>Ctrl K</kbd>
      </button>
    </div>

    <div class="tb-right">
      <div class="tb-status">
        <span class="dot" :class="{ live: player.playing }"></span>
        <span v-if="player.current" class="now ellipsis">{{ player.playing ? '正在播放' : (player.engineState === 'ended' ? '已结束' : '已暂停') }} · {{ player.current.title }}</span>
        <span v-else class="now">静候第一首歌</span>
      </div>
      <div class="tb-accounts">
        <button class="acct" :class="{ on: !!library.neteaseAccount }" title="网易云音乐账号" @click="library.neteaseAccount ? nav.go('netease') : emit('login', 'netease')">
          <img v-if="library.neteaseAccount?.avatarUrl" :src="library.neteaseAccount.avatarUrl" alt="" referrerpolicy="no-referrer" />
          <Cloud v-else :size="14" />
          <span>{{ library.neteaseAccount ? library.neteaseAccount.nickname : '网易云' }}</span>
        </button>
        <button class="acct" :class="{ on: !!library.biliNav?.loggedIn }" title="哔哩哔哩账号" @click="library.biliNav?.loggedIn ? nav.go('bilibili') : emit('login', 'bilibili')">
          <img v-if="library.biliNav?.loggedIn && library.biliNav.face" :src="library.biliNav.face" alt="" referrerpolicy="no-referrer" />
          <Sparkles v-else :size="14" />
          <span>{{ library.biliNav?.loggedIn ? library.biliNav.uname : '哔哩哔哩' }}</span>
        </button>
      </div>
      <button class="icon-btn" title="桌面歌词" :class="{ active: player.lyricsWindowOpen }" @click="player.toggleDesktopLyrics()"><MonitorUp :size="16" /></button>
      <button class="icon-btn" title="均衡器" :class="{ active: player.eqOpen }" @click="player.eqOpen = !player.eqOpen; nav.bumpOverlay()"><SlidersHorizontal :size="16" /></button>
      <button class="icon-btn" :title="nav.theme === 'dark' ? '切换晨光主题' : '切换极夜主题'" @click="nav.toggleTheme()">
        <Moon v-if="nav.theme === 'dark'" :size="16" /><Sun v-else :size="16" />
      </button>
      <button class="icon-btn" title="播放队列" :class="{ active: nav.queueOpen }" @click="nav.toggleQueue()"><ListMusic :size="16" /></button>
      <button v-if="updater.available" class="icon-btn update-badge" :title="'发现新版本 ' + updater.latestLabel + '，点击查看更新'" @click="nav.openSettingsSection('about')"><DownloadCloud :size="15" /><i></i></button>
      <button class="icon-btn" title="设置" :class="{ active: nav.view === 'settings' }" @click="nav.go('settings')"><Settings :size="16" /></button>
      <div class="win-controls">
        <button class="win-btn" title="沉浸模式 F" @click="toggleFull"><Minimize2 v-if="nav.isFullscreen" :size="14" /><Maximize2 v-else :size="14" /></button>
        <button v-if="isTauri()" class="win-btn" title="最小化" @click="minimize()"><Minus :size="15" /></button>
        <button v-if="isTauri()" class="win-btn" :title="maximized ? '还原' : '最大化'" @click="toggleMax()"><Copy v-if="maximized" :size="14" /><Square v-else :size="12" /></button>
        <button v-if="isTauri()" class="win-btn close" title="关闭" @click="close()"><X :size="15" /></button>
      </div>
    </div>
  </header>
</template>

<style scoped>
.update-badge { position: relative; color: var(--accent-a); }
.update-badge i { position: absolute; top: 5px; right: 5px; width: 6px; height: 6px; border-radius: 50%; background: #ff5d73; box-shadow: 0 0 0 2px rgba(8,12,24,.8); }
.titlebar { position: relative; z-index: 30; height: var(--titlebar-h); display: flex; align-items: center; gap: 12px; padding: 0 8px 0 12px; -webkit-app-region: drag; flex-shrink: 0; }
.brand { display: flex; align-items: center; gap: 10px; min-width: 190px; }
.icon-btn.small { width: 30px; height: 30px; -webkit-app-region: no-drag; }
.logo { width: 30px; height: 30px; border-radius: 10px; display: grid; place-items: center; background: linear-gradient(140deg, color-mix(in srgb, var(--accent-a) 30%, #0a1022), color-mix(in srgb, var(--accent-b) 30%, #0a1022)); border: 1px solid var(--glass-stroke-strong); box-shadow: var(--glow-a); }
.logo-bars { display: flex; align-items: center; gap: 2.2px; height: 16px; }
.logo-bars i { display: block; width: 2.6px; border-radius: 3px; background: linear-gradient(to top, var(--accent-a), var(--accent-b)); animation: eq 1.1s ease-in-out infinite; }
.logo-bars i:nth-child(1) { height: 7px; animation-delay: -0.2s; } .logo-bars i:nth-child(2) { height: 13px; animation-delay: -0.6s; } .logo-bars i:nth-child(3) { height: 16px; animation-delay: -0.1s; } .logo-bars i:nth-child(4) { height: 11px; animation-delay: -0.8s; } .logo-bars i:nth-child(5) { height: 6px; animation-delay: -0.4s; }
@keyframes eq { 0%, 100% { transform: scaleY(0.55); } 50% { transform: scaleY(1); } }
.brand-text { display: flex; align-items: baseline; gap: 6px; }
.brand-name { font-family: var(--font-display); font-weight: 700; font-size: 17px; letter-spacing: -0.01em; }
.brand-sub { font-size: 11px; color: var(--text-low); letter-spacing: 0.14em; }
.tb-center { flex: 1; display: flex; justify-content: center; min-width: 0; }
.omni { -webkit-app-region: no-drag; display: flex; align-items: center; gap: 10px; width: min(440px, 100%); height: 32px; padding: 0 8px 0 14px; border-radius: var(--r-pill); background: var(--glass-1); border: 1px solid var(--glass-stroke); color: var(--text-low); font-size: 12.5px; transition: background var(--dur-fast), border-color var(--dur-fast), width var(--dur-med) var(--ease-out); backdrop-filter: blur(12px); }
.omni:hover { background: var(--glass-2); border-color: var(--glass-stroke-strong); color: var(--text-mid); }
.omni kbd { font-family: var(--font-mono); font-size: 10.5px; padding: 2px 7px; border-radius: 6px; background: var(--glass-2); border: 1px solid var(--glass-stroke); color: var(--text-low); }
.tb-right { display: flex; align-items: center; gap: 4px; }
.tb-status { display: flex; align-items: center; gap: 8px; max-width: 250px; margin-right: 6px; font-size: 12px; color: var(--text-low); }
.tb-status .now { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.dot { width: 7px; height: 7px; border-radius: 50%; background: var(--text-faint); flex-shrink: 0; }
.dot.live { background: var(--accent-a); box-shadow: 0 0 10px var(--accent-a); animation: pulse 1.6s ease-in-out infinite; }
@keyframes pulse { 50% { opacity: 0.45; } }
.tb-accounts { display: flex; align-items: center; gap: 4px; margin-right: 4px; }
.acct { display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 10px; border-radius: var(--r-pill); font-size: 12px; color: var(--text-low); border: 1px solid transparent; transition: all var(--dur-fast); max-width: 130px; }
.acct span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.acct img { width: 18px; height: 18px; border-radius: 50%; object-fit: cover; }
.acct:hover { background: var(--glass-2); color: var(--text-hi); border-color: var(--glass-stroke); }
.acct.on { color: var(--text-hi); }
.win-controls { display: flex; align-items: center; gap: 2px; margin-left: 6px; }
.win-btn { width: 32px; height: 28px; display: grid; place-items: center; border-radius: 8px; color: var(--text-mid); transition: background var(--dur-fast), color var(--dur-fast); -webkit-app-region: no-drag; }
.win-btn:hover { background: var(--glass-2); color: var(--text-hi); }
.win-btn.close:hover { background: #e5484d; color: #fff; }
@media (max-width: 1180px) { .tb-status { display: none; } }
@media (max-width: 1020px) { .tb-accounts { display: none; } }
.lyric-ticker { display: inline-flex; align-items: center; gap: 6px; max-width: 260px; padding: 3px 10px; border-radius: 99px; font-size: 12px; font-weight: 600; color: var(--accent-a); background: color-mix(in srgb, var(--accent-a) 12%, transparent); border: 1px solid color-mix(in srgb, var(--accent-a) 26%, transparent); animation: fadeIn 0.3s; }
.lt-dot { width: 6px; height: 6px; border-radius: 50%; background: var(--accent-a); flex-shrink: 0; }
@media (max-width: 1380px) { .lyric-ticker { display: none; } }
</style>