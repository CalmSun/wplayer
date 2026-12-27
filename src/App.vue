<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch, watchEffect } from 'vue'
import { useRoute } from 'vue-router'
import { api, listen } from '@/api'
import { firstOpenedItem, openedFilesToast } from '@/lib/openedFiles'
import { usePlayerStore } from '@/stores/player'
import { useLibraryStore } from '@/stores/library'
import { useNavStore } from '@/stores/nav'
import { useUpdaterStore } from '@/stores/updater'
import TitleBar from '@/components/TitleBar.vue'
import SideNav from '@/components/SideNav.vue'
import PlayerBar from '@/components/PlayerBar.vue'
import AuroraBackground from '@/components/AuroraBackground.vue'
import ToastHost from '@/components/ToastHost.vue'
import NowPlaying from '@/views/NowPlaying.vue'
import VideoStage from '@/views/VideoStage.vue'
import CommandPalette from '@/components/CommandPalette.vue'
import QueuePanel from '@/components/QueuePanel.vue'
import PlaylistPicker from '@/components/PlaylistPicker.vue'
import LoginModal from '@/components/LoginModal.vue'
import EqualizerPanel from '@/components/EqualizerPanel.vue'
import CommentsDrawer from '@/components/CommentsDrawer.vue'
import { isEditableKeyTarget } from '@/lib/modalKeys'
import { isUnmodifiedShortcut } from '@/lib/keyboardShortcuts'

const player = usePlayerStore()
const library = useLibraryStore()
const nav = useNavStore()
const updater = useUpdaterStore()
const route = useRoute()
const comments = ref<{ target: string; provider: 'netease' | 'bilibili'; id: number; aid?: number; bvid?: string; title: string; subtitle?: string; mode?: 'hot' | 'time' }>({ target: '', provider: 'netease', id: 0, title: '' })
function openComments(payload: typeof comments.value) { comments.value = payload; nav.commentsOpen = true; nav.bumpOverlay() }
function closeComments() { comments.value = { target: '', provider: 'netease', id: 0, title: '' }; nav.commentsOpen = false; nav.bumpOverlay() }
function openLogin(provider: 'netease' | 'bilibili') { nav.openLogin(provider) }

// Any navigation away from the overlays returns to the routed pages (playback keeps running).
watch(() => nav.tick, () => { if (player.stage !== 'pages') player.backToPages() })
watch(() => route.fullPath, () => { if (player.stage !== 'pages' && !player.isVideo) player.backToPages() })

function onKey(e: KeyboardEvent) {
  // A focused control (slider, menu row, dialog) that already handled this key must not also trigger a global shortcut.
  if (e.defaultPrevented) return
  if (e.isComposing) return
  // Treat SELECT like text inputs too: pressing m/space/arrows while a dropdown is focused must operate the dropdown, not mute or toggle playback.
  const typing = isEditableKeyTarget(e.target, e.key)
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') { e.preventDefault(); nav.paletteOpen = true; nav.bumpOverlay(); return }
  if (typing) { if (e.key === 'Escape') (e.target as HTMLElement).blur(); return }
  switch (e.key) {
    case ' ':
      if (!isUnmodifiedShortcut(e) || (e.target as HTMLElement)?.closest('button')) return
      e.preventDefault(); void player.toggle(); break
    case 'ArrowRight': if (e.ctrlKey || e.shiftKey) { e.preventDefault(); void player.seek(player.positionMs + 10000) } else if (e.altKey) { e.preventDefault(); void player.next() } break
    case 'ArrowLeft': if (e.ctrlKey || e.shiftKey) { e.preventDefault(); void player.seek(player.positionMs - 10000) } else if (e.altKey) { e.preventDefault(); void player.prev() } break
    case 'ArrowUp': if (e.altKey) { e.preventDefault(); void player.setVolume(player.volume + 0.05) } break
    case 'ArrowDown': if (e.altKey) { e.preventDefault(); void player.setVolume(player.volume - 0.05) } break
    case 'm': case 'M':
      // Ctrl/Cmd/Alt+M belongs to the focused app or OS, not the M mute shortcut.
      if (isUnmodifiedShortcut(e)) void player.toggleMute()
      break
    case 'f': case 'F':
      if (isUnmodifiedShortcut(e) && player.current && !player.isVideo) { if (player.stage !== 'now') player.openNowStage(); void nav.toggleFullPlayer() }
      break
    case 'Escape':
      if (nav.paletteOpen) { nav.paletteOpen = false; nav.bumpOverlay() }
      else if (nav.loginOpen) nav.closeLogin()
      else if (comments.value.target) closeComments()
      else if (player.eqOpen) { player.eqOpen = false; nav.bumpOverlay() }
      else if (nav.queueOpen) nav.toggleQueue()
      else if (player.stage === 'now' || player.stage === 'video') { if (document.fullscreenElement) void document.exitFullscreen().catch(() => {}); if (nav.isFullscreen) void nav.toggleFullPlayer(); player.backToPages() }
      else if (nav.queueOpen) nav.toggleQueue()
      break
  }
}

// ── Default player / OS-opened files ────────────────────────────────────
let offOpenFiles: (() => void) | null = null
let openingFiles = false
async function flushOpenedFiles(paths?: string[]) {
  if (openingFiles) { if (paths?.length) library.noteOpenedFiles(paths); return }
  if (paths?.length) library.noteOpenedFiles(paths)
  if (!library.pendingOpenedFiles.length) return
  openingFiles = true
  const files = [...library.pendingOpenedFiles]; library.pendingOpenedFiles = []
  try {
    if (!files.length) return
    const imported = await api.importMediaFiles(files)
    if (imported.tracks.length || imported.videos.length) await library.refresh()
    const item = firstOpenedItem(imported, library.videoFromOpened.bind(library), library.trackFromOpened.bind(library))
    const hint = openedFilesToast(imported)
    if (!item) { player.toast(hint.text, 'error'); return }
    if (hint.text) player.toast(hint.text, hint.kind)
    await player.playItem(item, { startMs: 0, autoplay: true })
  } catch (e) { player.toast('打开文件失败：' + ((e as Error).message || ''), 'error') }
  finally { openingFiles = false; if (library.pendingOpenedFiles.length) window.setTimeout(() => void flushOpenedFiles(), 80) }
}
async function pollOpenedFiles() { try { const files = await api.takeOpenFiles(); if (files.length) await flushOpenedFiles(files) } catch { /* browser preview */ } }
let offFullscreen: (() => void) | null = null
onMounted(async () => {
  window.addEventListener('keydown', onKey)
  window.addEventListener('wplayer:comments', ((e: CustomEvent) => openComments(e.detail)) as EventListener)
  window.addEventListener('wplayer:eq', () => { player.eqOpen = !player.eqOpen; nav.bumpOverlay() })
  window.addEventListener('wplayer:lyrics', () => { void player.toggleDesktopLyrics() })
  player.restoreHistory()
  void player.init()
  await Promise.allSettled([library.init(), nav.init()])
  try { offOpenFiles = await listen<string[]>('wplayer://open-files', (files) => { void flushOpenedFiles(files) }) } catch { /* older host */ }
  await pollOpenedFiles()
  void updater.init()
  try {
    if ('__TAURI_INTERNALS__' in window) {
      const { getCurrentWindow } = await import('@tauri-apps/api/window')
      const win = getCurrentWindow()
      offFullscreen = await win.onResized(() => { void syncFullscreen(win) })
      await syncFullscreen(win)
    }
  } catch { /* ignore */ }
})
async function syncFullscreen(win: Awaited<ReturnType<typeof import('@tauri-apps/api/window').getCurrentWindow>>) {
  try { const fs = await win.isFullscreen(); nav.isFullscreen = fs } catch { /* ignore */ }
}
onBeforeUnmount(() => { window.removeEventListener('keydown', onKey); offFullscreen?.(); offOpenFiles?.() })

watchEffect(() => {
  const p = player.palette
  const el = document.documentElement
  el.style.setProperty('--accent-a', p.a)
  el.style.setProperty('--accent-b', p.b)
  el.style.setProperty('--accent-c', p.c)
  el.dataset.theme = nav.theme === 'light' ? 'light' : 'dark'
})
</script>

<template>
  <div class="app-shell" :class="{ 'is-video': player.stage === 'video' && player.isVideo }">
    <AuroraBackground />
    <TitleBar v-if="!(player.stage === 'video' && player.isVideo)" @login="openLogin" />

    <div class="app-body">
      <SideNav v-if="nav.sidebarVisible && !(player.stage === 'video' && player.isVideo)" @login="openLogin" />
      <main class="app-main">
        <!-- Routed pages stay mounted (and keep scroll/filter state) while overlays are shown. -->
        <div class="pages-layer" v-show="player.stage === 'pages'">
          <router-view v-slot="{ Component }">
            <keep-alive>
              <component :is="Component" />
            </keep-alive>
          </router-view>
        </div>
        <!-- Stages stay mounted while a video is loaded so playback survives browsing other pages; v-show only hides them. -->
        <NowPlaying v-if="player.stage === 'now' && player.current && !player.isVideo" />
        <VideoStage v-if="player.current && player.isVideo" v-show="player.stage === 'video'" />
      </main>
      <Transition name="slide-left">
        <QueuePanel v-if="nav.queueOpen" />
      </Transition>
    </div>

    <PlayerBar v-if="(player.current || nav.playerAlwaysVisible) && !(player.stage === 'video' && player.isVideo)" />
    <CommandPalette />
    <PlaylistPicker />
    <EqualizerPanel />
    <CommentsDrawer v-if="comments.target" :key="comments.provider + ':' + comments.id + ':' + (comments.mode || 'hot')" :provider="comments.provider" :id="comments.id" :aid="comments.aid" :bvid="comments.bvid" :title="comments.title" :subtitle="comments.subtitle" :initial-mode="comments.mode" @close="closeComments" />
    <LoginModal v-if="nav.loginOpen" :initial-provider="nav.loginProvider" @close="nav.closeLogin()" />
    <ToastHost />
  </div>
</template>

<style scoped>
.app-shell { position: relative; height: 100vh; width: 100vw; display: flex; flex-direction: column; overflow: hidden; isolation: isolate; }
.app-body { position: relative; z-index: 2; flex: 1; min-height: 0; display: flex; }
.app-main { flex: 1; min-width: 0; min-height: 0; position: relative; overflow: hidden; }
.pages-layer { position: absolute; inset: 0; }
.slide-left-enter-active, .slide-left-leave-active { transition: transform 0.34s var(--ease-out), opacity 0.34s var(--ease-out); }
.slide-left-enter-from, .slide-left-leave-to { transform: translateX(40px); opacity: 0; }
</style>
