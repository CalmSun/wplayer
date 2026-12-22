import { defineStore } from 'pinia'
import { markRaw } from 'vue'
import { api, listen, isTauri, type AudioStatus, type LyricLine, type Lyrics, type MediaItem, type Track, type VideoItem, type Danmaku, type QualityOption } from '@/api'
import { paletteFromImage, FALLBACK_PALETTE, type Palette } from '@/lib/palette'

export type RepeatMode = 'off' | 'all' | 'one'
export type StageMode = 'pages' | 'now' | 'video'
export interface Toast { id: number; kind: 'info' | 'success' | 'error'; text: string }

function trackToItem(t: Track): MediaItem {
  return { id: t.id, source: 'local', kind: 'audio', title: t.title, subtitle: t.artist, artists: [{ name: t.artist }], album: t.album || null, coverUrl: t.cover ?? null, durationMs: t.durationMs, badges: [t.format, ...(t.bitDepth >= 24 ? ['Hi-Res'] : [])].filter(Boolean), nativeId: t.id, webUrl: null, localPath: t.filePath }
}
function videoToItem(v: VideoItem): MediaItem {
  return { id: v.id, source: 'local', kind: 'video', title: v.title, subtitle: v.format + ' 本地视频', artists: [], album: null, coverUrl: null, durationMs: v.durationMs, badges: ['本地视频', v.format], nativeId: v.id, webUrl: null, localPath: v.filePath }
}
const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms))
let lyricsChannel: BroadcastChannel | null = null
function broadcastLyrics(payload: Record<string, unknown>) { try { if (!lyricsChannel) lyricsChannel = new BroadcastChannel('wplayer-lyrics'); lyricsChannel.postMessage({ type: 'wplayer-lyrics-state', ...payload }) } catch { /* ignore */ } }

export const usePlayerStore = defineStore('player', {
  state: () => ({
    queue: [] as MediaItem[],
    index: -1,
    playing: false,
    loading: false,
    engineState: 'idle' as AudioStatus['state'],
    positionMs: 0,
    durationMs: 0,
    volume: 0.85,
    muted: false,
    shuffle: false,
    repeat: 'off' as RepeatMode,
    spectrum: new Array<number>(48).fill(0),
    lyrics: null as Lyrics | null,
    lyricsLoading: false,
    lyricOffsetMs: 0,
    activeLine: -1,
    palette: { ...FALLBACK_PALETTE } as Palette,
    toasts: [] as Toast[],
    history: [] as MediaItem[],
    // Non-reactive heavy objects (DOM elements / large arrays) are wrapped with markRaw in actions.
    videoEl: null as HTMLVideoElement | null,
    videoResolving: false,
    danmaku: [] as Danmaku[],
    danmakuOn: true,
    qualities: [] as QualityOption[],
    qualityQn: 0,
    /** Which stage is on screen. 'pages' shows the router view; 'now' shows the lyric stage; 'video' shows the video stage. */
    stage: 'pages' as StageMode,
    lyricsWindowOpen: false,
    eqOpen: false,
    mpvActive: false,
    /** True while a drawer/modal is open over the video; the native surface is hidden but playback continues. */
    mpvSurfaceHidden: false,
    mpvHwdec: '',
    mpvVo: '',
    mpvSubtitle: '',
    heartbeatOn: false,
    heartbeatSeed: 0,
    heartbeatPlaylist: 0,
    biliMaxQn: Number(localStorage.getItem('wplayer.biliMaxQn') || '0') || 0,
    _toastSeq: 1,
    _endedLock: false,
  }),
  getters: {
    current(state): MediaItem | null { return state.index >= 0 ? state.queue[state.index] ?? null : null },
    isVideo(state): boolean { const c = this.current; return !!c && c.kind === 'video' },
    progress(state): number { return state.durationMs > 0 ? Math.min(1, state.positionMs / state.durationMs) : 0 },
    activeLyric(state): LyricLine | null { return state.activeLine >= 0 ? state.lyrics?.lines[state.activeLine] ?? null : null },
    qualityLabel(state): string { return state.qualities.find((q) => q.qn === state.qualityQn)?.label ?? '' },
  },
  actions: {
    toast(text: string, kind: Toast['kind'] = 'info') {
      const id = this._toastSeq++
      this.toasts.push({ id, kind, text })
      window.setTimeout(() => { this.toasts = this.toasts.filter((t) => t.id !== id) }, kind === 'error' ? 4200 : 2600)
    },

    /** 心动模式：网易云官方 intelligence/list，参数与 kaoyan-helper 一致（songId,type,playlistId,startMusicId,count）。 */
    async startHeartbeat(songId: number, playlistId: number) {
      const list = await api.neIntelligence(songId, playlistId)
      if (!list.length) { this.toast('心动模式暂时没有可用歌曲', 'info'); return 0 }
      this.queue = [...list]; this.index = 0; this.heartbeatOn = true; this.heartbeatSeed = songId; this.heartbeatPlaylist = playlistId
      await this.startCurrent(0, true)
      this.toast('心动模式已开启：' + list.length + ' 首', 'success')
      return list.length
    },
    stopHeartbeat() { this.heartbeatOn = false },
    async init() {
      if (!isTauri()) return
      await listen<AudioStatus>('audio://status', (s) => this.onAudioStatus(s))
      await listen<number[]>('audio://spectrum', (arr) => {
        // The spectrum only feeds visible visuals. Keep the array on the Now Playing / Home stages and drop it during video playback or background pages to avoid needless reactive updates.
        if (this.stage !== 'video' && (this.stage === 'now' || this.stage === 'pages')) this.spectrum = arr
      })
      try { const s = await api.audioStatus(); this.onAudioStatus(s); this.volume = s.volume || this.volume } catch { /* engine not ready yet */ }
      await listen<string>('media://key', (action) => this.handleMediaKey(action))
      await listen('lyrics://toggle', () => { void this.toggleDesktopLyrics() })
      await listen('lyrics://lock-toggle', () => { void this.toggleLyricsLock() })
    },

    onAudioStatus(s: AudioStatus) {
      // While a video is the current item, the Rust audio engine is idle and its late events must not override video state.
      if (this.isVideo) return
      if (s.trackId && this.current && s.trackId !== this.current.id && s.state !== 'idle' && s.state !== 'stopped') return
      this.engineState = s.state
      if (s.durationMs > 0) this.durationMs = s.durationMs
      if (s.state !== 'stopped' && s.state !== 'idle') this.positionMs = s.positionMs
      const wasPlaying = this.playing
      this.playing = s.state === 'playing'
      if (wasPlaying !== this.playing) this.updateTrayTitle()
      this.loading = s.state === 'loading'
      if (s.state === 'ended') this.onEnded()
      if (s.state === 'error') { this.toast('音频引擎无法播放当前曲目', 'error'); this.playing = false }
      this.updateActiveLine()
      if (this.lyricsWindowOpen && this.playing) this.syncLyricsWindow()
    },

    updateActiveLine() {
      if (!this.lyrics?.synced) { this.activeLine = -1; return }
      const t = this.positionMs + this.lyricOffsetMs
      const lines = this.lyrics.lines
      let idx = -1
      for (let i = 0; i < lines.length; i++) { if (lines[i].startMs <= t) idx = i; else break }
      if (idx !== this.activeLine) { this.activeLine = idx; if (this.lyricsWindowOpen) this.syncLyricsWindow() }
    },

    // ── Stage / navigation ──────────────────────────────────────────────
    /** Open the lyric / now-playing stage for the current audio track. */
    openNowStage() { if (!this.current) return; if (this.isVideo) { this.stage = 'video'; return } this.stage = 'now' },
    /** Leave any overlay stage and return to the normal routed pages. Playback continues. */
    backToPages() { this.stage = 'pages' },
    /** Show the video stage again for the current video item. */
    showVideoStage() { if (this.isVideo) this.stage = 'video' },
    /** Video "back" button: video keeps playing in the background while the pages are shown. */
    leaveVideoStage() { if (this.stage === 'video') this.stage = 'pages' },
    attachVideo(el: HTMLVideoElement | null) { this.videoEl = el ? markRaw(el) : null },

    // ── Queue management ────────────────────────────────────────────────
    async playItem(item: MediaItem, opts: { startMs?: number; autoplay?: boolean } = {}) {
      const existing = this.queue.findIndex((q) => q.id === item.id)
      if (existing >= 0) this.index = existing
      else {
        if (this.index >= 0 && this.index < this.queue.length - 1) { this.queue.splice(this.index + 1, 0, item); this.index += 1 }
        else { this.queue.push(item); this.index = this.queue.length - 1 }
      }
      await this.startCurrent(opts.startMs ?? 0, opts.autoplay ?? true)
    },
    async playQueue(items: MediaItem[], startIndex = 0) {
      if (!items.length) return
      this.heartbeatOn = false
      this.queue = [...items]; this.index = Math.max(0, Math.min(startIndex, items.length - 1))
      await this.startCurrent(0, true)
    },
    enqueue(items: MediaItem[], next = false) {
      if (!items.length) return
      if (next && this.index >= 0) this.queue.splice(this.index + 1, 0, ...items)
      else this.queue.push(...items)
      this.toast(`已加入播放队列 · ${items.length} 首`, 'success')
    },
    removeFromQueue(i: number) {
      if (i < 0 || i >= this.queue.length) return
      this.queue.splice(i, 1)
      if (i < this.index) this.index -= 1
      else if (i === this.index) { if (this.queue.length === 0) this.stopAll(); else { this.index = Math.min(this.index, this.queue.length - 1); void this.startCurrent(0, this.playing) } }
    },
    clearQueue() { this.stopAll(); this.queue = []; this.index = -1 },
    moveInQueue(from: number, to: number) {
      if (from === to || from < 0 || to < 0 || from >= this.queue.length || to >= this.queue.length) return
      const [it] = this.queue.splice(from, 1); this.queue.splice(to, 0, it)
      const cur = this.current
      if (cur) this.index = this.queue.findIndex((q) => q.id === cur.id)
    },

    async startCurrent(startMs = 0, autoplay = true) {
      const item = this.current
      if (!item) return
      const wasVideo = this.isVideo
      this.playing = autoplay
      this.loading = true
      this.positionMs = startMs
      this.durationMs = item.durationMs || 0
      this.activeLine = -1
      this.lyrics = null
      this.qualities = []
      this.qualityQn = 0
      void this.applyPalette(item)
      this.remember(item)
      this.updateTrayTitle()
      if (this.lyricsWindowOpen) this.syncLyricsWindow()
      try {
        if (item.kind === 'video') {
          // Video: bring the video stage to front, stop the Rust audio engine, then resolve and play.
          this.stage = 'video'
          if (!wasVideo || !this.videoEl) await api.audioStop().catch(() => {})
          await this.waitForVideoEl()
          this.teardownVideo()
          this.mpvActive = false; this.mpvHwdec = ''; this.mpvVo = ''; this.mpvSubtitle = ''
          if (item.source === 'local') await this.startLocalVideo(item, startMs, autoplay)
          else if (item.source === 'bilibili') await this.startBilibili(item, startMs, autoplay)
          else throw new Error('不支持的视频来源')
        } else {
          if (this.stage === 'video') this.stage = 'pages'
          if (this.mpvActive) await api.mpvStop().catch(() => {})
          this.teardownVideo()
          if (wasVideo) await api.audioStop().catch(() => {})
          if (item.source === 'local') await this.startRustAudio(item, startMs, autoplay, item.localPath ?? '', item.durationMs)
          else if (item.source === 'netease') await this.startRustAudio(item, startMs, autoplay, '', item.durationMs)
        }
      } catch (e) {
        this.loading = false; this.playing = false
        this.toast((e as Error).message || '播放失败', 'error')
      }
    },

    async handleMediaKey(action: string) {
      if (action === 'play_pause') await this.toggle()
      else if (action === 'next') await this.next()
      else if (action === 'prev') await this.prev()
      else if (action === 'stop') await this.stopAll()
      else if (action === 'desktop_lyrics') await this.toggleDesktopLyrics()
      else if (action === 'lyrics_lock') await this.toggleLyricsLock()
    },
    async toggleDesktopLyrics() {
      if (!isTauri()) { this.toast('桌面歌词仅在桌面端可用', 'info'); return }
      try {
        const open = await api.lyricsWindowState(); await api.lyricsWindowSet(!open);
        // The window creation runs on a blocking worker; wait until the webview reports it exists before broadcasting.
        if (!open) { for (let i = 0; i < 20; i++) { await sleep(120); if (await api.lyricsWindowState().catch(() => false)) break } }
        this.lyricsWindowOpen = !open
        if (!open) { await api.lyricsWindowSetLocked(false).catch(() => {}); await sleep(200); this.syncLyricsWindow(); this.toast('桌面歌词已开启', 'success') } else { await api.lyricsWindowSetLocked(false).catch(() => {}); this.toast('桌面歌词已关闭', 'info') }
      } catch (e) { this.toast((e as Error).message, 'error') }
    },
    async toggleLyricsLock() {
      if (!isTauri()) return
      try { const cur = await api.lyricsWindowGetLocked().catch(() => false); await api.lyricsWindowSetLocked(!cur); this.toast(!cur ? '桌面歌词已锁定（鼠标穿透）· 托盘菜单或 Alt+Shift+U 解锁' : '桌面歌词已解锁，可拖动与设置', 'info') } catch (e) { this.toast((e as Error).message, 'error') }
    },
    syncLyricsWindow() {
      const c = this.current
      const payload = { title: c?.title ?? '', subtitle: c?.subtitle ?? '', lines: this.lyrics?.synced ? this.lyrics.lines.map((l) => ({ startMs: l.startMs, text: l.text, translation: l.translation ?? null })) : [], positionMs: this.positionMs, playing: this.playing, accent: this.palette.a, accentB: this.palette.b }
      broadcastLyrics(payload)
      try { localStorage.setItem('wplayer.lyricsState', JSON.stringify(payload)) } catch { /* ignore */ }
      // Direct Tauri event to the lyrics window: more reliable than BroadcastChannel right after the window is created.
      if (isTauri()) void api.lyricsBroadcast(payload as any).catch(() => {})
    },

    updateTrayTitle() {
      if (!isTauri()) return
      const c = this.current
      const t = c ? (this.playing ? '▶ ' : '⏸ ') + c.title + ' — ' + c.subtitle + ' · WPlayer' : 'WPlayer · 极光声场'
      api.traySetTitle(t).catch(() => {})
    },
    async waitForVideoEl(timeoutMs = 4000) {
      const t0 = Date.now()
      while (!this.videoEl && Date.now() - t0 < timeoutMs) await sleep(30)
      if (!this.videoEl) throw new Error('视频舞台尚未就绪')
    },

    async startRustAudio(item: MediaItem, startMs: number, autoplay: boolean, localPath: string, durationMs: number) {
      if (!isTauri()) throw new Error('需要在 WPlayer 桌面端中播放')
      let path = localPath
      if (item.source === 'netease') {
        this.loading = true
        const id = Number(item.nativeId ?? item.id.replace('ne:', ''))
        const quality = (localStorage.getItem('wplayer.neteaseQuality') || 'exhigh')
        // Local cache first: once a track has been fetched, replay/seek/next never hit the network again.
        const cached = await api.audioCacheGet(item.id, 'mp3').catch(() => null)
        if (cached) {
          if (this.current?.id !== item.id) return
          this.playing = autoplay
          void this.loadLyrics(item)
          await api.audioLoad(cached, item.id, autoplay, startMs, durationMs || undefined)
          await api.audioSetVolume(this.volume)
          this.remember(item)
          return
        }
        const resolved = await api.neSongUrl(id, quality)
        if (resolved.trial) this.toast('当前账号仅可试听该歌曲片段', 'info')
        if (this.current?.id !== item.id) return
        this.loading = true
        this.playing = autoplay
        void this.loadLyrics(item)
        // Download to the local cache before playback: decoding a local file avoids network jitter and
        // gives the Rust engine exact seek/duration behaviour. The URL itself is fetched with the
        // required Referer/User-Agent headers on the Rust side.
        await api.audioLoadUrl(resolved.url, item.id, autoplay, startMs, durationMs || undefined, 'mp3')
        await api.audioSetVolume(this.volume)
        this.remember(item)
        void api.markPlayed(item.id, 'audio').catch(() => {})
        return
      }
      void this.loadLyrics(item)
      await api.audioLoad(path, item.id, autoplay, startMs, durationMs || undefined)
      await api.audioSetVolume(this.volume)
    },

    async loadLyrics(item: MediaItem) {
      this.lyricsLoading = true
      try {
        if (item.source === 'netease') {
          const id = Number(item.nativeId ?? item.id.replace('ne:', ''))
          const lyr = await api.neLyric(id)
          if (this.current?.id === item.id) { this.lyrics = markRaw(lyr); this.updateActiveLine(); if (this.lyricsWindowOpen) this.syncLyricsWindow() }
        } else if (item.source === 'local') {
          const lyr = await loadLocalLyrics(item)
          if (this.current?.id === item.id) { this.lyrics = lyr ? markRaw(lyr) : null; this.updateActiveLine(); if (this.lyricsWindowOpen) this.syncLyricsWindow() }
        }
      } catch { /* lyrics are optional */ } finally { this.lyricsLoading = false }
    },

    async startLocalVideo(item: MediaItem, startMs: number, autoplay: boolean) {
      const el = this.videoEl
      if (!el) throw new Error('视频舞台尚未就绪')
      if (!isTauri() || !item.localPath) throw new Error('需要在桌面端播放本地视频')
      // Prefer the native libmpv engine: hardware decoding (D3D11VA/DXVA2/NVDEC), libass subtitle
      // tracks (MKV/ASS/PGS) and its own GPU renderer. Falls back to the WebView <video> if the DLL
      // is unavailable.
      try {
        if (await api.mpvAvailable()) {
          const st = await api.mpvOpen(item.localPath, startMs, !autoplay, false, item.title)
          this.mpvActive = true; this.engineState = 'playing'; this.loading = false
          this.playing = !st.paused && autoplay
          await api.mpvSetVolume(this.muted ? 0 : this.volume).catch(() => {})
          void this.applyMpvPrefs()
          return
        }
      } catch (e) { this.toast('原生硬解引擎不可用，已回退到内置播放：' + ((e as Error).message || ''), 'info') }
      const { convertFileSrc } = await import('@tauri-apps/api/core')
      el.src = convertFileSrc(item.localPath)
      el.load()
      await this.playVideoElement(el, startMs, autoplay)
    },
    async applyMpvPrefs() {
      const subOn = localStorage.getItem('wplayer.subVisible') !== '0'
      await api.mpvSetSubVisibility(subOn).catch(() => {})
      const rate = Number(localStorage.getItem('wplayer.videoRate') || '1') || 1
      if (rate !== 1) await api.mpvSetRate(rate).catch(() => {})
      const subSize = localStorage.getItem('wplayer.subSize')
      if (subSize) await api.mpvSetOption('sub-font-size', subSize).catch(() => {})
    },

    async startBilibili(item: MediaItem, startMs: number, autoplay: boolean, opts: { qn?: number } = {}) {
      if (!isTauri()) throw new Error('需要在桌面端播放 B 站视频')
      const el = this.videoEl
      if (!el) throw new Error('视频舞台尚未就绪')
      const bvid = item.nativeId ?? item.id.replace('bili:', '')
      this.loading = true; this.videoResolving = true
      try {
        let cid = item.cid ?? 0
        let duration = item.durationMs
        if (!cid) { const d = await api.biliView(bvid); cid = d.item.cid ?? 0; duration = d.item.durationMs; item.cid = cid; item.durationMs = duration }
        if (this.current?.id !== item.id) return
        const cap = Number(localStorage.getItem('wplayer.biliMaxQn') || this.biliMaxQn || 0) || 0
        this.biliMaxQn = cap
        let qn = opts.qn ?? (this.qualityQn || 80)
        if (cap > 0 && qn > cap) qn = cap
        const info = await api.biliPlayurlCapped(bvid, cid, qn, cap)
        if (cap > 0 && info.quality > cap) {
          // The server ignored the cap: keep the lower stream list by filtering above the cap.
          info.videos = info.videos.filter((v) => v.id <= cap)
          if (info.videos.length === 0 && info.progressive.length === 0) throw new Error('当前清晰度上限不可用，请调高清晰度上限')
        }
        if (this.current?.id !== item.id) return
        const stream = info.progressive[0]
        const mpvOk = await api.mpvAvailable().catch(() => false)
        if (!stream && !(mpvOk && info.videos.length)) throw new Error('该视频暂未返回可直接播放的视频流（可能需要登录或仅提供 DASH）')
        this.qualityQn = info.quality || qn
        this.durationMs = duration || this.durationMs
        this.teardownVideo(false)
        if (mpvOk && (info.videos.length || stream)) {
          // Prefer DASH: pick the best video stream for the resolved quality and the highest-bitrate audio stream, both streamed through the local proxy that attaches Referer/Cookie.
          try {
            let vurl = ''; let aurl = ''
            if (info.videos.length) {
              const same = info.videos.filter((v) => v.id === info.quality)
              const pool = same.length ? same : info.videos
              const best = [...pool].sort((a, b) => b.bandwidth - a.bandwidth)[0]
              vurl = await api.proxyUrl(best.url, 'https://www.bilibili.com/')
              const audios = [...info.audios].sort((a, b) => b.bandwidth - a.bandwidth)
              if (audios.length) aurl = await api.proxyUrl(audios[0].url, 'https://www.bilibili.com/')
            } else if (stream) {
              vurl = await api.proxyUrl(stream.url, 'https://www.bilibili.com/')
            }
            if (vurl) {
              this.mpvActive = false
              const st = await api.mpvOpen(vurl, startMs, !autoplay, false, item.title)
              this.mpvActive = true; this.engineState = 'playing'; this.loading = false; this.playing = !st.paused && autoplay
              if (aurl) { await api.mpvAudioAdd(aurl).catch((e) => this.toast('音频轨加载失败：' + (e as Error).message, 'error')) }
              await api.mpvSetVolume(this.muted ? 0 : this.volume).catch(() => {})
              void this.applyMpvPrefs()
            }
          } catch (e) { this.mpvActive = false; this.toast('硬解引擎启动失败，已回退内置播放：' + ((e as Error).message || ''), 'info') }
        }
        if (!this.mpvActive) {
          if (!stream) throw new Error('该视频暂未返回可直接播放的 MP4 流（可能需要登录或仅提供 DASH）')
          const local = await api.proxyUrl(stream.url, 'https://www.bilibili.com/')
          el.src = local; el.load()
          await this.playVideoElement(el, startMs, autoplay)
        }
        // Probe available qualities & fetch danmaku in the background (do not block playback).
        const itemId = item.id
        api.biliQualitiesFull(bvid, cid, Math.max(80, this.qualityQn)).then((list) => { if (this.current?.id === itemId) this.qualities = markRaw(list) }).catch(() => api.biliQualities(bvid, cid, this.qualityQn).then((list) => { if (this.current?.id === itemId) this.qualities = markRaw(list) }).catch(() => {}))
        api.biliDanmaku(cid, duration).then((list) => { if (this.current?.id === itemId) this.danmaku = markRaw(list) }).catch(() => { if (this.current?.id === itemId) this.danmaku = [] })
      } finally { this.videoResolving = false; this.loading = false }
    },

    async setBilibiliQuality(qn: number) {
      const item = this.current
      if (!item || item.source !== 'bilibili') return
      const el = this.videoEl
      const t = el ? Math.round(el.currentTime * 1000) : this.positionMs
      const wasPlaying = el ? !el.paused : this.playing
      if (qn === this.qualityQn) { this.toast('已经是当前清晰度', 'info'); return }
      const cap = this.biliMaxQn
      if (cap > 0 && qn > cap) { this.toast('该清晰度超过当前清晰度上限，请先在设置中调高上限', 'info'); return }
      const label = this.qualities.find((q) => q.qn === qn)?.label ?? String(qn)
      this.toast(`正在切换到 ${label}…`, 'info')
      try { await this.startBilibili(item, t, wasPlaying, { qn }) } catch (e) { this.toast((e as Error).message, 'error') }
    },

    async playVideoElement(el: HTMLVideoElement, startMs: number, autoplay: boolean) {
      await new Promise<void>((resolve, reject) => {
        const onReady = () => { cleanup(); if (startMs > 0) { try { el.currentTime = startMs / 1000 } catch { /* ignore */ } } resolve() }
        const onErr = () => { cleanup(); reject(new Error('视频解码或加载失败')) }
        const cleanup = () => { el.removeEventListener('loadedmetadata', onReady); el.removeEventListener('error', onErr) }
        el.addEventListener('loadedmetadata', onReady); el.addEventListener('error', onErr)
      })
      el.volume = this.volume; el.muted = this.muted
      if (autoplay) { try { await el.play() } catch { /* autoplay may need gesture */ } }
      this.playing = autoplay && !el.paused
    },

    teardownVideo(clearDanmaku = true) {
      // Switching between videos relies on mpv's loadfile-replace; leaving video stops the engine explicitly.
      if (this.mpvActive) { this.mpvActive = false; void api.mpvSetBounds(0, 0, 0, 0, false).catch(() => {}) }
      const el = this.videoEl
      if (el) { try { el.pause(); el.removeAttribute('src'); el.load() } catch { /* ignore */ } }
      if (clearDanmaku) { this.danmaku = []; this.qualities = [] }
    },

    async applyPalette(item: MediaItem) {
      this.palette = { ...FALLBACK_PALETTE }
      let src = item.coverUrl ?? ''
      if (!src && item.source === 'local' && item.kind === 'audio' && isTauri()) {
        try { const tracks = await api.tracks(); src = tracks.find((t) => t.id === item.id)?.cover ?? '' } catch { /* ignore */ }
      }
      if (!src && item.source === 'netease' && item.coverUrl && isTauri()) { try { src = await api.fetchCover(item.coverUrl) } catch { src = '' } }
      if (!src) return
      if (!src.startsWith('data:')) { try { src = await api.fetchCover(src, item.source === 'bilibili' ? 'https://www.bilibili.com/' : undefined) } catch { return } }
      if (this.current?.id !== item.id) return
      const pal = await paletteFromImage(src)
      if (this.current?.id === item.id) this.palette = pal
    },

    remember(item: MediaItem) {
      this.history = [item, ...this.history.filter((h) => h.id !== item.id)].slice(0, 60)
      try { localStorage.setItem('wplayer.history', JSON.stringify(this.history.slice(0, 30))) } catch { /* ignore */ }
    },

    // ── Transport ───────────────────────────────────────────────────────
    async toggle() {
      const item = this.current
      if (!item) return
      if (this.isVideo) {
        if (this.mpvActive) {
          const next = !this.playing
          await api.mpvSetPause(!next).catch(() => {})
          this.playing = next
          return
        }
        const el = this.videoEl
        if (!el) return
        if (el.paused) { await el.play().catch(() => {}); this.playing = !el.paused } else { el.pause(); this.playing = false }
        return
      }
      if (this.engineState === 'idle' || this.engineState === 'stopped' || this.engineState === 'ended') { await this.startCurrent(this.positionMs, true); return }
      await api.audioToggle()
    },
    async pause() { if (this.isVideo) { if (this.mpvActive) { await api.mpvSetPause(true).catch(() => {}) } else this.videoEl?.pause(); this.playing = false } else { await api.audioPause() } },
    async play() { if (this.isVideo) { if (this.mpvActive) { await api.mpvSetPause(false).catch(() => {}) } else { await this.videoEl?.play().catch(() => {}) } this.playing = true } else { await api.audioPlay() } },
    async seek(ms: number) {
      ms = Math.max(0, Math.min(ms, this.durationMs || ms))
      this.positionMs = ms
      if (this.isVideo) { if (this.mpvActive) await api.mpvSeek(ms).catch(() => {}); else if (this.videoEl) this.videoEl.currentTime = ms / 1000 }
      else { this.positionMs = ms; await api.audioSeek(ms) }
      this.updateActiveLine()
      if (this.lyricsWindowOpen) this.syncLyricsWindow()
    },
    async seekRatio(r: number) { await this.seek(Math.round(Math.max(0, Math.min(1, r)) * (this.durationMs || 0))) },
    async setVolume(v: number) {
      this.volume = Math.max(0, Math.min(1, v)); this.muted = false
      localStorage.setItem('wplayer.volume', String(this.volume))
      await api.audioSetVolume(this.volume).catch(() => {})
      if (this.videoEl) { this.videoEl.volume = this.volume; this.videoEl.muted = false }
      if (this.mpvActive) await api.mpvSetVolume(this.muted ? 0 : this.volume).catch(() => {})
    },
    async toggleMute() {
      this.muted = !this.muted
      await api.audioSetVolume(this.muted ? 0 : this.volume).catch(() => {})
      if (this.videoEl) this.videoEl.muted = this.muted
      if (this.mpvActive) await api.mpvSetVolume(this.muted ? 0 : this.volume).catch(() => {})
    },
    async next(auto = false) {
      if (!this.queue.length) return
      if (auto && this.repeat === 'one') { if (this.isVideo) { if (this.mpvActive) { await api.mpvSeek(0).catch(() => {}); await api.mpvSetPause(false).catch(() => {}) } else if (this.videoEl) { this.videoEl.currentTime = 0; await this.videoEl.play().catch(() => {}) } } else { await api.audioSeek(0); await api.audioPlay() } return }
      if (this.shuffle && this.queue.length > 1) {
        let n = this.index; while (n === this.index) n = Math.floor(Math.random() * this.queue.length)
        this.index = n
      } else if (this.index < this.queue.length - 1) this.index += 1
      else if (this.repeat === 'all' || !auto) this.index = 0
      else { this.playing = false; this.engineState = 'stopped'; this.positionMs = 0; return }
      await this.startCurrent(0, true)
    },
    async prev() {
      if (!this.queue.length) return
      if (this.positionMs > 3000) { await this.seek(0); return }
      this.index = this.index > 0 ? this.index - 1 : this.queue.length - 1
      await this.startCurrent(0, true)
    },
    onEnded() {
      if (this._endedLock) return
      this._endedLock = true; window.setTimeout(() => { this._endedLock = false }, 400)
      void this.next(true)
    },
    async setVideoRate(r: number) { localStorage.setItem('wplayer.videoRate', String(r)); if (this.mpvActive) await api.mpvSetRate(r).catch(() => {}); if (this.videoEl) this.videoEl.playbackRate = r },
    async stopAll() {
      if (this.mpvActive) await api.mpvStop().catch(() => {})
      this.teardownVideo(); await api.audioStop().catch(() => {})
      this.playing = false; this.positionMs = 0; this.engineState = 'stopped'; this.spectrum.fill(0)
      if (this.stage === 'video') this.stage = 'pages'
    },
    cycleRepeat() { this.repeat = this.repeat === 'off' ? 'all' : this.repeat === 'all' ? 'one' : 'off' },
    toggleShuffle() { this.shuffle = !this.shuffle },
    toggleDanmaku() { this.danmakuOn = !this.danmakuOn },
    setLyricOffset(ms: number) { this.lyricOffsetMs = ms; this.updateActiveLine() },
    restoreHistory() { try { const raw = localStorage.getItem('wplayer.history'); if (raw) this.history = JSON.parse(raw) } catch { /* ignore */ } this.volume = Number(localStorage.getItem('wplayer.volume') ?? '0.85') || 0.85 },
  },
})

/** Load sidecar .lrc / .yrc file for a local track through Tauri's asset protocol. */
async function loadLocalLyrics(item: MediaItem): Promise<Lyrics | null> {
  const p = item.localPath ?? ''
  if (!p || !isTauri()) return null
  try {
    const { convertFileSrc } = await import('@tauri-apps/api/core')
    const base = p.replace(/\.[^.\\/]+$/, '')
    for (const ext of ['lrc', 'LRC', 'yrc']) {
      try {
        const res = await fetch(convertFileSrc(base + '.' + ext))
        if (!res.ok) continue
        const text = await res.text()
        const parsed = parseLrcText(text)
        if (parsed.lines.length) return parsed
      } catch { /* try next */ }
    }
  } catch { /* ignore */ }
  return null
}

export function parseLrcText(text: string): Lyrics {
  const lines: LyricLine[] = []
  for (const raw of text.split(/\r?\n/)) {
    const tags = [...raw.matchAll(/\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]/g)]
    if (!tags.length) continue
    const content = raw.replace(/\[[^\]]+\]/g, '').trim()
    if (!content) continue
    for (const m of tags) {
      const frac = m[3] ? Number(m[3].padEnd(3, '0').slice(0, 3)) : 0
      lines.push({ startMs: Number(m[1]) * 60000 + Number(m[2]) * 1000 + frac, text: content, words: [] })
    }
  }
  lines.sort((a, b) => a.startMs - b.startMs)
  for (let i = 0; i < lines.length; i++) lines[i].endMs = lines[i + 1]?.startMs ?? null
  return { synced: lines.some((l) => l.startMs > 0), lines, instrumental: false, provider: 'local' }
}

export { trackToItem, videoToItem }