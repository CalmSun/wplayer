import { defineStore } from 'pinia'
import { api, isTauri, pickFolders, type Track, type VideoItem, type AlbumSummary, type ArtistSummary, type Playlist, type MediaItem, type ListeningEntry } from '@/api'
import { RequestEpoch } from '@/lib/requestEpoch'

// Module-scoped request epochs survive Pinia store resets; only the latest account/like/nav request may write.
const accountEpoch = new RequestEpoch()
const likesEpoch = new RequestEpoch()
const biliNavEpoch = new RequestEpoch()

export const useLibraryStore = defineStore('library', {
  state: () => ({
    tracks: [] as Track[],
    videos: [] as VideoItem[],
    albums: [] as AlbumSummary[],
    artists: [] as ArtistSummary[],
    playlists: [] as Playlist[],
    folders: [] as string[],
    scanning: false,
    loaded: false,
    neteaseAccount: null as null | { uid: number; nickname: string; avatarUrl: string; vipType: number },
    biliNav: null as null | { loggedIn: boolean; uname: string; mid: number; face: string; level: number },
    likedIds: [] as number[],
    listeningHistory: [] as ListeningEntry[],
    historyLoading: false,
    historyError: '',
    historyLoaded: false,
    historySeq: 0,
    /** Files handed over by OS "Open With"/default player; consumed once the shell and player are ready. */
    pendingOpenedFiles: [] as string[],
    openedFilesHandled: false,
  }),
  getters: {
    hasLocal(state): boolean { return state.tracks.length > 0 || state.videos.length > 0 },
  },
  actions: {
    async init() {
      try {
        if (isTauri()) {
          const info = await api.appInfo()
          const f = (info.prefs as { folders?: string[] }).folders
          if (Array.isArray(f)) this.folders = f
        } else { const raw = localStorage.getItem('wplayer.folders'); if (raw) this.folders = JSON.parse(raw) }
        await this.refresh()
        if (isTauri() && this.folders.length && this.tracks.length === 0 && this.videos.length === 0) { await this.scan() }
      } catch { /* browser preview */ }
      this.loaded = true
      if (isTauri()) {
        void this.refreshNeteaseAccount(); void this.refreshBiliNav()
      }
    },
    async refresh() {
      if (!isTauri()) { this.tracks = []; this.videos = []; return }
      const [t, v, a, ar, pl] = await Promise.allSettled([api.tracks(), api.videos(), api.albums(), api.artists(), api.playlists()])
      if (t.status === 'fulfilled') this.tracks = t.value
      if (v.status === 'fulfilled') this.videos = v.value
      if (a.status === 'fulfilled') this.albums = a.value
      if (ar.status === 'fulfilled') this.artists = ar.value
      if (pl.status === 'fulfilled') this.playlists = pl.value
    },
    async addFolders() {
      const picked = await pickFolders()
      if (!picked.length) return null
      this.folders = Array.from(new Set([...this.folders, ...picked]))
      localStorage.setItem('wplayer.folders', JSON.stringify(this.folders))
      try { const info = await api.appInfo(); await api.savePrefs({ ...info.prefs, folders: this.folders }) } catch { /* ignore */ }
      return this.scan()
    },
    async scan() {
      if (!isTauri()) return null
      this.scanning = true
      try { const rep = await api.scanConfigured(); await this.refresh(); return rep } finally { this.scanning = false }
    },
    async refreshNeteaseAccount() {
      const token = accountEpoch.next()
      likesEpoch.bump()
      try {
        const acc = await api.neAccount()
        if (!accountEpoch.isCurrent(token)) return
        this.neteaseAccount = acc
        if (acc) { await this.refreshLikes() } else { this.likedIds = [] }
      } catch {
        if (accountEpoch.isCurrent(token)) { this.neteaseAccount = null; this.likedIds = [] }
      }
    },
    async refreshLikes() {
      const acc = this.neteaseAccount
      if (!acc) return
      const token = likesEpoch.next()
      try {
        const ids = await api.neLikelist(acc.uid)
        // Ignore late responses for a previous account or after a newer refresh/logout.
        if (likesEpoch.isCurrent(token) && this.neteaseAccount?.uid === acc.uid) this.likedIds = ids
      } catch { /* ignore */ }
    },
    // Playlist edits only need the small local playlist table. Refreshing every track/album/artist
    // here made a single add/rename take seconds on a large library and kept the picker in a spinner.
    async refreshPlaylists() { if (!isTauri()) return; try { this.playlists = await api.playlists() } catch { /* ignore */ } },
    async refreshHistory() {
      if (!isTauri()) return
      const seq = ++this.historySeq
      this.historyLoading = true; this.historyError = ''
      try {
        const rows = await api.listeningHistory(500)
        if (seq === this.historySeq) { this.listeningHistory = rows; this.historyLoaded = true }
      } catch (e) { if (seq === this.historySeq) this.historyError = (e as Error).message || '读取播放记录失败' }
      finally { if (seq === this.historySeq) this.historyLoading = false }
    },
    async clearHistory() {
      if (!isTauri()) return
      this.historySeq += 1
      try { await api.listeningClear(); this.listeningHistory = []; this.historyLoaded = true; this.historyError = ''; this.historyLoading = false } catch (e) { this.historyError = (e as Error).message || '清空播放记录失败' }
    },
    /** Local counters change in SQLite as qualified plays are journaled. Refresh only counters, never full scan. */
    async refreshPlayCounts() {
      if (!isTauri()) return
      const [t, v] = await Promise.allSettled([api.tracks(), api.videos()])
      if (t.status === 'fulfilled') this.tracks = t.value
      if (v.status === 'fulfilled') this.videos = v.value
      if (this.historyLoaded) void this.refreshHistory()
    },
    async refreshBiliNav() {
      const token = biliNavEpoch.next()
      try { const nav = await api.biliNav(); if (biliNavEpoch.isCurrent(token)) this.biliNav = nav } catch { if (biliNavEpoch.isCurrent(token)) this.biliNav = null }
    },
    /** Queue OS-opened files (module invocation, second instance or bare CLI arguments). */
    noteOpenedFiles(paths: string[]) { if (paths.length) this.pendingOpenedFiles = Array.from(new Set([...this.pendingOpenedFiles, ...paths])) },
    trackFromOpened(t: Track): MediaItem { return this.trackToItem(t) },
    videoFromOpened(v: VideoItem): MediaItem { return this.videoToItem(v) },
    trackToItem(t: Track): MediaItem {
      return { id: t.id, source: 'local', kind: 'audio', title: t.title, subtitle: t.artist, artists: [{ name: t.artist }], album: t.album || null, coverUrl: t.cover ?? null, durationMs: t.durationMs, badges: [t.format, ...(t.bitDepth >= 24 ? ['Hi-Res'] : [])].filter(Boolean), nativeId: t.id, localPath: t.filePath, webUrl: null }
    },
    videoToItem(v: VideoItem): MediaItem {
      return { id: v.id, source: 'local', kind: 'video', title: v.title, subtitle: v.format + ' 本地视频', artists: [], album: null, coverUrl: null, durationMs: v.durationMs, badges: ['本地视频', v.format], nativeId: v.id, localPath: v.filePath, webUrl: null }
    },
  },
})
