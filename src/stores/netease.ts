import { defineStore } from 'pinia'
import { api, isTauri, type MediaItem, type PlaylistInfo, type NeteaseAccount } from '@/api'

export const useNeteaseStore = defineStore('netease', {
  state: () => ({
    loaded: false,
    loading: false,
    error: '',
    recommended: [] as PlaylistInfo[],
    toplists: [] as PlaylistInfo[],
    hotSearches: [] as string[],
    activePlaylist: null as PlaylistInfo | null,
    activeTracks: [] as MediaItem[],
    tracksLoading: false,
    recommendSongs: [] as MediaItem[],
    likeList: [] as number[],
  }),
  actions: {
    async init(force = false) {
      if (this.loaded && !force) return
      if (!isTauri()) { this.loaded = true; return }
      this.loading = true; this.error = ''
      try {
        const [rec, top, hot] = await Promise.allSettled([api.neRecommended(), api.neToplist(), api.neHotSearch()])
        if (rec.status === 'fulfilled') this.recommended = rec.value
        if (top.status === 'fulfilled') this.toplists = top.value
        if (hot.status === 'fulfilled') this.hotSearches = hot.value
        if (rec.status === 'rejected' && top.status === 'rejected') this.error = '在线接口暂时不可用，请稍后重试'
        if (!this.activePlaylist && this.toplists.length) { const chart = this.toplists.find((t) => t.name.includes('热歌')) ?? this.toplists[0]; await this.openPlaylist(chart.id) }
      } finally { this.loaded = true; this.loading = false }
    },
    async openPlaylist(id: number) {
      if (!isTauri()) return
      this.tracksLoading = true; this.error = ''
      try { const [info, tracks] = await api.nePlaylist(id); this.activePlaylist = info; this.activeTracks = tracks } catch (e) { this.error = (e as Error).message } finally { this.tracksLoading = false }
    },
    async loadRecommendSongs() {
      if (!isTauri()) return
      try { this.recommendSongs = await api.neRecommendSongs() } catch { /* needs login */ }
    },
    async refresh() { this.loaded = false; await this.init(true) },
  },
})
