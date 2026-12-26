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
    // Incremented for every playlist-detail request; an older response may never overwrite a newer selection.
    detailSeq: 0,
    chartsLoading: false,
    chartsError: '',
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
      const seq = ++this.detailSeq
      this.tracksLoading = true; this.error = ''
      try {
        let [info, tracks] = await api.nePlaylist(id)
        if (seq !== this.detailSeq) return
        // The SDK detail omits some chart metadata that the official chart list supplies.
        // Fill only missing fields so a normal playlist keeps its own creator, description and cadence.
        const catalog = this.toplists.find((c) => c.id === info.id)
        if (catalog) {
          info = {
            ...info,
            updateFrequency: info.updateFrequency || catalog.updateFrequency,
            description: info.description || catalog.description,
            topTracks: info.topTracks?.length ? info.topTracks : catalog.topTracks,
          }
        }
        this.activePlaylist = info; this.activeTracks = tracks
      } catch (e) { if (seq === this.detailSeq) this.error = (e as Error).message }
      finally { if (seq === this.detailSeq) this.tracksLoading = false }
    },
    /** Refresh the official chart catalog and previews without discarding the loaded view on failure. */
    async refreshCharts() {
      if (!isTauri() || this.chartsLoading) return
      this.chartsLoading = true; this.chartsError = ''
      try {
        const list = await api.neToplist()
        if (list.length) this.toplists = list
        else if (!this.toplists.length) this.chartsError = '榜单接口暂时没有返回数据'
      } catch (e) { this.chartsError = (e as Error).message || '刷新榜单失败' }
      finally { this.chartsLoading = false }
    },
    async loadRecommendSongs() {
      if (!isTauri()) return
      try { this.recommendSongs = await api.neRecommendSongs() } catch { /* needs login */ }
    },
    async refresh() { this.loaded = false; await this.init(true) },
  },
})
