import { defineStore } from 'pinia'
import { api, listen, isTauri, type AudioStatus, type LyricLine, type Lyrics, type MediaItem, type Track, type VideoItem, type Danmaku } from '@/api'
import { paletteFromImage, FALLBACK_PALETTE, type Palette } from '@/lib/palette'

export type RepeatMode = 'off' | 'all' | 'one'
export interface Toast { id: number; kind: 'info' | 'success' | 'error'; text: string }

function trackToItem(t: Track): MediaItem {
  return { id: t.id, source: 'local', kind: 'audio', title: t.title, subtitle: t.artist, artists: [{ name: t.artist }], album: t.album || null, coverUrl: t.cover ?? null, durationMs: t.durationMs, badges: [t.format, ...(t.bitDepth >= 24 ? ['Hi-Res'] : [])].filter(Boolean), nativeId: t.id, webUrl: null, localPath: t.filePath }
}
function videoToItem(v: VideoItem): MediaItem {
  return { id: v.id, source: 'local', kind: 'video', title: v.title, subtitle: v.format + ' 本地视频', artists: [], album: null, coverUrl: null, durationMs: v.durationMs, badges: ['本地视频', v.format], nativeId: v.id, webUrl: null, localPath: v.filePath }
}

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
    videoEl: null as HTMLVideoElement | null,
    videoObjectUrl: '' as string,
    videoResolving: false,
    danmaku: [] as Danmaku[],
    danmakuOn: true,
    audioModeForVideo: false, // "listen only" mode for video items
    fullPlayerOpen: false,
    _toastSeq: 1,
    _startedAt: 0,
    _pendingSeek: 0,
    _endedLock: false,
  }),
  getters: {
    current(state): MediaItem | null { return state.index >= 0 ? state.queue[state.index] ?? null : null },
    isVideo(state): boolean { const c = this.current; return !!c && c.kind === 'video' },
    progress(state): number { return state.durationMs > 0 ? Math.min(1, state.positionMs / state.durationMs) : 0 },
    activeLyric(state): LyricLine | null { return state.activeLine >= 0 ? state.lyrics?.lines[state.activeLine] ?? null : null },
  },
  actions: {
    toast(text: string, kind: Toast['kind'] = 'info') {
      const id = this._toastSeq++
      this.toasts.push({ id, kind, text })
      window.setTimeout(() => { this.toasts = this.toasts.filter((t) => t.id !== id) }, kind === 'error' ? 4200 : 2600)
    },

    async init() {
      if (!isTauri()) return
      await listen<AudioStatus>('audio://status', (s) => this.onAudioStatus(s))
      await listen<number[]>('audio://spectrum', (arr) => { this.spectrum = arr })
      try {
        const s = await api.audioStatus(); this.onAudioStatus(s); this.volume = s.volume || this.volume
      } catch { /* engine not ready yet */ }
    },

    onAudioStatus(s: AudioStatus) {
      // Ignore engine updates belonging to a previously loaded track while a new one is resolving.
      if (this.isVideo && !this.audioModeForVideo) return
      if (s.trackId && this.current && s.trackId !== this.current.id && s.state !== 'idle' && s.state !== 'stopped') return
      this.engineState = s.state
      if (s.durationMs > 0) this.durationMs = s.durationMs
      if (s.state !== 'stopped' && s.state !== 'idle') this.positionMs = s.positionMs
      this.playing = s.state === 'playing'
      this.loading = s.state === 'loading'
      if (s.state === 'ended') this.onEnded()
      if (s.state === 'error') { this.toast('音频引擎无法播放当前曲目', 'error'); this.playing = false }
      this.updateActiveLine()
    },

    updateActiveLine() {
      if (!this.lyrics?.synced) { this.activeLine = -1; return }
      const t = this.positionMs + this.lyricOffsetMs
      const lines = this.lyrics.lines
      let idx = -1
      for (let i = 0; i < lines.length; i++) { if (lines[i].startMs <= t) idx = i; else break }
      if (idx !== this.activeLine) this.activeLine = idx
    },

    // ── Queue management ────────────────────────────────────────────────
    async playItem(item: MediaItem, opts: { startMs?: number; autoplay?: boolean } = {}) {
      const existing = this.queue.findIndex((q) => q.id === item.id)
      if (existing >= 0) this.index = existing
      else {
        // Insert after current when playing from a list, otherwise append.
        if (this.index >= 0 && this.index < this.queue.length - 1) { this.queue.splice(this.index + 1, 0, item); this.index += 1 }
        else { this.queue.push(item); this.index = this.queue.length - 1 }
      }
      await this.startCurrent(opts.startMs ?? 0, opts.autoplay ?? true)
    },
    async playQueue(items: MediaItem[], startIndex = 0) {
      if (!items.length) return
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
      this.playing = autoplay
      this.loading = true
      this.positionMs = startMs
      this.durationMs = item.durationMs || 0
      this.activeLine = -1
      this.lyrics = null
      this.audioModeForVideo = false
      this._pendingSeek = startMs
      this.teardownVideo()
      if (item.kind === 'video') { await api.audioStop().catch(() => {}) }
      void this.applyPalette(item)
      this.remember(item)
      try {
        if (item.source === 'local') {
          if (item.kind === 'video') await this.startLocalVideo(item, startMs, autoplay)
          else await this.startRustAudio(item, startMs, autoplay, item.localPath ?? '', item.durationMs)
        } else if (item.source === 'netease') {
          await this.startRustAudio(item, startMs, autoplay, '', item.durationMs)
        } else if (item.source === 'bilibili') {
          await this.startBilibili(item, startMs, autoplay)
        }
      } catch (e) {
        this.loading = false; this.playing = false
        this.toast((e as Error).message || '播放失败', 'error')
      }
    },

    async startRustAudio(item: MediaItem, startMs: number, autoplay: boolean, localPath: string, durationMs: number) {
      if (!isTauri()) throw new Error('需要在 WPlayer 桌面端中播放')
      let path = localPath
      if (item.source === 'netease') {
        this.loading = true
        const id = Number(item.nativeId ?? item.id.replace('ne:', ''))
        const quality = (localStorage.getItem('wplayer.neteaseQuality') || 'exhigh')
        const resolved = await api.neSongUrl(id, quality)
        if (resolved.trial) this.toast('当前账号仅可试听该歌曲片段', 'info')
        if (this.current?.id !== item.id) return // user skipped while resolving
        this.loading = true
        this.playing = autoplay
        void this.loadLyrics(item)
        const ext = (resolved.url.split('?')[0].split('.').pop() || 'mp3').toLowerCase()
        await api.audioLoadUrl(resolved.url, item.id, autoplay, startMs, durationMs || undefined, ['mp3', 'flac', 'm4a', 'aac', 'ogg', 'wav'].includes(ext) ? ext : 'mp3')
        await api.audioSetVolume(this.volume)
        return
      } else {
        void this.loadLyrics(item)
      }
      await api.audioLoad(path, item.id, autoplay, startMs, durationMs || undefined)
      await api.audioSetVolume(this.volume)
    },

    async loadLyrics(item: MediaItem) {
      this.lyricsLoading = true
      try {
        if (item.source === 'netease') {
          const id = Number(item.nativeId ?? item.id.replace('ne:', ''))
          const lyr = await api.neLyric(id)
          if (this.current?.id === item.id) { this.lyrics = lyr; this.updateActiveLine() }
        } else if (item.source === 'local') {
          this.lyrics = await loadLocalLyrics(item)
          this.updateActiveLine()
        }
      } catch { /* lyrics are optional */ } finally { this.lyricsLoading = false }
    },

    async startLocalVideo(item: MediaItem, startMs: number, autoplay: boolean) {
      const el = this.videoEl
      if (!el) { this.toast('视频舞台尚未就绪', 'error'); return }
      this.teardownVideo()
      if (!isTauri() || !item.localPath) throw new Error('需要在桌面端播放本地视频')
      const { convertFileSrc } = await import('@tauri-apps/api/core')
      el.src = convertFileSrc(item.localPath)
      el.load()
      await this.playVideoElement(el, startMs, autoplay)
    },

    async startBilibili(item: MediaItem, startMs: number, autoplay: boolean) {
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
        const info = await api.biliPlayurl(bvid, cid, 80, true)
        if (this.current?.id !== item.id) return
        const stream = info.progressive[0] ?? (await api.biliPlayurl(bvid, cid, 80, false)).progressive[0]
        if (!stream) throw new Error('该视频暂未返回可直接播放的 MP4 流（可能需要登录或仅提供 DASH）')
        const local = await api.proxyUrl(stream.url, 'https://www.bilibili.com/')
        this.teardownVideo()
        el.src = local; el.load()
        this.durationMs = duration || this.durationMs
        await this.playVideoElement(el, startMs, autoplay)
        // Danmaku (optional, non-blocking)
        api.biliDanmaku(cid, duration).then((list) => { if (this.current?.id === item.id) this.danmaku = list }).catch(() => { this.danmaku = [] })
      } finally { this.videoResolving = false; this.loading = false }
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

    teardownVideo() {
      const el = this.videoEl
      if (el) { try { el.pause(); el.removeAttribute('src'); el.load() } catch { /* ignore */ } }
      this.danmaku = []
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
      if (this.isVideo && !this.audioModeForVideo) {
        const el = this.videoEl
        if (!el) return
        if (el.paused) { await el.play().catch(() => {}) } else { el.pause() }
        this.playing = !el.paused
        return
      }
      if (this.engineState === 'idle' || this.engineState === 'stopped' || this.engineState === 'ended') { await this.startCurrent(this.positionMs, true); return }
      await api.audioToggle()
    },
    async pause() { if (this.isVideo && !this.audioModeForVideo) { this.videoEl?.pause(); this.playing = false } else { await api.audioPause() } },
    async play() { if (this.isVideo && !this.audioModeForVideo) { await this.videoEl?.play().catch(() => {}); this.playing = true } else { await api.audioPlay() } },
    async seek(ms: number) {
      ms = Math.max(0, Math.min(ms, this.durationMs || ms))
      this.positionMs = ms
      this._pendingSeek = ms
      if (this.isVideo && !this.audioModeForVideo) { if (this.videoEl) this.videoEl.currentTime = ms / 1000 }
      else await api.audioSeek(ms)
      this.updateActiveLine()
    },
    async seekRatio(r: number) { await this.seek(Math.round(Math.max(0, Math.min(1, r)) * (this.durationMs || 0))) },
    async setVolume(v: number) {
      this.volume = Math.max(0, Math.min(1, v)); this.muted = false
      localStorage.setItem('wplayer.volume', String(this.volume))
      await api.audioSetVolume(this.volume).catch(() => {})
      if (this.videoEl) { this.videoEl.volume = this.volume; this.videoEl.muted = false }
    },
    async toggleMute() {
      this.muted = !this.muted
      await api.audioSetVolume(this.muted ? 0 : this.volume).catch(() => {})
      if (this.videoEl) this.videoEl.muted = this.muted
    },
    async next(auto = false) {
      if (!this.queue.length) return
      if (auto && this.repeat === 'one') { await this.seek(0); await api.audioSeek(0); if (this.isVideo && this.videoEl) { this.videoEl.currentTime = 0; await this.videoEl.play().catch(() => {}) } else { await api.audioPlay() } return }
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
    async stopAll() {
      this.teardownVideo(); await api.audioStop().catch(() => {})
      this.playing = false; this.positionMs = 0; this.engineState = 'stopped'; this.spectrum.fill(0)
    },
    cycleRepeat() { this.repeat = this.repeat === 'off' ? 'all' : this.repeat === 'all' ? 'one' : 'off' },
    toggleShuffle() { this.shuffle = !this.shuffle },
    toggleDanmaku() { this.danmakuOn = !this.danmakuOn },
    setLyricOffset(ms: number) { this.lyricOffsetMs = ms; this.updateActiveLine() },
    restoreHistory() { try { const raw = localStorage.getItem('wplayer.history'); if (raw) this.history = JSON.parse(raw) } catch { /* ignore */ } this.volume = Number(localStorage.getItem('wplayer.volume') ?? '0.85') || 0.85 },
  },
})

/** Load sidecar .lrc / .yrc file for a local track through Tauri's fs plugin-less asset protocol. */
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