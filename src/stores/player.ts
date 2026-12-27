import { defineStore } from 'pinia'
import { markRaw } from 'vue'
import { api, listen, isTauri, type AudioStatus, type LyricLine, type Lyrics, type MediaItem, type Track, type VideoItem, type Danmaku, type QualityOption, type StreamInfo } from '@/api'
import { paletteFromImage, FALLBACK_PALETTE, type Palette } from '@/lib/palette'
import { desktopLyricLines, loadLocalLyricsWithFallback, withKaraokeFallback } from '@/lib/lyricTiming'
import { VIDEO_DECODE_MODES, normalizeDecodeMode, readVideoDecodeMode, VIDEO_DECODE_STORAGE_KEY, type VideoDecodeMode } from '@/lib/videoDecode'

import { normalizeVideoSyncMode, readVideoSyncMode, VIDEO_SYNC_STORAGE_KEY } from '@/lib/videoSync'
import { actualDecodeMatches, decodeModeOutcomeToast, settleDecodeOutcome } from '@/lib/decodeOutcome'
import { bestServedWithinCap, exceedsBiliQualityCap, readBiliQualityCap, writeBiliQualityCap } from '@/lib/biliQualityCap'
import { chooseQualityCapChangeTarget } from '@/lib/qualityCapTarget'
import { VIDEO_PROGRESS_KEY, applyVideoProgress, clearVideoProgressMap, readVideoProgress, removeVideoProgress, saveVideoProgress, videoResumePositionMs, formatVideoResumeTime, type VideoProgressMap } from '@/lib/videoProgress'
import { pickBestDashVideo } from '@/lib/biliStreamSelect'
import { neteaseAudioCacheKey } from '@/lib/neteaseAudioCache'
import { isRememberedTrialAudioInStorage, rememberTrialAudioInStorage } from '@/lib/neteaseTrialCache'
import { effectiveAudioVolume, readPersistedVolume, readSavedVolume } from '@/lib/audioVolume'
import { VIDEO_RATE_STORAGE_KEY, clampVideoRate, readPersistedVideoRate } from '@/lib/videoRate'
import { clampLyricOffset, lyricTimelineMs } from '@/lib/lyricOffset'
import { parseRecentHistory, rememberRecentItem } from '@/lib/recentHistory'
import { readNeteaseQuality, writeNeteaseQuality, type NeteaseQuality } from '@/lib/neteaseQuality'
import { normalizeSubFontSize, readSubVisible } from '@/lib/subtitleStyle'
import { moveQueueItem, moveQueueItemToPlayNext, playNextDestination, removeFromQueueIndex } from '@/lib/queueTools'
import { buildBiliStreamDiag, type BiliStreamDiag } from '@/lib/biliStreamReport'
import { AUDIO_ATTACH_READY_WAIT_MS, AUDIO_ATTACH_RETRY_DELAYS_MS, openFileReady, selectedTrackReady } from '@/lib/audioAttachGate'
import { useLibraryStore } from '@/stores/library'
import { audioStatusMatchesPendingSeek, AUDIO_SEEK_SETTLE_MS } from '@/lib/audioSeekTarget'

export type RepeatMode = 'off' | 'all' | 'one'
const LAST_AUDIBLE_VOLUME_KEY = 'wplayer.lastAudibleVolume'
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
    /** Most recent positive slider level; used when unmuting from an actual zero volume. */
    lastAudibleVolume: 0.8,
    muted: false,
    /** Single reactive source for the NetEase audio quality preference across playback, downloads and both views. */
    neteaseQuality: readNeteaseQuality() as NeteaseQuality,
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
    /** Resume bookmarks keyed by MediaItem id (local file / Bilibili archive/episode). */
    videoProgress: readVideoProgress() as VideoProgressMap,
    /** What the last playurl response actually delivered for the current Bilibili item (set after each open). */
    biliStreamDiag: null as BiliStreamDiag | null,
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
    biliMaxQn: readBiliQualityCap(),
    /** Hardware decoding mode persisted for local & Bilibili native video ("clear quality/frame-rate first" tunable). */
    videoDecodeMode: readVideoDecodeMode() as VideoDecodeMode,
    /** Display-sync (frame pacing) mode for native video: default 'display-resample' enables frame pacing at 60/120 fps; 'audio' restores render-all. */
    videoSyncMode: readVideoSyncMode(),
    _decodeChoiceId: 0,
    /** Latest display-sync edit token so an older rejected native call cannot roll back a newer saved choice. */
    _videoSyncChoiceId: 0,
    /** Monotonic token for playback-speed edits so an older delayed native mpvSetRate completion cannot leave the engine on a stale speed. */
    _videoRateChoiceId: 0,
    /** Monotonic token for master-volume/mute edits so an older delayed native mpvSetVolume completion cannot restore a stale audible level. */
    _videoVolumeChoiceId: 0,
    /** Monotonic token for play-pause choices so rapid double clicks/space presses resolve to the newest intent and a delayed old native reply cannot undo it. */
    _videoPauseChoiceId: 0,
    /** Monotonic token for progress seeks so an older delayed native mpvSeek completion cannot pull playback back after a newer seek choice. */
    _videoSeekChoiceId: 0,
    /** Pending audio seek target: native status can be emitted while a seek command is still queued. */
    _audioSeekGuard: null as null | { trackId: string; targetMs: number; choice: number; until: number },
    _audioSeekChoiceId: 0,
    /** Quality-preference edit token for NetEase reloads; older async stream lookups must not load stale quality after a newer edit. */
    _neteaseQualityChoiceId: 0,
    _decodeNoticeId: 0,
    _biliCapPlanId: 0,
    _biliAutoCapRequestId: 0,
    _biliAutoCapNoticeId: 0,
    /** Notice id of the current manual quality switch (distinct from the automatic follow-up notice) so it can be cleared on completion, new selection, or stop. */
    _biliManualNoticeId: 0,
    _biliAutoCapCommittedRequest: 0,
    /** Request id of an automatic native open whose mpvOpen reply is still awaited. A cap edit during this window saves immediately and is reconciled once this open settles. */
    _biliAutoCapNativePending: 0,
    /** Request id of any non-automatic (manual) native open still awaiting its mpvOpen reply, so a cap edit can invalidate and recover it instead of letting a stale higher tier finish. */
    _biliManualNativePending: 0,
    /** Item id whose danmaku list is currently loaded; keeps comments across quality switches and transient fetch failures. */
    _biliDanmakuItem: '',
    /** Request id of a manual native open invalidated by a cap edit. Its late reply is allowed to enter reconciliation despite the newer request identity. */
    _biliCapInvalidatedManualRequest: 0,
    /** Non-zero while a settled abandoned automatic or manual open is being reconciled to the newest ceiling. Cap edits during this recovery keep this owner alive; manual selection, stop or new playback clear it. */
    _biliAutoCapReconcileId: 0,
    _toastSeq: 1,
    _endedLock: false,
    _playEpoch: 0,
    _lyricsEpoch: 0,
    _mpvOpenId: 0,
    /** Each Bilibili open, including a same-item quality switch, supersedes and invalidates prior async results. */
    _biliRequestId: 0,
    _historySyncedAt: 0,
    _historyTimer: 0,
    _videoProgressSavedAt: 0,
    _videoProgressItemId: '',
    _videoProgressLastPos: 0,
    /** While an auto-resumed video seeks to its saved position, never let an early mpv sample near 0 overwrite that bookmark. */
    _videoResumeGuard: null as null | { id: string; targetMs: number; until: number },
  }),
  getters: {
    current(state): MediaItem | null { return state.index >= 0 ? state.queue[state.index] ?? null : null },
    isVideo(state): boolean { const c = this.current; return !!c && c.kind === 'video' },
    progress(state): number { return state.durationMs > 0 ? Math.min(1, state.positionMs / state.durationMs) : 0 },
    activeLyric(state): LyricLine | null { return state.activeLine >= 0 ? state.lyrics?.lines[state.activeLine] ?? null : null },
    qualityLabel(state): string { return state.qualities.find((q) => q.qn === state.qualityQn)?.label ?? '' },
    /** True while an automatic cap follow-up owns the video surface (native reply pending or latest-ceiling recovery in progress). */
    biliCapFollowupPending(state): boolean { return (!!state._biliAutoCapNativePending && state._biliAutoCapNativePending === state._biliRequestId) || (!!state._biliManualNativePending && (state._biliManualNativePending === state._biliRequestId || state._biliManualNativePending === state._biliCapInvalidatedManualRequest)) || !!state._biliAutoCapReconcileId },
    /** True when a cap change can require the store to reconcile an automatic follow-up or an active video, not only an already-playing native surface. */
    biliCapLiveFollowup(state): boolean { return !!state.mpvActive || (!!state._biliAutoCapRequestId && state._biliAutoCapRequestId === state._biliRequestId) || (!!state._biliAutoCapNativePending && state._biliAutoCapNativePending === state._biliRequestId) || (!!state._biliManualNativePending && state._biliManualNativePending === state._biliRequestId) || !!state._biliAutoCapReconcileId },
  },
  actions: {
    toast(text: string, kind: Toast['kind'] = 'info'): number {
      const id = this._toastSeq++
      this.toasts.push({ id, kind, text })
      window.setTimeout(() => { this.toasts = this.toasts.filter((t) => t.id !== id) }, kind === 'error' ? 4200 : 2600)
      return id
    },
    dismissToast(id: number) { if (id) this.toasts = this.toasts.filter((t) => t.id !== id) },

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
      // A fresh native engine reports its own default volume. A valid saved master volume must win over that
      // default and be pushed to the engine; otherwise every restart silently discarded the user's level.
      const rawVolume = localStorage.getItem('wplayer.volume')
      const savedVolume = readSavedVolume(rawVolume)
      try {
        const s = await api.audioStatus()
        this.onAudioStatus(s)
        // Do not overwrite a slider movement that happened while the native status request was in flight.
        const untouched = localStorage.getItem('wplayer.volume') === rawVolume
        if (savedVolume !== null) {
          if (untouched) this.volume = savedVolume
          await api.audioSetVolume(effectiveAudioVolume(this.volume, this.muted)).catch(() => {})
        } else if (untouched && s.volume > 0) this.volume = s.volume
      } catch { if (savedVolume !== null) await api.audioSetVolume(effectiveAudioVolume(this.volume, this.muted)).catch(() => {}) }
      await listen<string>('media://key', (action) => this.handleMediaKey(action))
      await listen('lyrics://toggle', () => { void this.toggleDesktopLyrics() })
      await listen('lyrics://lock-toggle', () => { void this.toggleLyricsLock() })
      // The desktop window can close itself from its own toolbar. It broadcasts windowOpen:false before
      // its webview is destroyed; playback/style broadcasts do not carry this field.
      await listen<any>('lyrics://state', (payload) => { if (payload && typeof payload.windowOpen === 'boolean') this.lyricsWindowOpen = payload.windowOpen })
      // Also reconcile whenever the main window regains focus (covers OS/tray/taskbar closes that never
      // reach the desktop toolbar handler). The native window registry remains the source of truth.
      try { const { getCurrentWindow } = await import('@tauri-apps/api/window'); await getCurrentWindow().onFocusChanged(({ payload: focused }) => { if (focused) void this.syncLyricsWindowOpen() }) } catch { /* focus sync optional outside Tauri */ }
      await this.initPlaybackHistory()
    },
    async syncLyricsWindowOpen() {
      if (!isTauri()) return
      try { this.lyricsWindowOpen = await api.lyricsWindowState() } catch { /* keep last known state */ }
    },

    /** Refresh visible history/counters when the native recorder actually persists a qualified play. */
    syncPlaybackHistory() {
      if (!isTauri() || this._historyTimer) return
      this._historyTimer = window.setTimeout(() => {
        this._historyTimer = 0
        const library = useLibraryStore()
        void library.refreshPlayCounts()
      }, 220)
    },
    /** Subscribe once to the host's completion event (real audio ticks / decoded local video). */
    async initPlaybackHistory() {
      if (!isTauri()) return
      await listen('wplayer:history-changed', () => this.syncPlaybackHistory())
    },
    onAudioStatus(s: AudioStatus) {
      // While a video is the current item, the Rust audio engine is idle and its late events must not override video state.
      if (this.isVideo) return
      if (s.trackId && this.current && s.trackId !== this.current.id && s.state !== 'idle' && s.state !== 'stopped') return
      // Audio seek is asynchronous: the engine can still emit its pre-seek position after the seek command was queued. Keep the committed target visible only until native status actually reaches it or the bounded settle window expires, then follow real playback again. Track/load changes invalidate this guard.
      const pendingSeek = this._audioSeekGuard
      const guardApplies = !!pendingSeek && !this.isVideo && pendingSeek.trackId === this.current?.id && (s.state === 'playing' || s.state === 'paused' || s.state === 'ended' || s.state === 'loading')
      if (pendingSeek && !guardApplies && s.state !== 'idle') this._audioSeekGuard = null
      let keepPendingSeek = guardApplies
      if (guardApplies && s.state !== 'loading') {
        if (audioStatusMatchesPendingSeek(s.positionMs, pendingSeek.targetMs)) {
          // Native acknowledged the queued seek: from here on status positions drive the clock and lyrics.
          this._audioSeekGuard = null; keepPendingSeek = false
        } else if (Date.now() >= pendingSeek.until) {
          // No acknowledgement in time. Stop holding the preview and show the engine's real status; a slow seek may still complete later and will then drive normal updates.
          this._audioSeekGuard = null; keepPendingSeek = false
        }
      }
      this.engineState = s.state
      if (s.durationMs > 0) this.durationMs = s.durationMs
      if (s.state !== 'stopped' && s.state !== 'idle' && !keepPendingSeek) this.positionMs = s.positionMs
      const wasPlaying = this.playing
      this.playing = s.state === 'playing'
      if (wasPlaying !== this.playing) this.updateTrayTitle()
      this.loading = s.state === 'loading'
      if (s.state === 'ended') this.onEnded()
      if (s.state === 'error') { this.toast('音频引擎无法播放当前曲目', 'error'); this.playing = false }
      this.updateActiveLine()
      // Broadcast pause/resume too, not only playing ticks. Otherwise the desktop window keeps
      // `playing` from the previous status and continues its karaoke clock while audio is paused.
      if (this.lyricsWindowOpen) this.syncLyricsWindow()
    },

    updateActiveLine() {
      if (!this.lyrics?.synced) { this.activeLine = -1; return }
      const t = lyricTimelineMs(this.positionMs, this.lyricOffsetMs)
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
      // Resuming is opt-out by passing an explicit startMs (including 0). Audio items keep their existing behaviour.
      let initialMs = opts.startMs ?? 0
      let autoResumed = false
      if (opts.startMs === undefined && (item.kind === 'video' || item.source === 'bilibili')) {
        const resumeMs = videoResumePositionMs(this.videoProgress[item.id], item.durationMs || 0)
        if (resumeMs > 0) { initialMs = resumeMs; autoResumed = true; this.toast('已从 ' + formatVideoResumeTime(resumeMs) + ' 继续播放', 'info') }
      }
      const existing = this.queue.findIndex((q) => q.id === item.id)
      if (existing >= 0) this.index = existing
      else {
        if (this.index >= 0 && this.index < this.queue.length - 1) { this.queue.splice(this.index + 1, 0, item); this.index += 1 }
        else { this.queue.push(item); this.index = this.queue.length - 1 }
      }
      await this.startCurrent(initialMs, opts.autoplay ?? true, { autoResumed })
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
      // Compute the exact remaining current index before mutating: duplicates make id-based lookup ambiguous.
      const result = removeFromQueueIndex(this.queue, i, this.index)
      if (!result) return
      const removedCurrent = i === this.index
      this.queue = result.queue
      this.index = result.currentIndex
      if (removedCurrent) {
        if (this.queue.length === 0) this.stopAll()
        else void this.startCurrent(0, this.playing)
      }
    },
    clearQueue() { this.stopAll(); this.queue = []; this.index = -1 },
    invalidatePendingPlayback() { this._playEpoch += 1; this._biliRequestId += 1; this._biliCapPlanId += 1; this._biliAutoCapRequestId = 0; this._biliAutoCapNativePending = 0; this._biliManualNativePending = 0; this._biliCapInvalidatedManualRequest = 0; this._biliAutoCapReconcileId = 0; this.dismissToast(this._biliManualNoticeId); this._biliManualNoticeId = 0; this._lyricsEpoch += 1; this.lyricsLoading = false },
    invalidatePendingLyrics() { this._lyricsEpoch += 1; this.lyricsLoading = false },
    moveInQueue(from: number, to: number) {
      // Use the pure move helper so the exact playing item (even with duplicate ids) keeps its index.
      const result = moveQueueItem(this.queue, from, to, this.index)
      if (!result) return
      this.queue = result.queue
      this.index = result.currentIndex
    },
    /** Move a queued item so it plays next. Before playback starts it moves to the queue head; when the current item is last it wraps to the head; otherwise it is placed right after the current item. */
    moveToNextInQueue(from: number) {
      const result = moveQueueItemToPlayNext(this.queue, from, this.index)
      if (!result) return false
      this.queue = result.queue
      this.index = result.currentIndex
      return true
    },

    async startCurrent(startMs = 0, autoplay = true, opts: { autoResumed?: boolean } = {}) {
      const item = this.current
      if (!item) return
      // Only an automatic click-to-resume arms the guard; retries, next/prev and explicit starts always clear it.
      this._videoResumeGuard = opts.autoResumed && startMs > 0 ? { id: item.id, targetMs: Math.round(startMs), until: Date.now() + 12000 } : null
      // Claim ownership synchronously at invocation. Earlier requests may still be awaiting a native stop/flush or network work;
      // they must never be treated as current when those awaits finally resolve.
      const epoch = ++this._playEpoch
      // Starting any new playback order invalidates a previous settings-driven quality follow-up, even for the same item.
      this._biliCapPlanId += 1; this._biliAutoCapRequestId = 0; this._biliAutoCapNativePending = 0; this._biliManualNativePending = 0; this._biliCapInvalidatedManualRequest = 0; this._biliAutoCapReconcileId = 0; this._videoSeekChoiceId += 1; this._videoPauseChoiceId += 1
      this.dismissToast(this._biliAutoCapNoticeId); this._biliAutoCapNoticeId = 0; this.dismissToast(this._biliManualNoticeId); this._biliManualNoticeId = 0
      const currentRequest = () => this._playEpoch === epoch && this.current?.id === item.id
      // Bilibili uses an additional lease because switching quality keeps the same item id. Starting other work revokes prior video requests.
      const biliRequest = item.kind === 'video' && item.source === 'bilibili' ? ++this._biliRequestId : null
      if (biliRequest === null) this._biliRequestId += 1
      // Starting any new item replaces the old video's picture. The previous Bilibili MPV `active` flag
      // could stay true after Escape/exit, which then confused the audio bar and blocked the next track.
      const wasVideo = this.isVideo
      // Switching to a different video: sample the outgoing stream's live position BEFORE mpvStop/teardown, while mpv still reports the old file. (Once stopped, its state is cleared and the bookmark would stay stale.)
      const ownsStart = () => currentRequest() && (biliRequest === null || biliRequest === this._biliRequestId)
      if (wasVideo && this.mpvActive && this._videoProgressItemId && this._videoProgressItemId !== item.id) await this.flushOutgoingVideoProgress(this._videoProgressItemId)
      if (!ownsStart()) return
      if (wasVideo) { this._mpvOpenId = (this._mpvOpenId || 0) + 1; if (this.mpvActive) await api.mpvStop().catch(() => {}); if (!ownsStart()) return; this.teardownVideo(); this.mpvActive = false }
      this.playing = autoplay
      this.loading = true
      this.positionMs = startMs
      this._audioSeekGuard = null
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
          if (!ownsStart()) return
          await this.waitForVideoEl()
          if (!ownsStart()) return
          this.teardownVideo()
          this.mpvActive = false; this.mpvHwdec = ''; this.mpvVo = ''; this.mpvSubtitle = ''
          if (item.source === 'local') await this.startLocalVideo(item, startMs, autoplay)
          else if (item.source === 'bilibili') await this.startBilibili(item, startMs, autoplay, { requestId: biliRequest! })
          else throw new Error('不支持的视频来源')
        } else {
          if (this.stage === 'video') this.stage = 'pages'
          if (this.mpvActive) await api.mpvStop().catch(() => {})
          if (!ownsStart()) return
          this.teardownVideo()
          if (wasVideo) await api.audioStop().catch(() => {})
          if (!ownsStart()) return
          // Replacing a track in either direction invalidates the old source immediately (also for idle/stopped engine).
          if (item.source !== 'netease') await api.audioStop().catch(() => {})
          if (!currentRequest()) return
          if (item.source === 'local') await this.startRustAudio(item, startMs, autoplay, item.localPath ?? '', item.durationMs)
          else if (item.source === 'netease') await this.startRustAudio(item, startMs, autoplay, '', item.durationMs, currentRequest)
        }
      } catch (e) {
        // A superseded resolve/download can reject after a newer track has opened or started playing.
        // Its cancellation is not a failure of the current request and must not clear or toast over it.
        if (!currentRequest() || (biliRequest !== null && biliRequest !== this._biliRequestId)) return
        this.loading = false; this.playing = false
        // Backend error enums carry English prefixes; show the human-readable Chinese reason in the UI toast.
        const rawMsg = (e as Error).message || '播放失败'
        this.toast(rawMsg.replace(/^content unavailable:\s*/i, '').replace(/^authentication required:\s*/i, '需要登录：'), 'error')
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
      // Clone into plain records (Tauri IPC and BroadcastChannel cannot serialize Vue proxies) and include original word timings for desktop karaoke.
      const payload = { title: c?.title ?? '', subtitle: c?.subtitle ?? '', lines: desktopLyricLines(this.lyrics), positionMs: this.positionMs, playing: this.playing, accent: this.palette.a, accentB: this.palette.b }
      // The desktop window runs its own lyric clock, so it must receive the offset-adjusted timeline.
      payload.positionMs = lyricTimelineMs(this.positionMs, this.lyricOffsetMs)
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

    async startRustAudio(item: MediaItem, startMs: number, autoplay: boolean, localPath: string, durationMs: number, stillCurrent?: () => boolean) {
      if (!isTauri()) throw new Error('需要在 WPlayer 桌面端中播放')
      let path = localPath
      if (item.source === 'netease') {
        this.loading = true
        const id = Number(item.nativeId ?? item.id.replace('ne:', ''))
        const quality = this.neteaseQuality
        // Cache identity includes the requested quality and signed-in account, so an anonymous 128 kbps MP3
        // never shadows a later lossless or signed-in stream. Legacy unscoped files are simply ignored once.
        const cacheKey = neteaseAudioCacheKey(item.id, quality, useLibraryStore().neteaseAccount?.uid ?? 0)
        // Local cache first: once a track has been fetched for this quality/account, replay/seek/next reuse it.
        // Do not pin an extension: cached tracks may be FLAC/OGG/M4A and the native side probes known containers.
        const cached = await api.audioCacheGet(item.id, undefined, cacheKey).catch(() => null)
        if (cached) {
          if ((stillCurrent && !stillCurrent()) || this.current?.id !== item.id) return
          this.playing = autoplay
          void this.loadLyrics(item)
          // Always await the engine load. Assigning `playing = true` before the async call caused the
          // UI to show a playing state while an older/paused source was still loaded.
          await api.audioLoad(cached, item.id, autoplay, startMs, durationMs || undefined)
          if ((stillCurrent && !stillCurrent()) || this.current?.id !== item.id) return
          // The native cache stores a preview as an ordinary container. Remember its exact quality/account scope when the
          // trial was downloaded, so replaying that clip explains the restriction instead of silently appearing to be the full song.
          if (isRememberedTrialAudioInStorage(localStorage, cacheKey)) this.toast('当前账号仅可试听该歌曲片段', 'info')
          void api.historyNotePlayback(item).catch(() => {})
          await api.audioSetVolume(effectiveAudioVolume(this.volume, this.muted))
          if ((stillCurrent && !stillCurrent()) || this.current?.id !== item.id) return
          this.playing = autoplay; this.loading = false
          this.remember(item)
          return
        }
        const resolved = await api.neSongUrl(id, quality)
        if ((stillCurrent && !stillCurrent()) || this.current?.id !== item.id) return
        if (resolved.trial) this.toast('当前账号仅可试听该歌曲片段', 'info')
        this.loading = true
        this.playing = false
        void this.loadLyrics(item)
        // Download to the local cache before playback: decoding a local file avoids network jitter and
        // gives the Rust engine exact seek/duration behaviour. The URL itself is fetched with the
        // required Referer/User-Agent headers on the Rust side.
        await api.audioLoadUrl(resolved.url, item.id, autoplay, startMs, durationMs || undefined, 'mp3', cacheKey)
        // A delayed successful download belongs to the old request once a newer play/stop superseded it.
        // Do not attach stale follow-ups to the new track or change its UI state.
        if ((stillCurrent && !stillCurrent()) || this.current?.id !== item.id) return
        rememberTrialAudioInStorage(localStorage, cacheKey, resolved.trial)
        void api.historyNotePlayback(item).catch(() => {})
        await api.audioSetVolume(effectiveAudioVolume(this.volume, this.muted))
        if ((stillCurrent && !stillCurrent()) || this.current?.id !== item.id) return
        this.loading = false
        this.remember(item)
        // Play counts/history are recorded natively only after real audio progress; do not
        // increment counters here just because a URL was loaded. Refresh any visible history later.
        return
      }
      void this.loadLyrics(item)
      await api.audioLoad(path, item.id, autoplay, startMs, durationMs || undefined)
      void api.historyNotePlayback(item).catch(() => {})
      await api.audioSetVolume(effectiveAudioVolume(this.volume, this.muted))
    },

    async loadLyrics(item: MediaItem) {
      const epoch = ++this._lyricsEpoch
      const stillCurrent = () => this._lyricsEpoch === epoch && this.current?.id === item.id
      this.lyricsLoading = true
      try {
        let lyr: Lyrics | null = null
        if (item.source === 'netease') {
          const id = Number(item.nativeId ?? item.id.replace('ne:', ''))
          lyr = await api.neLyric(id)
        } else if (item.source === 'local') {
          lyr = await loadLocalLyrics(item)
        }
        // Never let a slower previous track/provider overwrite the new track or leave its spinner on.
        if (!stillCurrent()) return
        // LRC-only songs get estimated character spans here, so both Now Playing and the
        // desktop window stay alive between line timestamps. Real YRC word timings are kept.
        this.lyrics = lyr && lyr.lines.length ? markRaw(withKaraokeFallback(lyr)) : null
        this.updateActiveLine()
        if (this.lyricsWindowOpen) this.syncLyricsWindow()
      } catch { /* lyrics are optional */ } finally {
        if (this._lyricsEpoch === epoch) this.lyricsLoading = false
      }
    },
    async startLocalVideo(item: MediaItem, startMs: number, autoplay: boolean) {
      // Flush the outgoing video's last real position before mpv loads the new local file (queue.index already points at the incoming item).
      if (this.mpvActive && this._videoProgressItemId && this._videoProgressItemId !== item.id) await this.flushOutgoingVideoProgress(this._videoProgressItemId)
      const el = this.videoEl
      if (!el) throw new Error('视频舞台尚未就绪')
      if (!isTauri() || !item.localPath) throw new Error('需要在桌面端播放本地视频')
      // Prefer the native libmpv engine: hardware decoding (D3D11VA/DXVA2/NVDEC), libass subtitle
      // tracks (MKV/ASS/PGS) and its own GPU renderer. Falls back to the WebView <video> if the DLL
      // is unavailable.
      try {
        if (await api.mpvAvailable()) {
          const openId = ++this._mpvOpenId
          // Always load from 0. libmpv accepts loadfile asynchronously, so an immediate absolute+exact seek is lost
          // before the file is seekable (the same reason startBilibili seeks only after duration is known).
          const st = await api.mpvOpen(item.localPath, 0, !autoplay, false, item.title)
          void api.historyNotePlayback(item).catch(() => {})
          this.mpvActive = true; this.engineState = 'playing'; this.loading = false
          this.playing = !st.paused && autoplay
          await this.applyNativeVolume(this.muted ? 0 : this.volume)
          await this.applyMpvPrefs()
          if (startMs > 0) {
            const target = Math.round(startMs)
            const resumeChoice = this._videoSeekChoiceId
            const seekWhenReady = async (tries: number) => {
              if (openId !== this._mpvOpenId || !this.mpvActive || this.current?.id !== item.id || this._videoSeekChoiceId !== resumeChoice) return
              const cur = await api.mpvState().catch(() => null)
              if (openId !== this._mpvOpenId || !this.mpvActive || this.current?.id !== item.id || this._videoSeekChoiceId !== resumeChoice) return
              if (cur?.active && cur.durationMs > 0) {
                if (Math.abs(cur.positionMs - target) > 1200 && tries < 60) {
                  await this.applyNativeSeek(target, { choice: resumeChoice })
                  window.setTimeout(() => { void seekWhenReady(tries + 1) }, 180)
                }
              } else if (tries < 50) window.setTimeout(() => { void seekWhenReady(tries + 1) }, 160)
            }
            window.setTimeout(() => { void seekWhenReady(0) }, 240)
          }
          return
        }
      } catch (e) { this.toast('原生硬解引擎不可用，已回退到内置播放：' + ((e as Error).message || ''), 'info') }
      const { convertFileSrc } = await import('@tauri-apps/api/core')
      el.src = convertFileSrc(item.localPath)
      el.load()
      await this.playVideoElement(el, startMs, autoplay)
    },
    async applyMpvPrefs() {
      // Bilibili danmaku and online captions share one generated ASS track. A remembered local-video
      // subtitle toggle must never hide them (Bilibili has no visible caption-visibility switch); its
      // danmaku button clears/rebuilds the ASS content instead. Local videos keep their own preference.
      const subOn = this.current?.source === 'bilibili' ? true : readSubVisible(localStorage.getItem('wplayer.subVisible'))
      await api.mpvSetSubVisibility(subOn).catch(() => {})
      // Always send the saved rate, including 1x. mpv keeps `speed` across loadfile calls, so
      // skipping 1x left a previous 2x video's speed active on the next video. Use the shared rate writer so a delayed preference call cannot leave a stale speed after a newer user choice.
      await this.applyVideoRate(readPersistedVideoRate())
      const subSize = normalizeSubFontSize(localStorage.getItem('wplayer.subSize'))
      if (subSize !== null) await api.mpvSetOption('sub-font-size', String(subSize)).catch(() => {})
      // Apply the persisted hardware-decode mode for every video (local and Bilibili); failures are
      // non-fatal because mpv keeps its previous valid mode when a backend is unavailable. Route through the shared writer with the current choice token so a delayed preference call cannot undo a newer user selection or overwrite its visible mode.
      try { await this.applyNativeDecode(readVideoDecodeMode()) } catch { /* ignore */ }
      // Display-sync preference: the default is display-resample (mpv then reports display-sync-active=true),
      // which switches 60/120 fps content to display-synchronised frame pacing when the display allows it.
      // Legacy/empty values are treated as that high-frame-rate default; explicit 'audio' keeps render-all.
      const storedSync = localStorage.getItem(VIDEO_SYNC_STORAGE_KEY)
      const sync = normalizeVideoSyncMode(storedSync)
      // Repair stale/unknown persisted values so the UI, the stored preference and mpv agree on the frame-pacing mode.
      if (storedSync !== sync) { try { localStorage.setItem(VIDEO_SYNC_STORAGE_KEY, sync) } catch { /* ignore */ } }
      await this.applyNativeSync(sync)
      // HDR/Dolby Vision processing for native HDR/HLG sources (SDR sources bypass the tone-mapping
      // chain). The peak stays fixed instead of being re-detected per frame: hdr-compute-peak=yes made
      // whole scenes brighten/dim as highlights moved, so it is explicitly disabled here as well as at
      // engine startup so a previously saved/runtime value can never re-enable the pulsing.
      await api.mpvSetOption('hdr-compute-peak', 'no').catch(() => {})
      await api.mpvSetOption('target-colorspace-hint', 'yes').catch(() => {})
      await api.mpvSetOption('tone-mapping', 'bt.2446a').catch(() => {})
      // Keep the full video visible with its original aspect ratio (contain, no zoom-crop). Explicitly set
      // on every load because mpv retains options across files, so an older panscan value can never crop.
      await api.mpvSetOption('panscan', '0').catch(() => {})
    },
    /** Shared decode-pref application: capture the current edit token; if a newer user choice exists before the delayed native success replies, re-assert the newest saved mode; never roll the visible preference back over a newer choice. */
    async applyNativeDecode(mode: string) {
      if (!api.mpvSetHwdec) return
      const choice = this._decodeChoiceId
      try {
        await api.mpvSetHwdec(mode)
        if (this._decodeChoiceId !== choice) {
          if (this.mpvActive) await api.mpvSetHwdec(readVideoDecodeMode()).catch(() => {})
          return
        }
        this.videoDecodeMode = normalizeDecodeMode(mode)
      } catch {
        if (this._decodeChoiceId === choice) this.videoDecodeMode = normalizeDecodeMode(readVideoDecodeMode())
      }
    },
    /** Shared display-sync pref application, preserving a newer user choice if the delayed pref native reply arrives after it. */
    async applyNativeSync(mode: string) {
      if (!api.mpvSetVideoSync) return
      const choice = this._videoSyncChoiceId
      try {
        await api.mpvSetVideoSync(mode)
        if (this._videoSyncChoiceId !== choice) {
          if (this.mpvActive) await api.mpvSetVideoSync(readVideoSyncMode()).catch(() => {})
          return
        }
        this.videoSyncMode = normalizeVideoSyncMode(mode)
      } catch {
        if (this._videoSyncChoiceId === choice) this.videoSyncMode = normalizeVideoSyncMode(readVideoSyncMode())
      }
    },

    /** Persist a decoder preference, then if requested report the actual runtime backend instead of mistaking the saved setting for hardware decoding. */
    async setVideoDecodeMode(next: string, opts: { report?: boolean } = {}): Promise<boolean> {
      const mode = normalizeDecodeMode(next)
      const previousMode = this.videoDecodeMode
      let previousStored: string | null = null
      try { previousStored = localStorage.getItem(VIDEO_DECODE_STORAGE_KEY) } catch { /* storage unavailable */ }
      localStorage.setItem(VIDEO_DECODE_STORAGE_KEY, mode)
      this.videoDecodeMode = mode
      const choice = ++this._decodeChoiceId
      if (this._decodeNoticeId) { this.dismissToast(this._decodeNoticeId); this._decodeNoticeId = 0 }
      const label = VIDEO_DECODE_MODES.find((m) => m.value === mode)?.label ?? mode
      if (!isTauri() || !api.mpvSetHwdec) {
        if (opts.report) this.toast(`已保存解码偏好「${label}」；打开视频时生效`, 'success')
        return true
      }
      // No native video: store the preference without touching mpv. mpv-open applies it using the shared setting.
      if (!this.mpvActive) {
        if (opts.report) this.toast(`已保存解码偏好「${label}」；打开视频时生效`, 'success')
        return true
      }
      try {
        await api.mpvSetHwdec(mode)
        if (this._decodeChoiceId !== choice) {
          // An older successful native call can finish after a newer choice already succeeded; re-assert the newest saved decoder on the still-active native video.
          if (this.mpvActive) await api.mpvSetHwdec(readVideoDecodeMode()).catch(() => {})
          return true
        }
        if (!opts.report) return true
        // Do not post a pending result notice: only the observed runtime backend is shown for this choice.
        this.dismissToast(this._decodeNoticeId); this._decodeNoticeId = 0
        const ownerOpen = this._mpvOpenId
        const outcome = await settleDecodeOutcome(
          () => this._decodeChoiceId === choice && this.mpvActive && this._mpvOpenId === ownerOpen,
          () => api.mpvState(),
          (ms) => new Promise<void>((resolve) => window.setTimeout(resolve, ms)),
          undefined,
          (actual) => actualDecodeMatches(mode, actual),
        )
        if (this._decodeChoiceId !== choice) return true
        this.dismissToast(this._decodeNoticeId)
        this._decodeNoticeId = 0
        const notice = decodeModeOutcomeToast(label, outcome.actualHwdec, outcome.active, { immediate: true, requestedMode: mode })
        if (notice) this._decodeNoticeId = this.toast(notice.text, notice.kind)
        return true
      } catch (e) {
        if (this._decodeChoiceId === choice) {
          // Native rejected the change, so the saved/UI preference must return to the value that was actually in effect (or the prior saved preference when no stream is active). A newer choice is never overwritten by this stale failure.
          this.videoDecodeMode = previousMode
          try { if (previousStored === null) localStorage.removeItem(VIDEO_DECODE_STORAGE_KEY); else localStorage.setItem(VIDEO_DECODE_STORAGE_KEY, previousStored) } catch { /* storage unavailable */ }
          this.dismissToast(this._decodeNoticeId)
          this._decodeNoticeId = 0
          this.toast('设置硬件解码模式失败：' + ((e as Error).message || ''), 'error')
        }
        return false
      }
    },

    /** Verify what mpv actually accepted (read back live property value, e.g. hwdec without suffix). */
    async readMpvDecodeState(): Promise<{ hwdec: string; videoSync: string }> {
      if (!isTauri() || !api.mpvGetHwdec) return { hwdec: this.mpvHwdec, videoSync: this.videoSyncMode || 'display-resample' }
      const [hwdec, videoSync] = await Promise.all([api.mpvGetHwdec().catch(() => ''), api.mpvGetVideoSync().catch(() => '')])
      return { hwdec, videoSync }
    },

    /** Change mpv display-sync mode ('' restores mpv default; 'display-resample' enables frame pacing). */
    async setVideoSyncMode(next: string): Promise<boolean> {
      // undefined/empty restores the automatic default (display-resample), matching mpv's own
      // auto-selection for 60/120 fps content; 'audio' and 'display-resample-desync' are explicit modes.
      const sync = normalizeVideoSyncMode(next)
      const previousSync = this.videoSyncMode
      let previousStored: string | null = null
      try { previousStored = localStorage.getItem(VIDEO_SYNC_STORAGE_KEY) } catch { /* storage unavailable */ }
      const choice = ++this._videoSyncChoiceId
      localStorage.setItem(VIDEO_SYNC_STORAGE_KEY, sync)
      this.videoSyncMode = sync
      if (!isTauri() || !api.mpvSetVideoSync) return true
      if (!this.mpvActive) return true
      try {
        await api.mpvSetVideoSync(sync)
        if (this._videoSyncChoiceId !== choice) {
          // Native display-sync commands are async too: a delayed older success must not leave the engine on a stale mode.
          if (this.mpvActive) await api.mpvSetVideoSync(readVideoSyncMode()).catch(() => {})
          return true
        }
        return true
      } catch (e) {
        if (this._videoSyncChoiceId === choice) {
          // Native rejected the change: restore the previous persisted/UI value instead of claiming a mode mpv never accepted. A newer choice is left alone.
          this.videoSyncMode = previousSync
          try { if (previousStored === null) localStorage.removeItem(VIDEO_SYNC_STORAGE_KEY); else localStorage.setItem(VIDEO_SYNC_STORAGE_KEY, previousStored) } catch { /* storage unavailable */ }
          this.toast('设置显示同步模式失败：' + ((e as Error).message || ''), 'error')
        }
        return false
      }
    },
    /** Settings quality cap update with live-video follow-up. Only finite lowering acts on the active Bilibili stream; cancellation waits for native reconciliation if an old automatic open already started. */
    async updateBiliQualityCap(v: number): Promise<number> {
      // Every cap edit forms a new desired state, including no-op/unlimited/higher ceilings. Invalidate any still-running automatic follow-up before deciding whether to start another.
      const planId = ++this._biliCapPlanId
      const reconciling = !!this._biliAutoCapReconcileId
      const nativePending = !!this._biliAutoCapNativePending && this._biliAutoCapNativePending === this._biliRequestId
      const manualNativePending = !!this._biliManualNativePending && this._biliManualNativePending === this._biliRequestId
      const pendingAuto = this._biliAutoCapRequestId && this._biliAutoCapRequestId === this._biliRequestId
      // While recovery owns the torn-down surface, keep its token alive so it can re-read the newest cap after a stale attempt settles. Other paths still invalidate it.
      if (!reconciling) this._biliAutoCapRequestId = 0
      this._biliAutoCapCommittedRequest = 0
      if (pendingAuto || nativePending || manualNativePending) {
        this.dismissToast(this._biliAutoCapNoticeId)
        this._biliAutoCapNoticeId = 0
      }
      // A manual switch that already dispatched its native open is also invalidated by a ceiling edit. It owns no automatic plan, so bump the request identity here; its settled reply will run the same latest-cap reconciliation.
      if (manualNativePending) { this._biliCapInvalidatedManualRequest = this._biliManualNativePending; this._biliRequestId += 1 }
      const next = this.setBiliQualityCap(v)
      if (!this.isVideo || this.current?.source !== 'bilibili') return next
      // A cap edit during recovery is saved at once; the recovery loop reconciles after any stale fetch/native attempt settles, never by starting a parallel native open.
      if (reconciling) return next
      // An older automatic replacement has already torn down the old picture and is awaiting its native reply.
      // Keep the new ceiling saved, but never start a competing native open: the settled reply reconciles to this latest cap.
      if (nativePending) return next
      if (!this.mpvActive) return next
      const target = chooseQualityCapChangeTarget(this.qualities, next, this.qualityQn)
      if (!target) return next
      // The auto switch shares the quality pipeline but must not be allowed to complete after a newer setting supersedes it. Keep the ordinary manual quality request identity intact.
      const autoId = ++this._biliRequestId
      this._biliAutoCapRequestId = autoId
      this._biliAutoCapNoticeId = 0
      try { await this.setBilibiliQuality(target.qn, { automaticCapPlan: planId, automaticRequestId: autoId }) } catch { /* Current request errors are handled by setBilibiliQuality. */ }
      if (this._biliAutoCapRequestId === autoId) { this._biliAutoCapRequestId = 0; this._biliAutoCapNoticeId = 0 }
      return next
    },

    /** Change the NetEase audio quality from any page; playback, downloads and both selectors share this reactive value. */
    setNeteaseQuality(value: string): NeteaseQuality {
      const next = writeNeteaseQuality(value)
      const previous = this.neteaseQuality
      this.neteaseQuality = next
      // A playing NetEase song was fetched/opened using the old quality-scoped cache key. Changing the
      // preference must not silently keep claiming the old stream is the new quality; reload from the saved
      // position with the new preference (the cache key separates streams per quality/account).
      if (previous !== next && this.current?.source === 'netease' && !this.isVideo && (this.engineState === 'playing' || this.engineState === 'paused' || this.engineState === 'loading')) {
        const item = this.current
        const resumeAt = Math.max(0, Math.round(this.positionMs))
        const wasPlaying = this.engineState === 'playing' || this.engineState === 'loading'
        const choice = ++this._neteaseQualityChoiceId
        const stillCurrent = () => this.current?.id === item.id && this._neteaseQualityChoiceId === choice && this.neteaseQuality === next
        void (async () => {
          try {
            await this.startRustAudio(item, resumeAt, wasPlaying, '', item.durationMs || 0, stillCurrent)
            if (stillCurrent()) this.toast('已按新音质偏好重新加载当前歌曲', 'info')
          } catch (e) {
            if (stillCurrent()) this.toast('切换音质后重新加载失败：' + ((e as Error)?.message || '请重试'), 'error')
          }
        })()
      }
      return next
    },

    /** Change the user's Bilibili quality ceiling from any page and keep the open-video diagnostics in sync. */
    setBiliQualityCap(v: number): number {
      const next = writeBiliQualityCap(v)
      this.biliMaxQn = next
      // The current stream was opened under the previous ceiling. Its delivered-tier snapshot stays as evidence
      // of that request, while the ceiling used for judging it follows the new user setting so the panel never
      // claims a cap that is no longer active (e.g. right after switching back to unlimited).
      if (this.biliStreamDiag) this.biliStreamDiag = { ...this.biliStreamDiag, capQn: next }
      return next
    },

    async startBilibili(item: MediaItem, startMs: number, autoplay: boolean, opts: { qn?: number; requestId?: number; automaticCapPlan?: number } = {}) {
      if (!isTauri()) throw new Error('需要在桌面端播放 B 站视频')
      // Calls from startCurrent already own a token; a direct open allocates one. A same-item quality switch still needs identity.
      const requestId = opts.requestId ?? ++this._biliRequestId
      // Switching to another video replaces the outgoing stream. playItem has already updated queue.index to the incoming item, so current/id already refer to the new one while mpv still reports the previous stream's last position; read the live engine state and write that position under the OUTGOING id before it is overwritten. A quality switch keeps the same id (startMs already carries its live position).
      if (this.mpvActive && this._videoProgressItemId && this._videoProgressItemId !== item.id) await this.flushOutgoingVideoProgress(this._videoProgressItemId)
      const el = this.videoEl
      if (!el) throw new Error('视频舞台尚未就绪')
      const bvid = item.nativeId ?? item.id.replace('bili:', '')
      const previousMpv = this.mpvActive
      const previousQn = this.qualityQn
      // Item id alone cannot distinguish two quality switches on the same video. A stale async result must never touch a newer request.
      const activeRequest = () => this._biliRequestId === requestId && this.current?.id === item.id && (opts.automaticCapPlan === undefined || (this._biliCapPlanId === opts.automaticCapPlan && this._biliAutoCapRequestId === requestId))
      const autoCap = opts.automaticCapPlan !== undefined
      // Automatic cap switches do their network/proxy preparation without touching the visible stream. Cancellation therefore remains clean until native replacement starts.
      let restoreOld = false
      let autoCapNativeOpenAttempted = false
      let nativeOpenAttempted = false
      if (!autoCap) { this.loading = true; this.videoResolving = true }
      try {
        let cid = item.cid ?? 0
        let duration = item.durationMs
        const epId = item.bangumiEpId ?? 0
        if (!cid && !epId) { const d = await api.biliView(bvid); cid = d.item.cid ?? 0; duration = d.item.durationMs; item.cid = cid; item.durationMs = duration }
        if (!activeRequest()) return
        // Always read the single shared source of truth so settings changed on another page (Settings or
        // VideoStage) are honored for the next start without relying on an old in-memory copy.
        const cap = readBiliQualityCap()
        this.biliMaxQn = cap
        // Clarity/frame-rate first: ask for the highest tier (8K id 127) by default so the server returns its best
        // served ladder; playurl_capped then narrows to the highest tier the session can actually open. Only an
        // explicit opts.qn (manual quality switch) restricts the request.
        let qn = opts.qn ?? 127
        if (cap > 0 && qn > cap) qn = cap
        // PGC bangumi episodes are served only by the pgc playurl endpoint; regular /x/player/playurl returns -404 for them.
        const info = epId ? await api.biliBangumiPlayurl(epId, qn, cap) : await api.biliPlayurlCapped(bvid, cid, qn, cap)
        if (!activeRequest()) return
        if (cap > 0) {
          // Enforce the cap on the served ladder: keep only tiers at or below the ceiling, then report the
          // highest allowed tier actually left so the quality button never claims a higher tier than plays.
          const allowedIds: number[] = info.videos.map((v) => v.id)
          info.videos = info.videos.filter((v) => v.id <= cap)
          if (info.videos.length > 0) {
            const best = bestServedWithinCap(allowedIds, cap) ?? cap
            if (info.quality > best) info.quality = best
          } else if (info.progressive.length === 0) {
            throw new Error('当前清晰度上限不可用，请调高清晰度上限')
          } else if (info.quality > cap) {
            info.quality = cap
          }
        }
        if (!activeRequest()) return
        const stream = info.progressive[0]
        const mpvOk = await api.mpvAvailable().catch(() => false)
        if (!activeRequest()) return
        if (!stream && !(mpvOk && info.videos.length)) throw new Error('该视频暂未返回可直接播放的视频流（可能需要登录或仅提供 DASH）')
        // Snapshot what this session actually received before the engine opens it. servedTiers is the
        // full raw ladder captured server-side before manual/cap narrowing; older backends omit it,
        // in which case the (possibly cap-filtered) videos list is the best available evidence.
        const loggedIn = useLibraryStore().biliNav?.loggedIn ?? null
        let playedStream: StreamInfo | null = null
        const rawTiers = info.servedTiers && info.servedTiers.length ? info.servedTiers : info.videos.map((v) => ({ qn: v.id, label: '', width: v.width, height: v.height, bandwidth: v.bandwidth, frameRate: v.frameRate }))
        const makeDiag = (played: StreamInfo | null, playedQn: number) => buildBiliStreamDiag({ requestedQn: qn, capQn: cap, advertised: info.acceptQuality ?? [], acceptDesc: info.acceptDesc ?? [], servedTiers: rawTiers, played, playedQn, hasProgressive: info.progressive.length > 0, loggedIn })
        const resolvedQn = info.quality || qn
        if (!activeRequest()) return
        if (!autoCap) {
          this.positionMs = startMs
          this.durationMs = duration || this.durationMs
          this.teardownVideo(false)
        }
        if (mpvOk && (info.videos.length || stream)) {
          // Prefer DASH: pick the best video stream for the resolved quality and the highest-bitrate audio stream, both streamed through the local proxy that attaches Referer/Cookie.
          try {
            let vurl = ''; let aurl = ''
            if (info.videos.length) {
              const same = info.videos.filter((v) => v.id === info.quality)
              const pool = same.length ? same : info.videos
              // Within the resolved tier, frame rate is the first tie-breaker, then geometry and bitrate.
              const best = pickBestDashVideo(pool)
              if (!best) throw new Error('该视频暂未返回可用的 DASH 视频流')
              playedStream = best
              vurl = await api.proxyUrl(best.url, 'https://www.bilibili.com/', best.backupUrls ?? [])
              if (!activeRequest()) return
              const audios = [...info.audios].sort((a, b) => b.bandwidth - a.bandwidth)
              if (audios.length) aurl = await api.proxyUrl(audios[0].url, 'https://www.bilibili.com/', audios[0].backupUrls ?? [])
              if (!activeRequest()) return
            } else if (stream) {
              playedStream = stream
              vurl = await api.proxyUrl(stream.url, 'https://www.bilibili.com/', stream.backupUrls ?? [])
            }
            if (vurl) {
              if (!activeRequest()) return
              if (autoCap) {
                this.positionMs = startMs
                this.durationMs = duration || this.durationMs
                this.loading = true; this.videoResolving = true
                const switchLabel = this.qualities.find((q) => q.qn === resolvedQn)?.label ?? String(resolvedQn)
                this.dismissToast(this._biliAutoCapNoticeId)
                this._biliAutoCapNoticeId = this.toast(`正在切换到 ${switchLabel}…`, 'info')
                this.teardownVideo(false)
              }
              this.mpvActive = false
              const openId = ++this._mpvOpenId
              if (autoCap) { this._biliAutoCapCommittedRequest = requestId; this._biliAutoCapNativePending = requestId }
              else { this._biliManualNativePending = requestId }
              nativeOpenAttempted = true
              autoCapNativeOpenAttempted = autoCap
              let st
              try { st = await api.mpvOpen(vurl, 0, !autoplay, false, item.title) }
              finally {
                // The reply (or rejection) has settled. From here a new cap edit may safely schedule its own follow-up.
                if (autoCap && this._biliAutoCapNativePending === requestId) this._biliAutoCapNativePending = 0
                if (!autoCap && this._biliManualNativePending === requestId) this._biliManualNativePending = 0
              }
              if (autoCap && this._biliAutoCapCommittedRequest === requestId) this._biliAutoCapCommittedRequest = 0
              // Another open invalidated this one while mpv_open awaited. Never let late setup act on the newer video.
              if (!activeRequest()) return
              const openedSeq = Number(st.loadSeq ?? 0);
              this.mpvActive = true; this.qualityQn = resolvedQn; this.engineState = 'playing'; this.loading = false; this.playing = !st.paused && autoplay
              // Only report what was actually opened: a DASH stream keeps its own id, a progressive fallback has no DASH id.
              this.biliStreamDiag = makeDiag(playedStream, playedStream && info.videos.length ? playedStream.id : 0)
              this.positionMs = startMs
              if (!activeRequest()) return
              if (aurl) {
                // `loadfile` is asynchronous. Wait for the exact open to become ready before attaching the DASH audio.
                // Older native builds omit readiness fields: keep their original best-effort behavior. Every await is followed
                // by an ownership/loadSeq check; retries happen only when readiness proves no audio track is selected.
                let attachError = ''
                let audioAttached = false
                const pollLoad = async () => {
                  if (!activeRequest()) return null
                  const state = await api.mpvState().catch(() => null)
                  if (!activeRequest() || !state || !state.active || Number(state.loadSeq ?? 0) !== openedSeq) return null
                  return state
                }
                let state = await pollLoad()
                if (!activeRequest()) return
                const reportsReadiness = !!state && typeof state.fileLoaded === 'boolean'
                if (reportsReadiness) {
                  const deadline = Date.now() + AUDIO_ATTACH_READY_WAIT_MS
                  while (state && !openFileReady(state, openedSeq) && Date.now() <= deadline) {
                    await new Promise(r => window.setTimeout(r, 55))
                    if (!activeRequest()) return
                    state = await pollLoad()
                  }
                }
                if (!state && activeRequest()) attachError = '播放器状态暂时不可用'
                if (state && activeRequest() && !selectedTrackReady(state, openedSeq)) {
                  const delays = reportsReadiness ? AUDIO_ATTACH_RETRY_DELAYS_MS : []
                  for (let attempt = 0; attempt <= delays.length; attempt++) {
                    if (attempt > 0) {
                      await new Promise(r => window.setTimeout(r, delays[attempt - 1]))
                      if (!activeRequest()) return
                      state = await pollLoad()
                      if (!state) { attachError = '播放器状态暂时不可用'; break }
                      if (selectedTrackReady(state, openedSeq)) { attachError = ''; audioAttached = true; break }
                    }
                    try { await api.mpvAudioAdd(aurl); attachError = ''; audioAttached = true; break }
                    catch (e) { attachError = (e as Error).message || '' }
                  }
                }
                if (!activeRequest()) return
                if (attachError && !audioAttached) this.toast('音频轨加载失败：' + attachError, 'error')
              }
              await this.applyNativeVolume(this.muted ? 0 : this.volume)
              if (!activeRequest()) return
              // Apply saved speed/subtitle options BEFORE presenting the new picture; some options flush the video output if set twice.
              await this.applyMpvPrefs()
              if (!activeRequest()) return
              // mpv accepts loadfile asynchronously. Issuing an exact seek before the new file is seekable is
              // ignored or clamped, which made quality switches jump back to 0s. Poll until the duration is
              // known, then seek once. The generation guard drops this when another open/stop supersedes it.
              if (startMs > 0) {
                const target = Math.round(startMs)
                const resumeChoice = this._videoSeekChoiceId
                const seekWhenReady = async (tries: number) => {
                  if (openId !== this._mpvOpenId || !this.mpvActive || this.current?.id !== item.id || this._videoSeekChoiceId !== resumeChoice) return
                  const cur = await api.mpvState().catch(() => null)
                  if (openId !== this._mpvOpenId || !this.mpvActive || this._videoSeekChoiceId !== resumeChoice) return
                  if (cur?.active && cur.durationMs > 0) {
                    if (Math.abs(cur.positionMs - target) > 1200) await this.applyNativeSeek(target, { choice: resumeChoice })
                  } else if (tries < 50) window.setTimeout(() => { void seekWhenReady(tries + 1) }, 160)
                }
                window.setTimeout(() => { void seekWhenReady(0) }, 240)
              }
            }
          } catch (e) {
            if (!activeRequest()) return
            if (previousMpv && this.current?.id === item.id) {
              // A failed switch must not blank the player. mpv keeps its previous file when loadfile is rejected;
              // reveal that child again and keep the old quality indicator instead of pretending we switched.
              this.mpvActive = true; this.qualityQn = previousQn; this.loading = false; restoreOld = true
              const oldState = await api.mpvState().catch(() => null)
              this.playing = oldState ? !oldState.paused && !oldState.ended : !autoplay
              const restoreChoice = ++this._videoPauseChoiceId
              void api.mpvSetPause(!this.playing).catch(() => { if (this._videoPauseChoiceId === restoreChoice) this.playing = !this.playing })
              this.toast('清晰度切换失败，已保留原画面：' + ((e as Error).message || '视频流不可用'), 'error')
            } else { this.mpvActive = false; this.toast('硬解引擎启动失败，已回退内置播放：' + ((e as Error).message || ''), 'info') }
          }
        }
        if (!this.mpvActive && !restoreOld) {
          if (!activeRequest()) return
          if (!stream) throw new Error('该视频暂未返回可直接播放的 MP4 流（可能需要登录或仅提供 DASH）')
          const local = await api.proxyUrl(stream.url, 'https://www.bilibili.com/', stream.backupUrls ?? [])
          if (!activeRequest()) return
          el.src = local; el.load()
          await this.playVideoElement(el, startMs, autoplay)
          if (!activeRequest()) return
          this.qualityQn = resolvedQn
          this.biliStreamDiag = makeDiag(playedStream, 0)
        }
        if (restoreOld) return
        // Probe available qualities & fetch danmaku in the background (do not block playback).
        const itemId = item.id
        // For bangumi (and regular videos) probe with the highest tier so every served quality (including 4K/8K) is listed in the dropdown.
        const qualityProbe = epId ? api.biliBangumiQualities(epId, 127) : api.biliQualitiesFull(bvid, cid, 127).catch(() => api.biliQualities(bvid, cid, this.qualityQn))
        qualityProbe.then((list) => { if (activeRequest()) this.qualities = markRaw(list) }).catch(() => {})
        const dmDuration = Math.max(Number(duration) || 0, Number(item.durationMs) || 0, Number(this.durationMs) || 0)
        api.biliDanmaku(cid, dmDuration).then((list) => {
          if (!activeRequest()) return
          // A newer response for the same item supersedes the old list; an empty list is authoritative only for an item
          // that has not previously reported comments, so a transient empty reply cannot erase an already-loaded video.
          if (list.length || this._biliDanmakuItem !== item.id) { this.danmaku = markRaw(list); this._biliDanmakuItem = item.id }
        }).catch(() => {
          // Keep already-loaded comments for this exact item on a transient network failure; a new item clears stale comments.
          if (activeRequest() && this._biliDanmakuItem !== item.id) this.danmaku = []
        })
      } finally {
        if (this._biliAutoCapNativePending === requestId) this._biliAutoCapNativePending = 0
        if (this._biliManualNativePending === requestId) this._biliManualNativePending = 0
        // A cancelled automatic or manual open may already have attempted native replacement, even if the response arrives late or fails. Restore or continue to the newest cap only if the next newer operation did not take ownership itself.
        if (nativeOpenAttempted && !activeRequest()) await this.recoverCancelledCapOpen(item, startMs, autoplay, previousQn, requestId)
        if (autoCap && this._biliAutoCapCommittedRequest === requestId) this._biliAutoCapCommittedRequest = 0
        // Stale success/error must not remove a newer request's spinner or expose stalled recovery prematurely.
        if (activeRequest()) {
          this.videoResolving = false; this.loading = false
          if (autoCap) { this.dismissToast(this._biliAutoCapNoticeId); this._biliAutoCapNoticeId = 0 }
          else { this.dismissToast(this._biliManualNoticeId); this._biliManualNoticeId = 0 }
        }
      }
    },

    async recoverCancelledCapOpen(item: MediaItem, startMs: number, autoplay: boolean, previousQn: number, previousRequestId: number) {
      // Only the request that still owns the settled automatic open may start reconciliation. Manual selection, stop or new playback have already changed ownership.
      const capInvalidatedManual = this._biliCapInvalidatedManualRequest && this._biliCapInvalidatedManualRequest === previousRequestId
      if (!isTauri() || this.current?.id !== item.id || this.current?.source !== 'bilibili' || (this._biliRequestId !== previousRequestId && !capInvalidatedManual) || previousQn <= 0) return
      // A recovery loop already owns the surface; its own attempt's finally must not start a nested or competing loop.
      if (this._biliAutoCapReconcileId) return
      const token = ++this._biliRequestId
      this._biliAutoCapNativePending = 0
      if (capInvalidatedManual) this._biliCapInvalidatedManualRequest = 0
      this._biliAutoCapReconcileId = token
      let attemptId = 0
      let lastError = ''
      try {
        // Each pass waits for the previous fetch/native open to settle before reading the latest saved ceiling. There is never more than one in-flight attempt.
        while (this._biliAutoCapReconcileId === token && this.current?.id === item.id && this.current?.source === 'bilibili') {
          const latestCap = readBiliQualityCap()
          this.biliMaxQn = latestCap
          const restore = !exceedsBiliQualityCap(previousQn, latestCap)
          const target = restore ? previousQn : (chooseQualityCapChangeTarget(this.qualities, latestCap, previousQn)?.qn ?? 0)
          if (!target) break
          const planAtAttempt = this._biliCapPlanId
          attemptId = ++this._biliRequestId
          this._biliAutoCapRequestId = attemptId
          this.mpvActive = false; this.loading = true; this.videoResolving = true
          // The automatic switch announces itself only when startBilibili commits the visible native replacement; restoration of the previous picture stays silent.
          lastError = ''
          try { await this.startBilibili(item, startMs, autoplay, { qn: target, requestId: attemptId, automaticCapPlan: planAtAttempt }) } catch (e) { lastError = (e as Error).message || '' }
          if (this._biliAutoCapReconcileId !== token || this.current?.id !== item.id || this.current?.source !== 'bilibili') return
          // A newer ceiling changed the plan while this attempt fetched or opened. Ownership already rejected the stale result; reconcile once more to the latest cap.
          if (this._biliCapPlanId !== planAtAttempt) { this.dismissToast(this._biliAutoCapNoticeId); this._biliAutoCapNoticeId = 0; continue }
          if (this._biliRequestId === attemptId && this.mpvActive) {
            this.dismissToast(this._biliAutoCapNoticeId); this._biliAutoCapNoticeId = 0
            if (this._biliAutoCapRequestId === attemptId) this._biliAutoCapRequestId = 0
            return
          }
          this.loading = false; this.videoResolving = false; this.mpvActive = false; this.playing = false
          if (lastError) this.toast((restore ? '清晰度上限已保存；恢复当前画面失败：' : '清晰度上限已保存；按最新上限切换失败：') + lastError, 'error')
          return
        }
        if (this._biliAutoCapReconcileId === token && this.current?.id === item.id) { this.loading = false; this.videoResolving = false; this.mpvActive = false; this.playing = false }
      } finally {
        if (this._biliAutoCapReconcileId === token) {
          this._biliAutoCapReconcileId = 0
          if (this._biliAutoCapRequestId === attemptId) { this._biliAutoCapRequestId = 0; this._biliAutoCapNoticeId = 0 }
        }
      }
    },

    async setBilibiliQuality(qn: number, opts: { automaticCapPlan?: number; automaticRequestId?: number } = {}) {
      const item = this.current
      if (!item || item.source !== 'bilibili') return
      if (qn === this.qualityQn) { if (!opts.automaticCapPlan) this.toast('已经是当前清晰度', 'info'); return }
      const cap = readBiliQualityCap()
      this.biliMaxQn = cap
      if (exceedsBiliQualityCap(qn, cap)) { if (!opts.automaticCapPlan) this.toast('该清晰度超过当前清晰度上限，请先在设置中调高上限', 'info'); return }
      // Claim the switch now, before reading the current clock, so earlier pending opens are superseded.
      // An automatic cap follow-up has already reserved its request identity to be invalidated by a newer ceiling edit.
      const requestAtEntry = opts.automaticCapPlan === undefined ? ++this._biliRequestId : (opts.automaticRequestId ?? 0)
      if (!opts.automaticCapPlan) { this._biliAutoCapRequestId = 0; this._biliAutoCapCommittedRequest = 0; this._biliAutoCapNativePending = 0; this._biliManualNativePending = 0; this._biliCapInvalidatedManualRequest = 0; this._biliAutoCapReconcileId = 0; this.dismissToast(this._biliAutoCapNoticeId); this._biliAutoCapNoticeId = 0; this.dismissToast(this._biliManualNoticeId); this._biliManualNoticeId = 0 }
      // Both the setting revision and reserved request id must still be current. This closure is checked after every await, including in startBilibili.
      const ownsPlan = () => opts.automaticCapPlan === undefined || (this._biliCapPlanId === opts.automaticCapPlan && this._biliAutoCapRequestId === requestAtEntry)
      if (!requestAtEntry || !ownsPlan()) return
      // In mpv mode the fallback <video> has no media loaded; read the live engine's clock and pause state.
      const el = this.videoEl
      let t = this.positionMs
      let wasPlaying = this.playing
      if (this.mpvActive) {
        const st = await api.mpvState().catch(() => null)
        if (st) { t = st.positionMs; wasPlaying = !st.paused && !st.ended && st.active } else { wasPlaying = this.playing }
      } else if (el && el.getAttribute('src')) { t = Math.round(el.currentTime * 1000); wasPlaying = !el.paused }
      if (this.current?.id !== item.id || this._biliRequestId !== requestAtEntry || !ownsPlan()) return
      const label = this.qualities.find((q) => q.qn === qn)?.label ?? String(qn)
      // Manual choices announce immediately. Automatic cap follow-up only announces when it actually commits the visible replacement (inside startBilibili), so prefetch keeps the old picture and shows no misleading switch notice.
      if (opts.automaticCapPlan === undefined) this._biliManualNoticeId = this.toast(`正在切换到 ${label}…`, 'info')
      const automaticCapPlan = opts.automaticCapPlan
      try { await this.startBilibili(item, t, wasPlaying, { qn, requestId: requestAtEntry, automaticCapPlan }) } catch (e) {
        // An older selected tier can resolve/reject after a newer switch took over; only the winner may report.
        if (this.current?.id === item.id && this._biliRequestId === requestAtEntry && ownsPlan()) this.toast((e as Error).message, 'error')
      }
    },

    async playVideoElement(el: HTMLVideoElement, startMs: number, autoplay: boolean) {
      await new Promise<void>((resolve, reject) => {
        const onReady = () => { cleanup(); if (startMs > 0) { try { el.currentTime = startMs / 1000 } catch { /* ignore */ } } resolve() }
        const onErr = () => { cleanup(); reject(new Error('视频解码或加载失败')) }
        const cleanup = () => { el.removeEventListener('loadedmetadata', onReady); el.removeEventListener('error', onErr) }
        el.addEventListener('loadedmetadata', onReady); el.addEventListener('error', onErr)
      })
      el.volume = this.volume; el.muted = this.muted
      // The DOM fallback does not inherit mpv's speed; apply the same saved playback rate here too.
      const savedRate = readPersistedVideoRate()
      try { el.playbackRate = savedRate } catch { /* ignore */ }
      if (autoplay) { try { await el.play() } catch { /* autoplay may need gesture */ } }
      this.playing = autoplay && !el.paused
      this.engineState = this.playing ? 'playing' : 'paused'
    },

    teardownVideo(clearDanmaku = true) {
      // Invalidate any deferred seek from a superseded open; a new startBilibili bumps the id after this call.
      this._mpvOpenId = (this._mpvOpenId || 0) + 1
      // Always hide the native surface when teardown runs, including when MPV was already marked inactive.
      void api.mpvSetBounds(0, 0, 0, 0, false).catch(() => {})
      if (this.mpvActive) this.mpvActive = false
      const el = this.videoEl
      if (el) { try { el.pause(); el.removeAttribute('src'); el.load() } catch { /* ignore */ } }
      if (clearDanmaku) { this.danmaku = []; this._biliDanmakuItem = ''; this.qualities = []; this.biliStreamDiag = null }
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
      // Recent history is display-only bookkeeping and must never break playback when storage is stale or malformed.
      this.history = rememberRecentItem(this.history, item, 60)
      try { localStorage.setItem('wplayer.history', JSON.stringify(this.history.slice(0, 30))) } catch { /* ignore */ }
    },

    // ── Transport ───────────────────────────────────────────────────────
    /** Native pause writer that records the newest requested direction and re-applies it after an older delayed call settles; a newer choice is never overwritten. */
    async applyNativePaused(paused: boolean, opts: { choice?: number; onRollback?: () => void } = {}) {
      if (!this.mpvActive) return
      const choice = opts.choice ?? ++this._videoPauseChoiceId
      const previousPlaying = opts.onRollback ? !paused : this.playing
      try {
        await api.mpvSetPause(paused)
        if (choice !== this._videoPauseChoiceId && this.mpvActive) {
          const latestPaused = this.engineState === 'ended' || this.engineState === 'stopped' ? true : !this.playing
          if (latestPaused !== paused) await api.mpvSetPause(latestPaused).catch(() => {})
        }
      } catch (e) {
        if (choice !== this._videoPauseChoiceId) return
        // Roll the visible intent back to the last settled state only when this choice is still newest.
        this.playing = previousPlaying
        if (opts.onRollback) opts.onRollback()
        this.toast('设置播放/暂停失败：' + ((e as Error).message || '原生暂停设置失败'), 'error')
      }
    },
    async toggle() {
      const item = this.current
      if (!item) return
      if (this.isVideo) {
        if (this.mpvActive) {
          // At native EOF mpv keeps the last frame open (`keep-open=yes`); simply unpausing does
          // not rewind, so a play click must seek to the beginning and resume explicitly.
          if (this.engineState === 'ended' || this.engineState === 'stopped') {
            ++this._videoPauseChoiceId
            ++this._videoSeekChoiceId
            await api.mpvSetPause(true).catch(() => {})
            await api.mpvSeek(0).catch(() => {})
            await api.mpvSetPause(false).catch(() => {})
            this.positionMs = 0
            this.playing = true; this.engineState = 'playing'
            return
          }
          const next = !this.playing
          // Remember the newest user intent synchronously so a second rapid click toggles back instead of reading the stale old value while the first native call awaits.
          const previousPlaying = this.playing
          this.playing = next
          const choice = ++this._videoPauseChoiceId
          await this.applyNativePaused(!next, { choice, onRollback: () => { if (this._videoPauseChoiceId === choice) this.playing = previousPlaying } })
          if (choice !== this._videoPauseChoiceId) return
          if (!next) this.recordVideoProgress(this.positionMs, this.durationMs, true)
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
    async pause() { if (this.isVideo) { if (this.mpvActive) { const previousPlaying = this.playing; this.playing = false; const choice = ++this._videoPauseChoiceId; await this.applyNativePaused(true, { choice, onRollback: () => { if (this._videoPauseChoiceId === choice) this.playing = previousPlaying } }) } else { this.videoEl?.pause(); this.playing = false } } else { await api.audioPause() } },
    async play() { if (this.isVideo) { if (this.mpvActive) { if (this.engineState === 'ended' || this.engineState === 'stopped') { await this.toggle(); return } const previousPlaying = this.playing; this.playing = true; const choice = ++this._videoPauseChoiceId; await this.applyNativePaused(false, { choice, onRollback: () => { if (this._videoPauseChoiceId === choice) this.playing = previousPlaying } }) } else { await this.videoEl?.play().catch(() => {}); this.playing = true } } else await api.audioPlay() },
    /** Native seek writer that records the newest seek choice and re-applies the latest position if an older delayed seek settles afterwards. */
    async applyNativeSeek(ms: number, opts: { choice?: number; rollback?: (error: Error) => void } = {}) {
      if (!this.mpvActive) return
      const choice = opts.choice ?? this._videoSeekChoiceId
      try {
        await api.mpvSeek(ms)
        if (choice !== this._videoSeekChoiceId && this.mpvActive) {
          const latest = Math.max(0, Math.min(this.positionMs, this.durationMs || this.positionMs))
          if (latest !== ms) await api.mpvSeek(latest).catch(() => {})
        }
      } catch (e) {
        if (choice !== this._videoSeekChoiceId) return
        if (opts.rollback) opts.rollback(e as Error)
      }
    },
    async seek(ms: number) {
      ms = Math.max(0, Math.min(ms, this.durationMs || ms))
      const previousPosition = this.positionMs
      const choice = ++this._videoSeekChoiceId
      if (this.isVideo) { this._videoResumeGuard = null; if (ms <= 500 && this.current) this.clearVideoProgress(this.current.id) }
      this.positionMs = ms
      if (this.isVideo) {
        if (this.mpvActive) {
          if (this.engineState === 'ended' || this.engineState === 'stopped') {
            // Seeking away from a keep-open EOF needs a pause/seek/unpause cycle to restart decoding.
            ++this._videoPauseChoiceId
            await api.mpvSetPause(true).catch(() => {})
            await this.applyNativeSeek(ms, { choice })
            await api.mpvSetPause(false).catch(() => {})
            this.engineState = 'playing'
            this.playing = true
          } else await this.applyNativeSeek(ms, { choice, rollback: (e) => { if (this._videoSeekChoiceId === choice && this.isVideo && this.current) { this.positionMs = previousPosition; this.toast('设置视频播放进度失败：' + (e.message || '原生跳转失败'), 'error') } } })
        } else if (this.videoEl) this.videoEl.currentTime = ms / 1000
      } else if (this.engineState === 'ended' || this.engineState === 'stopped') {
        // Native rodio drains its source at EOF; seeking the emptied Player only changes get_pos and leaves status ended. Reload current audio through the normal start path at the requested position, like video EOF recovery/replay. Capture the item before awaits so a newer choice still owns this request.
        // startCurrent owns loading/playing state, request supersession and native failure feedback.
        if (!this.current) return
        this._audioSeekGuard = null
        ++this._audioSeekChoiceId
        await this.startCurrent(ms, true)
      } else {
        const choice = ++this._audioSeekChoiceId
        const trackId = this.current?.id ?? ''
        // Hold the committed target until a real native status reaches it; playback/pause status still updates normally.
        this._audioSeekGuard = { trackId, targetMs: ms, choice, until: Date.now() + AUDIO_SEEK_SETTLE_MS }
        try { await api.audioSeek(ms) } catch (e) {
          if (this._audioSeekChoiceId === choice && this._audioSeekGuard?.choice === choice) {
            this._audioSeekGuard = null
            if (this.current?.id === trackId && !this.isVideo) { this.positionMs = previousPosition; this.toast('设置歌曲播放进度失败：' + ((e as Error)?.message || '原生跳转失败'), 'error') }
          }
        }
      }
      this.updateActiveLine()
      if (this.lyricsWindowOpen) this.syncLyricsWindow()
    },
    async seekRatio(r: number) { await this.seek(Math.round(Math.max(0, Math.min(1, r)) * (this.durationMs || 0))) },
    /** Native master-volume writer shared by slider, mute, and startup. It serialises the latest effective level by re-applying after a superseded delayed call settles. */
    async applyNativeVolume(effective: number, opts: { rollback?: (error: Error) => void } = {}) {
      if (!this.mpvActive) return
      const choice = this._videoVolumeChoiceId
      try {
        await api.mpvSetVolume(effective)
        if (choice !== this._videoVolumeChoiceId && this.mpvActive) {
          const latest = this.muted ? 0 : this.volume
          if (latest !== effective) await api.mpvSetVolume(latest).catch(() => {})
        }
      } catch (e) {
        if (this._videoVolumeChoiceId !== choice) return
        if (opts.rollback) opts.rollback(e as Error)
        else if (this.mpvActive) await api.mpvSetVolume(this.muted ? 0 : this.volume).catch(() => {})
      }
    },
    async setVolume(v: number) {
      const previousVolume = this.volume, previousMuted = this.muted, previousAudible = this.lastAudibleVolume
      const previousVolStored = (() => { try { return localStorage.getItem('wplayer.volume') } catch { return null } })()
      const previousAudibleStored = (() => { try { return localStorage.getItem(LAST_AUDIBLE_VOLUME_KEY) } catch { return null } })()
      this.volume = Math.max(0, Math.min(1, v)); this.muted = false
      const choice = ++this._videoVolumeChoiceId
      try { localStorage.setItem('wplayer.volume', String(this.volume)); if (this.volume > 0.001) { this.lastAudibleVolume = this.volume; localStorage.setItem(LAST_AUDIBLE_VOLUME_KEY, String(this.volume)) } } catch { /* storage unavailable; keep in-memory level */ }
      await api.audioSetVolume(effectiveAudioVolume(this.volume, this.muted)).catch(() => {})
      if (choice !== this._videoVolumeChoiceId) return
      if (this.videoEl) { this.videoEl.volume = this.volume; this.videoEl.muted = false }
      await this.applyNativeVolume(this.muted ? 0 : this.volume, { rollback: (e) => {
        if (this._videoVolumeChoiceId !== choice) return
        this.volume = previousVolume; this.muted = previousMuted; this.lastAudibleVolume = previousAudible
        try { if (previousVolStored === null) localStorage.removeItem('wplayer.volume'); else localStorage.setItem('wplayer.volume', previousVolStored); if (previousAudibleStored === null) localStorage.removeItem(LAST_AUDIBLE_VOLUME_KEY); else localStorage.setItem(LAST_AUDIBLE_VOLUME_KEY, previousAudibleStored) } catch { /* ignore */ }
        if (this.videoEl) { this.videoEl.volume = previousVolume; this.videoEl.muted = previousMuted }
        api.audioSetVolume(effectiveAudioVolume(this.volume, this.muted)).catch(() => {})
        this.toast('设置音量失败：' + (e.message || '原生音量设置失败'), 'error')
      } })
    },
    async toggleMute() {
      // A zero slider is already silent. Treat the mute action as unmute-to-previous instead of flipping a
      // flag that leaves output at zero with a misleading "取消静音" label; normal mute still toggles normally.
      const previousMuted = this.muted, previousVolume = this.volume
      if (this.muted || this.volume <= 0.001) {
        this.muted = false
        if (this.volume <= 0.001) { await this.setVolume(this.lastAudibleVolume > 0.001 ? this.lastAudibleVolume : 0.8); return }
      } else this.muted = true
      const choice = ++this._videoVolumeChoiceId
      await api.audioSetVolume(this.muted ? 0 : this.volume).catch(() => {})
      if (choice !== this._videoVolumeChoiceId) return
      if (this.videoEl) this.videoEl.muted = this.muted
      await this.applyNativeVolume(this.muted ? 0 : this.volume, { rollback: (e) => {
        if (this._videoVolumeChoiceId !== choice) return
        this.muted = previousMuted; this.volume = previousVolume
        if (this.videoEl) this.videoEl.muted = previousMuted
        api.audioSetVolume(effectiveAudioVolume(this.volume, this.muted)).catch(() => {})
        this.toast('切换静音失败：' + (e.message || '原生音量设置失败'), 'error')
      } })
    },
    async next(auto = false) {
      if (!this.queue.length) return
      if (auto && this.repeat === 'one') {
        if (this.isVideo) {
          if (this.mpvActive) { ++this._videoPauseChoiceId; ++this._videoSeekChoiceId; await api.mpvSetPause(true).catch(() => {}); await api.mpvSeek(0).catch(() => {}); await api.mpvSetPause(false).catch(() => {}); this.engineState = 'playing'; this.playing = true }
          else if (this.videoEl) { this.videoEl.currentTime = 0; await this.videoEl.play().catch(() => {}) }
        } else {
          // The native rodio Player drops its source when a track reaches EOF; seeking/playing that empty queue cannot revive it.
          // Reload the same track from 0 through the normal start path so the cached/online file is decoded and counted again.
          await this.startCurrent(0, true)
        }
        return
      }
      if (this.shuffle && this.queue.length > 1) {
        let n = this.index; while (n === this.index) n = Math.floor(Math.random() * this.queue.length)
        this.index = n
      } else if (this.index < this.queue.length - 1) this.index += 1
      else if (this.repeat === 'all' || !auto) this.index = 0
      else {
        this.playing = false
        if (this.isVideo) { this.engineState = 'ended'; ++this._videoPauseChoiceId; await api.mpvSetPause(true).catch(() => {}) }
        else { this.engineState = 'stopped'; this.positionMs = 0 }
        return
      }
      // Manual next to a DIFFERENT item is an interrupted watch: startCurrent flushes the outgoing live position (including the last few seconds beyond the 5 s throttle) before stopping mpv. If manual next wraps onto the same item (single-item queue or shuffle picking itself), the stream restarts at 0 so drop the old bookmark first instead of letting early frames overwrite it with a tiny value. Automatic advance at EOF relies on onEnded having cleared the finished video; repeat-one replays the same cleared video.
      const target = this.queue[this.index]
      if (!auto && this.isVideo && this.mpvActive && this.current && this.current.id === target?.id) this.clearVideoProgress(this.current.id)
      await this.startCurrent(0, true)
    },

    async prev() {
      if (!this.queue.length) return
      if (this.positionMs > 3000) { await this.seek(0); return }
      const before = this.current?.id
      this.index = this.index > 0 ? this.index - 1 : this.queue.length - 1
      // Moving to a different item keeps the tiny pre-switch bookmark via startCurrent's flush (it is below the 10 s resume threshold anyway); wrapping onto the same item restarts it cleanly.
      if (this.isVideo && this.mpvActive && this.current && this.current.id === before) this.clearVideoProgress(this.current.id)
      await this.startCurrent(0, true)
    },
    /** True when a position sample should be written now: on force, or after >=5 s wall time and >=1.5 s playback movement. */
    shouldSaveVideoProgress(positionMs: number, durationMs: number, force = false): boolean {
      const item = this.current
      if (!item || !this.isVideo) return false
      if (!Number.isFinite(positionMs) || !Number.isFinite(durationMs)) return false
      const now = Date.now()
      if (force) return true
      if (this._videoProgressItemId !== item.id) return false
      if (!this._videoProgressSavedAt || now - this._videoProgressSavedAt < 5000) return false
      return Math.abs(positionMs - this._videoProgressLastPos) >= 1500
    },
    /** Before replacing the loaded stream, sample mpv's real position and save it for the outgoing video id. */
    async flushOutgoingVideoProgress(outgoingId: string) {
      if (!outgoingId || !this.mpvActive) return
      const guard = this._videoResumeGuard
      if (guard && guard.id === outgoingId && Date.now() < guard.until) return
      try {
        const st = await api.mpvState()
        if (!st || !st.active || st.durationMs <= 0 || st.positionMs <= 0) return
        if (st.ended) { this.clearVideoProgress(outgoingId); return }
        const before = this.videoProgress
        const after = applyVideoProgress(before, outgoingId, st.positionMs, st.durationMs)
        if (after !== before) { this.videoProgress = after; saveVideoProgress(after) }
        // Hand tracking over to the incoming item: once mpv loads it, its early frames must not be attributed to outgoingId.
        if (this._videoProgressItemId === outgoingId) { this._videoProgressItemId = ''; this._videoProgressSavedAt = 0; this._videoProgressLastPos = 0 }
      } catch { /* engine stopping */ }
    },
    /** Persist a resume bookmark for the currently open video when progress meaningfully changed; near the end the bookmark is cleared. */
    recordVideoProgress(positionMs: number, durationMs: number, force = false) {
      const item = this.current
      if (!item || !this.isVideo) return
      // While a new stream is being resolved/opened, queue.index may already point at the incoming item while mpv still reports the outgoing file. Never attribute those stale samples to the incoming video; the outgoing bookmark is written by flushOutgoingVideoProgress before mpvStop. A matching id is still allowed so a same-item quality switch/restart can record normally.
      if ((this.loading || this.videoResolving) && this._videoProgressItemId !== item.id) return
      const now = Date.now()
      const guard = this._videoResumeGuard
      if (guard && guard.id === item.id) {
        if (now > guard.until) this._videoResumeGuard = null
        else {
          // Still at the pre-seek frames: ignore them, or a near-zero sample would erase the bookmark being resumed.
          if (positionMs < guard.targetMs - 5000) return
          this._videoResumeGuard = null
        }
      }
      if (!force && this._videoProgressSavedAt && now - this._videoProgressSavedAt < 5000) return
      if (!force && Math.abs(positionMs - this._videoProgressLastPos) < 1500 && item.id === this._videoProgressItemId) return
      const before = this.videoProgress
      const after = applyVideoProgress(before, item.id, positionMs, durationMs)
      if (after !== before) {
        this.videoProgress = after
        saveVideoProgress(after)
        this._videoProgressSavedAt = now
        this._videoProgressItemId = item.id
        this._videoProgressLastPos = Math.round(positionMs)
      }
    },
    clearVideoProgress(id: string) {
      const before = this.videoProgress
      const after = removeVideoProgress(before, id)
      if (after !== before) { this.videoProgress = after; saveVideoProgress(after) }
      if (this._videoResumeGuard?.id === id) this._videoResumeGuard = null
      if (this._videoProgressItemId === id) { this._videoProgressItemId = ''; this._videoProgressSavedAt = 0; this._videoProgressLastPos = 0 }
    },
    /** Forget every saved video resume bookmark (used by the Settings “清除视频续播进度” button). Does not touch playback history, library or downloads. */
    clearAllVideoProgress() {
      this.videoProgress = clearVideoProgressMap()
      this._videoResumeGuard = null
      this._videoProgressSavedAt = 0
      this._videoProgressItemId = ''
      this._videoProgressLastPos = 0
      saveVideoProgress(this.videoProgress)
    },
    onEnded() {
      // A video that reached its natural end must restart from the beginning next time.
      if (this.current && this.isVideo) this.clearVideoProgress(this.current.id)
      if (this._endedLock) return
      this._endedLock = true; window.setTimeout(() => { this._endedLock = false }, 400)
      void this.next(true)
    },
    /** Apply a playback speed to native and DOM fallback, preserving the newest choice when an older native call completes late. */
    async applyVideoRate(requested: number, opts: { rollbackOnFailure?: boolean } = {}) {
      const rate = clampVideoRate(requested)
      if (this.videoEl) { try { this.videoEl.playbackRate = rate } catch { /* ignore */ } }
      if (!this.mpvActive) return
      const choice = opts.rollbackOnFailure ? ++this._videoRateChoiceId : this._videoRateChoiceId
      const previousStored = (() => { try { return localStorage.getItem(VIDEO_RATE_STORAGE_KEY) } catch { return null } })()
      try {
        await api.mpvSetRate(rate)
        // An older call may finish after a newer selection. Re-assert the latest saved speed so native agrees with the user's visible choice.
        if (choice !== this._videoRateChoiceId) {
          const latest = readPersistedVideoRate()
          if (latest !== rate && this.mpvActive) await api.mpvSetRate(latest).catch(() => {})
        }
      } catch (e) {
        if (opts.rollbackOnFailure && choice === this._videoRateChoiceId) {
          try { if (previousStored === null) localStorage.removeItem(VIDEO_RATE_STORAGE_KEY); else localStorage.setItem(VIDEO_RATE_STORAGE_KEY, previousStored) } catch { /* ignore */ }
          const previousRate = previousStored === null ? 1 : clampVideoRate(previousStored)
          if (this.videoEl) { try { this.videoEl.playbackRate = previousRate } catch { /* ignore */ } }
          this.toast('设置视频播放速度失败：' + ((e as Error).message || ''), 'error')
        }
      }
    },
    async setVideoRate(r: number) {
      const rate = clampVideoRate(r)
      const previousRate = readPersistedVideoRate()
      let previousStored: string | null = null
      try { previousStored = localStorage.getItem(VIDEO_RATE_STORAGE_KEY) } catch { /* storage unavailable */ }
      this._videoRateChoiceId += 1
      localStorage.setItem(VIDEO_RATE_STORAGE_KEY, String(rate))
      if (this.videoEl) { try { this.videoEl.playbackRate = rate } catch { /* ignore */ } }
      if (!this.mpvActive) return
      const choice = this._videoRateChoiceId
      try {
        await api.mpvSetRate(rate)
        if (choice !== this._videoRateChoiceId) {
          const latest = readPersistedVideoRate()
          if (latest !== rate && this.mpvActive) await api.mpvSetRate(latest).catch(() => {})
        }
      } catch (e) {
        if (choice === this._videoRateChoiceId) {
          try { if (previousStored === null) localStorage.removeItem(VIDEO_RATE_STORAGE_KEY); else localStorage.setItem(VIDEO_RATE_STORAGE_KEY, previousStored) } catch { /* storage unavailable */ }
          if (this.videoEl) { try { this.videoEl.playbackRate = previousRate } catch { /* ignore */ } }
          this.toast('设置视频播放速度失败：' + ((e as Error).message || ''), 'error')
        }
      }
    },
    /** User-initiated recovery for an empty/stalled native video surface: re-resolve fresh signed URLs and reopen. */
    async retryVideoPlayback() {
      const item = this.current
      if (!item || !this.isVideo || !this.mpvActive || this.loading || this.videoResolving) return
      // The stalled file has zero usable frames, so there is no position to preserve; restart at 0.
      this.toast('正在重新获取视频流…', 'info')
      try { await this.startCurrent(0, true) } catch (e) { this.toast((e as Error).message || '重新加载失败', 'error') }
    },
    async stopAll() {
      this._biliRequestId += 1; this._biliCapPlanId += 1; this._biliAutoCapRequestId = 0; this._biliAutoCapCommittedRequest = 0; this._biliAutoCapNativePending = 0; this._biliManualNativePending = 0; this._biliCapInvalidatedManualRequest = 0; this._biliAutoCapReconcileId = 0
      // Invalidation above means in-flight cap work will not clean its own spinner or progress toast; stopping is a user-visible end state even if native stop later rejects.
      this.loading = false; this.videoResolving = false
      this.dismissToast(this._biliAutoCapNoticeId); this._biliAutoCapNoticeId = 0
      this.dismissToast(this._biliManualNoticeId); this._biliManualNoticeId = 0
      if (this.mpvActive) await api.mpvStop().catch(() => {})
      this.teardownVideo(); await api.audioStop().catch(() => {})
      this._playEpoch += 1; this._lyricsEpoch += 1; this._audioSeekChoiceId += 1; this._audioSeekGuard = null; this.lyricsLoading = false; this.heartbeatOn = false
      this.playing = false; this.positionMs = 0; this.engineState = 'stopped'; this.spectrum.fill(0)
      if (this.stage === 'video') this.stage = 'pages'
    },
    cycleRepeat() { this.repeat = this.repeat === 'off' ? 'all' : this.repeat === 'all' ? 'one' : 'off' },
    toggleShuffle() { this.shuffle = !this.shuffle },
    toggleDanmaku() { this.danmakuOn = !this.danmakuOn },
    setLyricOffset(ms: number) { this.lyricOffsetMs = clampLyricOffset(ms); this.updateActiveLine(); if (this.lyricsWindowOpen) this.syncLyricsWindow() },
    restoreHistory() {
      try { this.history = parseRecentHistory(localStorage.getItem('wplayer.history')) } catch { this.history = [] }
      this.volume = readPersistedVolume(localStorage.getItem('wplayer.volume'))
      try {
        const savedVolume = readSavedVolume(localStorage.getItem('wplayer.volume'))
        const savedAudible = readSavedVolume(localStorage.getItem(LAST_AUDIBLE_VOLUME_KEY))
        this.lastAudibleVolume = savedVolume !== null && savedVolume > 0.001 ? savedVolume : savedAudible !== null && savedAudible > 0.001 ? savedAudible : 0.8
      } catch { this.lastAudibleVolume = 0.8 }
    },
  },
})

/** Load local lyrics: same-name sidecar (.lrc/.LRC/.yrc) first, then embedded tags in the audio file. */
async function loadLocalLyrics(item: MediaItem): Promise<Lyrics | null> {
  const p = item.localPath ?? ''
  if (!p || !isTauri()) return null
  let base = ''
  try {
    const { convertFileSrc } = await import('@tauri-apps/api/core')
    base = p.replace(/\.[^.\\/]+$/, '')
    return await loadLocalLyricsWithFallback({
      readSidecar: async (ext) => {
        const res = await fetch(convertFileSrc(base + '.' + ext))
        return res.ok ? res.text() : null
      },
      readEmbedded: async () => item.id ? api.embeddedLyrics(item.id) : null,
      parse: parseLrcText,
    })
  } catch { return null }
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
  // Every surviving row came from an explicit [mm:ss.xx] tag. A valid timed lyric may contain only a
  // single line at 00:00.00 (or start there and never advance); checking for a positive start would
  // misclassify it as untimed and hide the desktop lyrics entirely. Metadata/untimed text yields no rows.
  return { synced: lines.length > 0, lines, instrumental: false, provider: 'local' }
}

export { trackToItem, videoToItem }
