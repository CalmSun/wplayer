import { defineStore } from 'pinia'
import { api, isTauri } from '@/api'
import { loadThemePreference, nextTheme, writeThemePreference } from '@/lib/theme'

export type ViewName = 'home' | 'local' | 'netease' | 'bilibili' | 'bangumi' | 'playlists' | 'search' | 'settings' | 'playlist-detail'
export type LocalLibraryTab = 'songs' | 'albums' | 'artists' | 'videos' | 'history'
export const useNavStore = defineStore('nav', {
  state: () => ({
    view: 'home' as ViewName,
    previousView: 'home' as ViewName,
    theme: loadThemePreference(),
    paletteOpen: false,
    queueOpen: false,
    sidebarVisible: true,
    playerAlwaysVisible: true,
    isFullscreen: false,
    searchQuery: '',
    playlistId: '' as string,
    playlistTitle: '' as string,
    globalSearchSeed: 0,
    /** Incremented when Home asks to open the local listening journal. Sticky so a not-yet-mounted LocalView can consume it. */
    localHistorySeed: 0,
    /** Sticky one-shot request from a Home album tile; LocalView may still be waiting to mount. */
    localAlbumSeed: 0,
    pendingLocalAlbum: null as { name: string; artist: string } | null,
    /** Sticky one-shot request for a specific LocalView tab from Home shortcuts. */
    localTabSeed: 0,
    pendingLocalTab: null as LocalLibraryTab | null,
    /** One-shot request to open a specific Settings section (e.g. about for updates). */
    settingsSectionSeed: 0,
    pendingSettingsSection: null as string | null,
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
    openLocalHistory() { this.localHistorySeed += 1; this.go('local') },
    /** Take a pending Home -> local journal request exactly once (safe on first mount and cached visits). */
    consumeLocalHistoryRequest(): boolean { if (this.localHistorySeed <= 0) return false; this.localHistorySeed = 0; return true },
    openLocalAlbum(album: { name: string; artist: string }) { this.pendingLocalAlbum = { name: album.name, artist: album.artist }; this.localAlbumSeed += 1; this.go('local') },
    /** Take the pending Home album filter exactly once. */
    consumeLocalAlbumRequest(): { name: string; artist: string } | null { const album = this.pendingLocalAlbum; this.pendingLocalAlbum = null; return album },
    openLocalTab(tab: LocalLibraryTab) { this.pendingLocalTab = tab; this.localTabSeed += 1; this.go('local') },
    /** Take the pending Home -> Local tab request exactly once. */
    consumeLocalTabRequest(): LocalLibraryTab | null { const tab = this.pendingLocalTab; this.pendingLocalTab = null; return tab },
    openSettingsSection(section: string) { this.pendingSettingsSection = section; this.settingsSectionSeed += 1; this.go('settings') },
    consumeSettingsSectionRequest(): string | null { const s = this.pendingSettingsSection; this.pendingSettingsSection = null; return s },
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
    toggleTheme() { this.theme = writeThemePreference(nextTheme(this.theme)) },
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
