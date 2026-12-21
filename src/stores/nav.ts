import { defineStore } from 'pinia'
import { api, isTauri } from '@/api'

export type ViewName = 'home' | 'local' | 'netease' | 'bilibili' | 'playlists' | 'search' | 'settings' | 'playlist-detail'
export const useNavStore = defineStore('nav', {
  state: () => ({
    view: 'home' as ViewName,
    previousView: 'home' as ViewName,
    theme: (localStorage.getItem('wplayer.theme') as 'dark' | 'light') || 'dark',
    paletteOpen: false,
    queueOpen: false,
    sidebarVisible: true,
    playerAlwaysVisible: true,
    isFullscreen: false,
    searchQuery: '',
    playlistId: '' as string,
    playlistTitle: '' as string,
    globalSearchSeed: 0,
    tick: 0,
    loginOpen: false,
    loginProvider: 'netease' as 'netease' | 'bilibili',
    lyricsMode: 'off' as 'off' | 'desktop' | 'taskbar',
    eqOpen: false,
    commentsOpen: false,
    /** Incremented whenever a drawer/modal toggles; the native mpv surface watches it to hide itself. */
    overlayTick: 0,
  }),
  actions: {
    bumpOverlay() { this.overlayTick++ },
    openLogin(provider: 'netease' | 'bilibili') { this.loginProvider = provider; this.loginOpen = true; this.bumpOverlay() },
    closeLogin() { this.loginOpen = false; this.bumpOverlay() },
    go(view: ViewName, opts: { playlistId?: string; title?: string } = {}) {
      if (this.view !== view) this.previousView = this.view
      this.view = view
      this.tick++
      if (opts.playlistId) this.playlistId = opts.playlistId
      if (opts.title !== undefined) this.playlistTitle = opts.title
      if (view !== 'playlist-detail') { /* keep */ }
      // Route through vue-router so the active view component switches.
      import('@/router').then(({ default: router }) => {
        const path = view === 'playlist-detail' ? '/playlist/' + encodeURIComponent(opts.playlistId ?? '') : '/' + (view === 'home' ? '' : view)
        if (router.currentRoute.value.path !== path) void router.push(path)
      }).catch(() => {})
    },
    back() { this.view = this.previousView === this.view ? 'home' : this.previousView },
    toggleTheme() { this.theme = this.theme === 'dark' ? 'light' : 'dark'; localStorage.setItem('wplayer.theme', this.theme) },
    toggleQueue() { this.queueOpen = !this.queueOpen; this.bumpOverlay() },
    toggleSidebar() { this.sidebarVisible = !this.sidebarVisible },
    async toggleFullPlayer() {
      if (!isTauri()) return
      try {
        const { getCurrentWindow } = await import('@tauri-apps/api/window')
        const win = getCurrentWindow()
        const fs = await win.isFullscreen()
        await win.setFullscreen(!fs)
        this.isFullscreen = !fs
      } catch { /* ignore */ }
    },
    async init() { /* reserved for persisted navigation state */ },
  },
})