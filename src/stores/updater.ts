import { defineStore } from 'pinia'
import { api, isTauri, listen, type UpdateDownloadStatus, type UpdateInfo } from '@/api'

const LAST_CHECK_KEY = 'wplayer.updateLastCheck.v1'
const CACHE_INFO_KEY = 'wplayer.updateCachedInfo.v1'
const AUTO_INTERVAL_MS = 6 * 60 * 60 * 1000

export const useUpdaterStore = defineStore('updater', {
  state: () => ({
    info: null as UpdateInfo | null,
    checking: false,
    checkedOnce: false,
    download: null as UpdateDownloadStatus | null,
    _progressOff: null as (() => void) | null,
  }),
  getters: {
    available(state): boolean { return !!state.info?.hasUpdate },
    latestLabel(state): string { return state.info?.latest ? 'v' + state.info.latest : '' },
  },
  actions: {
    async init() {
      if (!isTauri()) return
      try {
        const raw = localStorage.getItem(CACHE_INFO_KEY)
        if (raw) { const parsed = JSON.parse(raw) as UpdateInfo; if (parsed && parsed.current) { parsed.cached = true; this.info = parsed } }
      } catch { /* ignore */ }
      if (!this._progressOff) { try { this._progressOff = await listen<UpdateDownloadStatus>('updater://progress', (p) => { this.download = p; }) } catch { /* ignore */ } }
      try { const st = await api.updateDownloadStatus(); if (st && (st.active || st.done || st.error)) this.download = st } catch { /* ignore */ }
      void this.autoCheck()
    },
    async autoCheck() {
      if (!isTauri() || this.checking) return
      let last = 0; try { last = Number(localStorage.getItem(LAST_CHECK_KEY) || 0) } catch { /* ignore */ }
      if (Date.now() - last < AUTO_INTERVAL_MS && this.info) { this.checkedOnce = true; return }
      await this.check(true)
    },
    async check(silent = false) {
      if (!isTauri()) return null
      if (this.checking) return this.info
      this.checking = true
      try {
        const info = await api.checkUpdate()
        if (info && !info.error) {
          this.info = info; this.checkedOnce = true
          try { localStorage.setItem(LAST_CHECK_KEY, String(Date.now())); localStorage.setItem(CACHE_INFO_KEY, JSON.stringify({ ...info, cached: false })) } catch { /* ignore */ }
        } else if (info) {
          // Preserve the last successful result but surface the failure; cached fallback from backend has error=null.
          if (!info.latest) this.info = { ...(this.info || { current: '' }), ...info, hasUpdate: false }
          else this.info = info
          if (!silent) this.checkedOnce = true
        }
        return this.info
      } catch (e) {
        if (!silent) this.info = { ...(this.info || { current: '' }), error: (e as Error).message || '检查更新失败' }
        return this.info
      } finally { this.checking = false }
    },
    async startDownload() {
      const info = this.info
      if (!info?.assetUrl) return false
      try { this.download = await api.updateDownloadStart({ url: info.assetUrl, assetName: info.assetName ?? null, assetSize: info.assetSize ?? null }); return true } catch (e) { this.download = { active: false, done: false, cancelled: false, downloaded: 0, total: 0, percent: 0, fileName: '', error: (e as Error).message || '启动下载失败' }; return false }
    },
    async cancelDownload() { try { await api.updateDownloadCancel() } catch { /* ignore */ } },
    async openDownloaded(reveal = false) { return api.updateOpenDownloaded(reveal) },
  },
})
