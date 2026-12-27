<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { Play, Pause, SkipBack, SkipForward, Volume2, VolumeX, Maximize, PictureInPicture2, Captions, CaptionsOff, MessageSquare, ArrowLeft, Heart, LoaderCircle, RotateCcw, Settings2, Check, Gauge, Cpu, MonitorPlay, X, MessageSquareText, Star, ThumbsUp, Share2, Radio, Coins, Bookmark, BookmarkCheck, Sparkles, ListVideo, RefreshCw, CircleAlert, ChevronDown , Minus, Copy} from 'lucide-vue-next'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'
import { useLibraryStore } from '@/stores/library'
import { isTauri, api, type Danmaku, type BiliViewPoint } from '@/api'
import { activeChapterIndex, chapterNavigationTarget, chapterSpanPercent, extractChapters, fmtChapterTime, progressPercent } from '@/lib/chapters'
import { doubleTapSeekSeconds, formatSeekHud, gestureZone, previewSeekMs, swipeSeekSeconds, swipeVolumeDelta, type GestureZone } from '@/lib/videoGestures'
import { videoStageKeyAction } from '@/lib/keyboardShortcuts'
import { DanmakuRenderer, DEFAULT_DANMAKU_OPTIONS, buildDanmakuAndCaptionsAss, type DanmakuOptions, type DanmakuClock } from '@/lib/danmaku'
import { countBlockedDanmaku, parseDanmakuBlockRules, readSuspendedDanmakuRules, removeDanmakuBlockRule, restoreDanmakuBlockRules, saveSuspendedDanmakuRules, suspendDanmakuBlockRules } from '@/lib/danmakuBlock'
import { shouldRetryDanmakuPush, danmakuPushRetryDelay } from '@/lib/danmakuPushRetry'
import { buildDanmakuHeatCurve, extractHighlights, heatCurvePath, topHeatBuckets } from '@/lib/videoHeat'
import { formatVideoResumeTime, videoResumePositionMs } from '@/lib/videoProgress'
import { videoProgressKeyTarget } from '@/lib/videoProgressKeys'
import { scrubMsAt, scrubRatioAt, scrubTipPercent } from '@/lib/videoScrub'
import { playbackAdvice } from '@/lib/videoPlaybackAdvice'
import { readSubVisible } from '@/lib/subtitleStyle'
import { backdropDismissAllowed } from '@/lib/pickerBackdrop'
import { clampVideoRate, readPersistedVideoRate } from '@/lib/videoRate'
import { isPlainEnterSubmit } from '@/lib/replySubmit'
import { isTextEntryTarget, videoStageEscapeAction } from '@/lib/modalKeys'
import { nextAutoPlayRecommendation, readBiliAutoPlay, writeBiliAutoPlay } from '@/lib/biliAutoPlay'
import { containRect, isFloatingVideoPanel, measureStageRegion, nativeBoundsForStage, shouldHideNativeVideoForOverlay } from '@/lib/videoStage'

const player = usePlayerStore()
const nav = useNavStore()
// Any drawer/modal opened above the video stage hides the native child window (the webview cannot draw over it), while playback keeps running.
const library = useLibraryStore()
// Minimal window chrome while the transparent video stage hides TitleBar: a draggable top strip keeps
// minimize / maximize / close reachable without taking any picture space from the native mpv surface.
const vsWinMax = ref(false)
let vsWin: Awaited<ReturnType<typeof import('@tauri-apps/api/window').getCurrentWindow>> | null = null
let vsWinOffResize: (() => void) | null = null
// Logical inner size captured before maximizing so 'restore' returns to the same large window on high-DPI displays.
let vsWinRestoreSize: { width: number; height: number } | null = null
async function getVsWin() { if (!vsWin) { const { getCurrentWindow } = await import('@tauri-apps/api/window'); vsWin = getCurrentWindow() } return vsWin }
async function vsWinMin() { try { (await getVsWin()).minimize() } catch { /* browser preview */ } }
async function vsWinMaxToggle() { try { const w = await getVsWin(); const wasMax = await w.isMaximized(); const scale = await w.scaleFactor(); if (!wasMax) { const sz = await w.innerSize(); vsWinRestoreSize = { width: sz.width / scale, height: sz.height / scale } } await w.toggleMaximize(); const nowMax = await w.isMaximized(); if (wasMax && vsWinRestoreSize) { const target = vsWinRestoreSize; vsWinRestoreSize = null; const cur = await w.innerSize(); if (Math.abs(cur.width - target.width * scale) > 4 || Math.abs(cur.height - target.height * scale) > 4) { const { LogicalSize } = await import('@tauri-apps/api/window'); await w.setSize(new LogicalSize(Math.round(target.width), Math.round(target.height))).catch(() => {}) } } vsWinMax.value = nowMax } catch { /* browser preview */ } }
async function vsWinClose() { try { (await getVsWin()).close() } catch { /* browser preview */ } }
// Dragging the window from the video stage. A transparent children-ignoring host window means drags
// must be started explicitly from the WebView, and only on empty/non-interactive chrome: buttons,
// inputs, links, scrollers, popovers and the clickable picture surface stay interactive.
const VS_DRAG_BLOCKERS = 'button, input, select, textarea, a, label, [role="slider"], [role="menu"], [role="dialog"], .pop-panel, .coin-pop, .vs-info, .vs-chapters, .vs-heat-panel, .vs-pages, .vs-related, .vs-fav-item, .vs-chapter-row, .vs-heat-peak, .vs-hit, .vs-subtitle, .vs-gesture-hud, .vs-win-btns, .vs-bottom, .vs-progress, .pop-wrap'
function vsCanStartDrag(e: PointerEvent): boolean {
  if (e.button !== 0) return false
  const target = e.target as HTMLElement | null
  if (!target) return false
  if (target.closest(VS_DRAG_BLOCKERS)) return false
  if (target.closest('button, input, select, textarea, a')) return false
  return true
}
async function vsWinStartDrag(e: PointerEvent) {
  if (!vsCanStartDrag(e)) return
  // Do not let the gesture handler treat a window-drag press as a play/pause tap or swipe.
  e.stopPropagation()
  e.preventDefault()
  try { (await getVsWin()).startDragging() } catch { /* browser preview or drag unavailable */ }
}
async function initVsWinWatch() { if (!isTauri()) return; try { const w = await getVsWin(); vsWinMax.value = await w.isMaximized(); vsWinOffResize = await w.onResized(async () => { try { vsWinMax.value = await w!.isMaximized() } catch { /* ignore */ } }) } catch { /* ignore */ } }
initVsWinWatch()

const wrap = ref<HTMLElement | null>(null)
const topRef = ref<HTMLElement | null>(null)
const bottomRef = ref<HTMLElement | null>(null)
const progressRef = ref<HTMLElement | null>(null)
const videoRef = ref<HTMLVideoElement | null>(null)
const mpvSurface = ref<HTMLDivElement | null>(null)
let mpvTimer = 0
let mpvLastPos = 0
let mpvLastLoadSeq = -1
let mpvWasActive = false
// Local-video listening history: only real decoded progress (or a true end) reports a milestone.
let historyVideoId = ''
let historyVideoPos = -1
let historyVideoSeq = 0
let progressVideoId = ''
let progressMpvVideoId = ''
const mpvClock = { currentTime: 0, paused: true, ended: false } as DanmakuClock & { currentTime: number; paused: boolean; ended: boolean }
// Timeline press-drag scrub: the bar previews locally and commits a single seek on release; the store's position stays the true playback position until then.
const scrubRatio = ref<number | null>(null)
let scrub: { pointerId: number; ratio: number; chapterIndex: number | null; startX: number; dragged: boolean } | null = null
const shownRatio = computed(() => scrubRatio.value ?? player.progress)
const shownPositionMs = computed(() => scrubRatio.value === null ? player.positionMs : Math.round(scrubRatio.value * (player.durationMs || 0)))
const dmCanvas = ref<HTMLCanvasElement | null>(null)
const controlsVisible = ref(true)
const subtitles = ref<{ lan: string; lanDoc: string; url: string }[]>([])
const activeSub = ref<string>('')
const subText = ref('')
const subLines = ref<{ startMs: number; endMs?: number | null; text: string }[]>([])
const subOpen = ref(false)
const subLoading = ref(false)
const chaptersOpen = ref(false)
/** Saved resume bookmark for the video on stage, or 0 when there is none / it is too near the end to resume. */
const resumeBookmarkMs = computed(() => { const item = player.current; if (!item || item.kind !== 'video') return 0; return videoResumePositionMs(player.videoProgress[item.id], player.durationMs || item.durationMs || 0) })
const resumePercent = computed(() => { const dur = player.durationMs || player.current?.durationMs || 0; return dur > 0 && resumeBookmarkMs.value > 0 ? Math.max(1, Math.min(100, Math.round(resumeBookmarkMs.value / dur * 100))) : 0 })
async function restartFromBeginning() {
  const item = player.current
  if (!item || !player.isVideo) return
  // Explicit user choice: forget the bookmark first, then seek to 0 on the current engine (keeps the loaded stream).
  player.clearVideoProgress(item.id)
  await player.seek(0)
  player.toast('已从头播放，并清除这条视频的续播进度', 'info')
}
// Pointer/touch gesture HUD on the video picture: double-tap left/right seeks ±10s, horizontal swipe
// previews and applies a relative seek, vertical swipe adjusts volume. Works for mpv and DOM video.
const gestureHud = ref<{ text: string; kind: 'seek' | 'volume' } | null>(null)
let gesture: { pointerId: number; x: number; y: number; time: number; baseMs: number; baseVol: number; kind: 'none' | 'seek' | 'volume'; applied: boolean; zone: GestureZone } | null = null
let gestureHudTimer = 0
let lastTapAt = 0
let lastTapX = 0
let lastTapTimer = 0
// A single-tap play/pause action is deferred briefly to distinguish it from a double-tap seek. It belongs to the
// stage and video that received the tap, so leaving the stage or switching videos must revoke it before it fires in the background.
function cancelPendingTap() {
  window.clearTimeout(lastTapTimer); lastTapTimer = 0; lastTapAt = 0
}
// Opening the stage on the first click of a double-click mounts a new picture surface under the pointer. The rest of
// that opening gesture must not reach the tap handler (which would pause the video that was just started).
let stageOpenedAt = 0
watch(() => player.stage === 'video' ? (player.current?.id ?? '') : '', (id, previous) => {
  cancelPendingTap()
  if (id && id !== previous) stageOpenedAt = performance.now()
}, { immediate: true })
const activeSubDoc = computed(() => subtitles.value.find(s => s.url === activeSub.value)?.lanDoc || '')
// Bilibili chapters come from the signed player/wbi/v2 `view_points` list (type=2 rows, seconds).
const viewPoints = ref<BiliViewPoint[]>([])
const chapters = computed(() => extractChapters(viewPoints.value))
const heatOpen = ref(false)
const autoPlayRcmd = ref(readBiliAutoPlay())
let autoRecommendGuard = ''
function toggleAutoPlayRcmd() { autoPlayRcmd.value = writeBiliAutoPlay(!autoPlayRcmd.value); player.toast(autoPlayRcmd.value ? '已开启自动连播推荐视频：队列结束后将继续播放相关推荐' : '已关闭自动连播推荐视频', 'info') }
async function maybeAutoPlayRecommendation(endedId: string, endedSeq: number) {
  if (!autoPlayRcmd.value || !isBili.value) return
  if (!endedId) return
  const guard = endedId + '|' + endedSeq
  if (autoRecommendGuard === guard) return
  // Player.onEnded()/next(true) is async (native pause + queue-end bookkeeping). Wait for it to settle while
  // confirming the user has not started another item or replayed manually in the meantime.
  for (let attempt = 0; attempt < 8; attempt++) {
    await new Promise<void>((r) => window.setTimeout(r, attempt === 0 ? 180 : 220))
    if (!autoPlayRcmd.value || !isBili.value || player.current?.id !== endedId) return
    const stillEnded = player.engineState === 'ended' || player.engineState === 'stopped' || (!player.playing && !player.loading)
    if (!stillEnded) continue
    if (!rcmdVideos.value.length && !rcmdLoading.value) await loadRcmd()
    if (!autoPlayRcmd.value || player.current?.id !== endedId) return
    const next = nextAutoPlayRecommendation(endedId, relatedVideos.value, rcmdVideos.value, player.queue)
    if (!next) return
    autoRecommendGuard = guard
    player.toast('已自动连播推荐：' + (next.title || next.subtitle || '下一条推荐视频'), 'info')
    await player.playItem(next)
    return
  }
}
// Official highlight thumbnails (if a kind=1 row carries imgUrl) are fetched through the existing image proxy only when the high-energy panel is opened.
const heatThumbs = ref<Record<string, string>>({})
const heatThumbBusy = ref(false)
async function loadHeatThumbs() {
  if (heatThumbBusy.value) return
  const pending = highlights.value.filter((h) => h.imgUrl && !heatThumbs.value[h.imgUrl]).map((h) => h.imgUrl).filter((u, i, arr) => arr.indexOf(u) === i).slice(0, 6)
  if (!pending.length) return
  const token = extrasToken
  heatThumbBusy.value = true
  try {
    const entries = await Promise.all(pending.map(async (u) => {
      try { const data = await api.fetchCover(u, 'https://www.bilibili.com/'); return [u, typeof data === 'string' && data.startsWith('data:image/') ? data : ''] as const } catch { return [u, ''] as const }
    }))
    if (token !== extrasToken) return
    const next = { ...heatThumbs.value }
    for (const [u, data] of entries) next[u] = data
    heatThumbs.value = next
  } finally { heatThumbBusy.value = false }
}
function coverThumb(url: string): string { return (url && heatThumbs.value[url]) || '' }
// Server-curated highlight moments (view_points kind 1) are separate from chapters; the PBP endpoint was unavailable anonymously, so the local density curve is explicitly labelled as computed from danmaku.
const highlights = computed(() => (isBili.value ? extractHighlights(viewPoints.value, player.durationMs) : []))
const heatCurve = computed(() => (isBili.value && player.durationMs > 0 ? buildDanmakuHeatCurve(player.danmaku, player.durationMs) : null))
const heatPath = computed(() => heatCurvePath(heatCurve.value, 100, 20))
const heatPeaks = computed(() => topHeatBuckets(heatCurve.value, 4))
const heatPeakLabels = computed(() => heatPeaks.value.map((h) => fmtChapterTime(Math.round(h.atMs / 1000))))
const heatTooltip = computed(() => { const c = heatCurve.value; if (!c) return ''; return `本地弹幕热度：${c.totalValid} 条有效弹幕，分 ${c.bucketCount} 段；峰值段 ${c.maxCount} 条。曲线由已加载的公开弹幕按时间分桶归一化生成，不是 B 站官方 PBP 数据。` })
const activeChapter = computed(() => activeChapterIndex(chapters.value, player.positionMs))
const detailDesc = ref('')
const descOpen = ref(false)
const qualityOpen = ref(false)
const dmSettingsOpen = ref(false)
const rateOpen = ref(false)
const rates = [0.75, 1, 1.25, 1.5, 2]
// Native mpv applies the persisted speed without emitting the DOM ratechange event; seed the UI from the same value.
const rate = ref(readPersistedVideoRate())
const stats = ref({ fps: 0, dropped: 0, voDropped: 0, displaySync: false, displayFps: 0, width: 0, height: 0 })
// One conservative hint derived from native mpv telemetry; null when healthy or unavailable.
const playbackHint = computed(() => playbackAdvice({ mpvActive: player.mpvActive, hwdec: player.mpvHwdec, displaySync: stats.value.displaySync, fps: stats.value.fps, dropped: stats.value.dropped, voDropped: stats.value.voDropped, width: stats.value.width, height: stats.value.height, syncMode: player.videoSyncMode, decodeMode: player.videoDecodeMode, displayFps: stats.value.displayFps }))
const aid = ref(0)
const isFav = ref(false)
const isLikedVideo = ref(false)
const rcmdVideos = ref<any[]>([])
const rcmdLoading = ref(false)
const showPages = ref(false)
const pageList = ref<{ cid: number; page: number; title: string; durationMs: number }[]>([])
const activeCid = ref(0)
// Shared quality-cap storage and options keep this popover, the Settings page and the player store in sync.
import { BILI_QUALITY_CAPS as qnCaps, biliQualityCapLabel, normalizeBiliQualityCap } from '@/lib/biliQualityCap'
import { hasKnownQualityCapTarget, qualityCapFeedback } from '@/lib/qualityCapTarget'
import { biliClarityHeadline, biliClarityReportLines } from '@/lib/biliStreamReport'
import { VIDEO_DECODE_MODES, decodeBadgeText, videoDecodeLabel } from '@/lib/videoDecode'
// Single reactive source of truth: the player store field updated by Settings and by this page, so
// a cap changed in Settings is reflected immediately in the quality label and dropdown filter.
const maxQn = computed(() => player.biliMaxQn)
const coinBusy = ref(false)
const coinOpen = ref(false)
const inLater = ref(false)
const laterBusy = ref(false)
const relatedVideos = ref<any[]>([])
const tags = ref<string[]>([])
const favFolders = ref<{ id: number; title: string; mediaCount: number }[]>([])
const favOpen = ref(false)
const favSelected = ref<number[]>([])
const sideTab = ref<'info' | 'related'>('info')
const frameShot = ref('')
const dmOpts = ref<DanmakuOptions>({ ...DEFAULT_DANMAKU_OPTIONS, ...loadDmOptions() })
let hideTimer = 0
let lastMove = 0
let renderer: DanmakuRenderer | null = null
let statsTimer = 0
let fpsRaf = 0
let lastFrameAt = 0
let frames = 0
let fpsWindowStart = 0
let ro: ResizeObserver | null = null
let extrasToken = 0
let dmPushTimer = 0
let dmPushSeq = 0
let ipcWarned = false
// Freeze frame shown over the hidden native surface while DOM popovers / drawers cover the stage or the video is paused.
const snapshotSrc = ref('')
// Native libmpv may remain "active" with zero video frames when a CDN stream is rejected or
// stalls. Show a recovery action instead of an endless spinner/black surface; never auto-switch engine.
const stalledTicks = ref(0)
const nativeStalled = ref(false)
const nativeStarting = computed(() => player.mpvActive && player.stage === 'video' && !stats.value.width && !player.loading && !player.videoResolving)
const snapshotShown = ref(false)
const snapshotBox = ref({ left: 0, top: 0, width: 0, height: 0 })
let snapshotBusy = false
let snapshotAgain = false
let snapshotFailures = 0
let snapshotNextAt = 0

function loadDmOptions(): Partial<DanmakuOptions> { try { return JSON.parse(localStorage.getItem('wplayer.danmakuOpts') || '{}') } catch { return {} } }
function saveDmOptions() { try { localStorage.setItem('wplayer.danmakuOpts', JSON.stringify(dmOpts.value)); } catch { /* ignore */ } }
function applyDmOptions() { renderer?.setOptions(dmOpts.value); saveDmOptions(); queueDanmakuPush() }

// Full-screen modals/drawers cover the native mpv child window (WebView cannot paint over it); only those use the snapshot fallback.
// Non-modal controls (recommendations, quality, rate, danmaku settings, chapters, captions, favorites, coin)
// are translucent DOM popovers floating over the live picture. They never shrink, resize or change the
// native video rectangle, so the playing picture keeps its exact size and aspect ratio while any panel is open.
// In fullscreen the comments drawer is a live right drawer beside the native picture, so it must not hide
// the mpv surface (and thereby trigger the freeze-frame PNG). Outside fullscreen it stays a blocking modal.
const commentsFullscreenRail = ref(false)
function syncCommentsFullscreenRail() { commentsFullscreenRail.value = !!document.fullscreenElement && !!nav.commentsOpen }
const blockingOverlayOpen = computed(() => shouldHideNativeVideoForOverlay({ commentsOpen: nav.commentsOpen, commentsFullscreenRail: commentsFullscreenRail.value, loginOpen: nav.loginOpen, queueOpen: nav.queueOpen, paletteOpen: nav.paletteOpen, eqOpen: player.eqOpen, pagesOpen: showPages.value }))
// Kept for template/class semantics only: `has-rail` marks that a floating panel is open, it no longer
// reserves a rail or touches mpv bounds.
const railPanelOpen = computed(() => !!(descOpen.value || favOpen.value || qualityOpen.value || dmSettingsOpen.value || rateOpen.value || chaptersOpen.value || heatOpen.value || subOpen.value || coinOpen.value || commentsFullscreenRail.value))
const overlayOpen = computed(() => !!(blockingOverlayOpen.value || railPanelOpen.value))
const railTop = ref(116)
const current = computed(() => player.current)
const isBili = computed(() => current.value?.source === 'bilibili')
// PGC bangumi episodes do not support the archive-only like/coin/favorite/watch-later/comments/tags APIs.
const isBangumi = computed(() => Number(current.value?.bangumiEpId || 0) > 0)
const isBiliArchive = computed(() => isBili.value && !isBangumi.value)
const isNetease = computed(() => current.value?.source === 'netease')
const likedNow = computed(() => isNetease.value && (library.likedIds as number[]).includes(Number(current.value?.nativeId ?? current.value?.id.replace('ne:', ''))))
const qualityOptions = computed(() => player.qualities)
// Transparent explanation of what the last Bilibili playurl call actually delivered vs. the advertised ladder.
const biliDiag = computed(() => (isBili.value ? player.biliStreamDiag : null))
const biliDiagHeadline = computed(() => (biliDiag.value ? biliClarityHeadline(biliDiag.value) : ''))
const biliDiagLines = computed(() => (biliDiag.value ? biliClarityReportLines(biliDiag.value) : []))
const currentQualityLabel = computed(() => { const l = player.qualityLabel || (current.value?.badges?.[0] ?? '自动'); return maxQn.value > 0 ? l + ' · 上限 ' + (qnCaps.find((x) => x.v === maxQn.value)?.l ?? maxQn.value) : l })
const filteredQualities = computed(() => maxQn.value > 0 ? qualityOptions.value.filter((q) => q.qn <= maxQn.value) : qualityOptions.value)
// DOM <video> is used whenever the native engine is not driving the picture (libmpv missing, fallback after failure).
const showDomVideo = computed(() => !player.mpvActive)
// Canvas danmaku is drawn by the DOM fallback; with mpv, libass renders the same comments inside the native GPU surface.
const showCanvasDm = computed(() => isBili.value && player.danmakuOn && !player.mpvActive)
const showSnapshot = computed(() => snapshotShown.value && !!snapshotSrc.value && player.mpvActive && player.stage === 'video')
const canvasInsets = ref({ top: 72, bottom: 104, height: 600 })
// The snapshot is the full 16:9 native frame (with libass comments and letterboxing baked in),
// not a crop of the stage: fit it inside the same video rectangle the native surface occupies.
const snapshotStyle = computed(() => { const b = snapshotBox.value; const fit = containRect({ width: b.width, height: b.height }, { width: stats.value.width || 16, height: stats.value.height || 9 }); return { left: (b.left + fit.left) + 'px', top: (b.top + fit.top) + 'px', width: fit.width + 'px', height: fit.height + 'px' } })
// The native surface stays mapped whenever the video stage owns the picture; only DOM popovers/drawers (which cannot be drawn over it) and leaving the stage hide it. Pausing keeps the frozen native frame visible.
const mpvNativeWanted = computed(() => player.mpvActive && player.stage === 'video' && !blockingOverlayOpen.value)

onMounted(() => {
  if (videoRef.value) player.attachVideo(videoRef.value)
  if (dmCanvas.value) {
    try {
      renderer = new DanmakuRenderer(dmCanvas.value, (_fps, low) => { if (low) player.toast('检测到帧率偏低，已自动降低弹幕密度', 'info') })
      renderer.setOptions(dmOpts.value)
    } catch { renderer = null }
  }
  ro = new ResizeObserver(() => { renderer?.resize(); syncMpvBounds() })
  if (dmCanvas.value) ro.observe(dmCanvas.value)
  if (wrap.value) ro.observe(wrap.value)
  window.addEventListener('mousemove', wake)
  window.addEventListener('keydown', onKey)
  window.addEventListener('keydown', onStageEscapeCapture, true)
  document.addEventListener('fullscreenchange', onFullscreenChange)
  document.addEventListener('webkitfullscreenchange', onFullscreenChange as EventListener)
  // Danmaku list / options / visibility feed both the canvas fallback and the mpv libass track.
  watch(() => player.danmaku, (list) => { const items = (list || []) as Danmaku[]; renderer?.setData(items); queueDanmakuPush() }, { immediate: true })
  watch(() => player.danmakuOn, (on) => { if (!on) renderer?.clear(); queueDanmakuPush() })
  watch(dmOpts, () => { renderer?.setOptions(dmOpts.value); queueDanmakuPush() }, { deep: true })
  watch(() => player.mpvActive, (active) => { bindRendererClock(); syncMpvBounds(); if (active) queueDanmakuPush(60) })
  watch(() => player.stage, (stage) => { onStageChange(stage) })
  watch(() => [player.playing, player.loading, player.videoResolving], () => { syncMpvBounds() })
  watch(() => player.current?.id, () => { resetExtras(); void initExtras() })
  // Multi-P playback gives a new id (`bvid#p...`). When current.cid changes (e.g. startBilibili resolves
  // cid after mount, or switchPage changed cid), refresh cid-dependent subtitle/state if needed.
  watch(() => player.current?.cid, (cid, prev) => { if (cid && cid !== prev && current.value?.source === 'bilibili' && activeCid.value && cid !== activeCid.value) { void initExtras() } })
  watch(() => library.biliNav?.loggedIn, () => { void initExtras() })
  if (videoRef.value && renderer) { renderer.attach(videoRef.value); renderer.start() }
  bindRendererClock()
  startFpsMeter()
  startMpvSync()
  window.addEventListener('resize', onWindowResize)
  watch(() => [player.mpvActive, player.stage, player.isVideo], () => { document.documentElement.classList.toggle('native-video-stage', player.mpvActive && player.stage === 'video' && player.isVideo) }, { immediate: true })
  watch(blockingOverlayOpen, (open) => { player.mpvSurfaceHidden = open; syncMpvBounds() })
  watch(() => [nav.commentsOpen, commentsFullscreenRail.value], () => { syncCommentsFullscreenRail(); syncMpvBounds(); requestAnimationFrame(syncMpvBounds) })
  watch(railPanelOpen, () => { wake(); syncMpvBounds(); requestAnimationFrame(syncMpvBounds) })
  if (current.value) void initExtras()
})
onBeforeUnmount(() => {
  // Flush the resume bookmark when the stage goes away so closing the window mid-video keeps the last position.
  if (player.isVideo && player.current && player.mpvActive) player.recordVideoProgress(player.positionMs, player.durationMs, true)
  window.removeEventListener('mousemove', wake); window.removeEventListener('keydown', onKey); window.removeEventListener('keydown', onStageEscapeCapture, true)
  window.removeEventListener('resize', onWindowResize)
  document.removeEventListener('fullscreenchange', onFullscreenChange)
  document.removeEventListener('webkitfullscreenchange', onFullscreenChange as EventListener)
  cancelScrub()
  window.clearTimeout(hideTimer); window.clearTimeout(gestureHudTimer); window.clearTimeout(lastTapTimer); cancelAnimationFrame(fpsRaf); window.clearInterval(statsTimer); window.clearInterval(mpvTimer); window.clearTimeout(dmPushTimer); window.clearTimeout(dmPushRetryTimer)
  ro?.disconnect()
  if (document.fullscreenElement === wrap.value) void document.exitFullscreen().catch(() => {})
  document.documentElement.classList.remove('native-video-stage')
  // Never leave the native child mapped above the main window's other pages after the stage is gone.
  void api.mpvSetBounds(0, 0, 0, 0, false).catch(() => {})
  vsWinOffResize?.(); vsWinOffResize = null
  renderer?.stop(); renderer = null
  if (player.videoEl === videoRef.value) player.attachVideo(null)
})

function onWindowResize() { syncMpvBounds(); requestAnimationFrame(() => { renderer?.resize(); syncMpvBounds() }); window.setTimeout(syncMpvBounds, 120); window.setTimeout(syncMpvBounds, 360) }
function onFullscreenChange() {
  // Layout of the stage changes after the fullscreen transition (and again once the window resizes): resync repeatedly.
  syncCommentsFullscreenRail()
  requestAnimationFrame(() => { renderer?.resize(); syncMpvBounds() })
  window.setTimeout(() => { renderer?.resize(); syncMpvBounds() }, 120)
  window.setTimeout(() => { renderer?.resize(); syncMpvBounds() }, 400)
}
function onStageChange(stage: string) {
  // Leaving the stage (Escape/back/route) must also restore the window from DOM fullscreen, otherwise the next visit is stuck in a hidden fullscreen layer.
  if (stage !== 'video') {
    cancelScrub()
    cancelPendingTap()
    if (document.fullscreenElement) void document.exitFullscreen().catch(() => {})
    snapshotShown.value = false; snapshotSrc.value = ''
  }
  syncMpvBounds()
}
function bindRendererClock() {
  if (!renderer) return
  if (player.mpvActive) { renderer.attach(null); renderer.setClock(mpvClock) }
  else { renderer.setClock(null); renderer.attach(videoRef.value) }
}

function resetExtras() {
  cancelScrub()
  heatThumbs.value = {}; heatThumbBusy.value = false
  progressVideoId = ''; progressMpvVideoId = ''

  stalledTicks.value = 0; nativeStalled.value = false
  extrasToken++
  detailDesc.value = ''; aid.value = 0; subtitles.value = []; subLoading.value = false; tags.value = []; relatedVideos.value = []; rcmdVideos.value = []; pageList.value = []; activeCid.value = 0; activeSub.value = ''; subLines.value = []; subText.value = ''; subOpen.value = false; viewPoints.value = []; favSelected.value = []; isFav.value = false; isLikedVideo.value = false; inLater.value = false; favOpen.value = false; closeOtherPopovers('none')
}
async function initExtras() {
  const c = current.value
  if (!c || c.source !== 'bilibili') return
  const token = extrasToken
  const isCurrent = () => token === extrasToken && bvidOf(current.value || c) === bvid && (current.value?.cid === activeCid.value || !activeCid.value)
  const bvid = bvidOf(c)
  // Bangumi PGC episodes have no regular archive page/tags/like/favorite APIs here. The episode
  // metadata and danmaku already come from BangumiView + player.startBilibili, so skip archive-only extras.
  if (Number(c.bangumiEpId || 0) > 0) {
    if (!isCurrent()) return
    detailDesc.value = ''
    pageList.value = []
    relatedVideos.value = []
    tags.value = []
    viewPoints.value = []
    subtitles.value = []
    activeCid.value = Number(c.cid || 0)
    void loadRcmd()
    return
  }
  // Popular/ranking/search cards often carry cid=null. player.startBilibili resolves item.cid during
  // playback, but initExtras fires from the current.id watcher before cid is filled. Previously the
  // `if (c.cid)` guard skipped the ENTIRE block, leaving aid=0 and never fetching desc, pages, related,
  // subtitles, like/fav/later state or tags — and 点赞/投币/收藏/稍后再看 returned silently on `!aid`.
  const cidHint = Number(c.cid || 0)
  if (!aid.value || pageList.value.length === 0) {
    const d = await api.biliView(bvid).catch(() => null)
    if (!isCurrent()) return
    if (d) {
      detailDesc.value = d.desc || ''
      aid.value = d.aid || 0
      const pages = d.pages?.length ? d.pages : []
      pageList.value = pages
      const playingCid = Number(current.value?.cid || cidHint || 0)
      activeCid.value = playingCid && pages.some(p => p.cid === playingCid) ? playingCid : (pages[0]?.cid || 0)
      if (aid.value) {
        api.biliRelated(bvid).then((l) => { if (isCurrent()) relatedVideos.value = l.slice(0, 16) }).catch(() => {})
        api.biliTags(bvid).then((t) => { if (isCurrent()) tags.value = t }).catch(() => {})
        api.biliArchiveFavorite(aid.value).then((f) => { if (isCurrent()) isFav.value = f }).catch(() => {})
        api.biliArchiveLike(aid.value).then((f) => { if (isCurrent()) isLikedVideo.value = f }).catch(() => {})
        api.biliIsInLater(aid.value).then((f) => { if (isCurrent()) inLater.value = f }).catch(() => {})
      }
      void loadRcmd()
      const cidForSub = activeCid.value || cidHint || Number(d.item?.cid || 0)
      // Chapters (view_points type=2) are per-cid. Fetch before subtitles so both requests share the
      // same extras token and stale responses after a video or P switch are discarded.
      if (cidForSub) {
        api.biliViewPoints(bvid, cidForSub, aid.value).then((pts) => { if (isCurrent()) viewPoints.value = pts }).catch(() => { if (isCurrent()) viewPoints.value = [] })
      } else { viewPoints.value = [] }
      const subs = cidForSub ? await api.biliSubtitles(bvid, cidForSub, aid.value).catch(() => []) : []
      if (!isCurrent()) return
      subtitles.value = subs
      activeSub.value = ''
      subLines.value = []
      subText.value = ''
      // Online captions are explicit opt-in. Bilibili often exposes a single machine-generated ai-zh
      // track with no punctuation and recognition errors; auto-selecting it made ordinary videos look
      // like they had broken subtitles and covered the picture. The top-bar 在线字幕 button lists and
      // enables the available tracks when the viewer asks for them.

    }
  }
}

function bvidOf(c: any): string {
  const nid = String(c?.nativeId || '')
  if (nid) return nid
  return String(c?.id || '').replace(/^bili:/, '').split('#')[0]
}
async function loadRcmd() {
  if (!isBili.value || rcmdLoading.value) return
  rcmdLoading.value = true
  try { rcmdVideos.value = (await api.biliRcmd(12)).slice(0, 12) } catch { rcmdVideos.value = [] } finally { rcmdLoading.value = false }
}
function switchPage(p: { cid: number; page: number; title: string; durationMs: number }) {
  closeOtherPopovers('none')
  const c = current.value; if (!c || c.source !== 'bilibili' || p.cid === activeCid.value) return
  const targetCid = p.cid
  // Strip any previous '#p...' suffix so switching P1 -> P2 -> P3 never nests '#p1' in the id.
  const baseId = String(c.id).split('#')[0]
  const baseTitle = String(c.title || '').replace(/\s*·\s*P\d+$/u, '')
  const it: any = { ...c, id: baseId + '#p' + p.page + '' + targetCid, cid: targetCid, durationMs: p.durationMs || c.durationMs, title: pageList.value.length > 1 ? baseTitle + ' · P' + p.page : baseTitle }
  activeCid.value = targetCid
  detailDesc.value = detailDesc.value || ''
  // Reload subtitles for the new P and clear old subtitle immediately so P1 captions never float on P2.
  subtitles.value = []; activeSub.value = ''; subLines.value = []; subText.value = ''
  viewPoints.value = []
  void player.playItem(it)
}
function closeOtherPopovers(except: 'quality' | 'rate' | 'dm' | 'sub' | 'desc' | 'coin' | 'fav' | 'chapters' | 'heat' | 'none' = 'none') {
  if (except !== 'chapters') chaptersOpen.value = false
  if (except !== 'heat') heatOpen.value = false
  if (except !== 'quality') qualityOpen.value = false
  if (except !== 'rate') rateOpen.value = false
  if (except !== 'dm') dmSettingsOpen.value = false
  if (except !== 'sub') subOpen.value = false
  if (except !== 'desc') descOpen.value = false
  if (except !== 'coin') coinOpen.value = false
  if (except !== 'fav') favOpen.value = false
}
async function toggleSubPanel() {
  const next = !subOpen.value; closeOtherPopovers('sub'); subOpen.value = next; wake()
  if (next && !subtitles.value.length && !subLoading.value) await refreshSubtitles()
}
async function refreshSubtitles() {
  const c = current.value; if (!c || c.source !== 'bilibili' || subLoading.value) return
  const b = bvidOf(c); const cid = activeCid.value || Number(c.cid || 0) || 0
  if (!b || !cid) return
  subLoading.value = true
  try {
    const token = extrasToken
    const fresh = await api.biliSubtitles(b, cid, aid.value || 0).catch(() => [])
    if (token !== extrasToken) return
    if (fresh.length) subtitles.value = fresh
    else if (subtitles.value.length) subtitles.value = []
  } finally { subLoading.value = false }
}
function toggleQuality() { const next = !qualityOpen.value; closeOtherPopovers('quality'); qualityOpen.value = next; wake() }
function toggleChapters() { if (!chapters.value.length) return; const next = !chaptersOpen.value; closeOtherPopovers('chapters'); chaptersOpen.value = next; wake() }
function toggleHeat() { if (!highlights.value.length && !heatPeaks.value.length) return; const next = !heatOpen.value; closeOtherPopovers('heat'); heatOpen.value = next; wake(); if (next) void loadHeatThumbs() }
async function jumpToTime(sec: number) {
  closeOtherPopovers('none')
  await player.seek(Math.round(Math.max(0, sec) * 1000))
  if (player.mpvActive) mpvClock.currentTime = player.positionMs / 1000
}
function showChapterHud(labelPrefix: string, content: string) { showGestureHud(labelPrefix + content.slice(0, 24), 'seek') }
async function jumpToChapter(index: number) {
  const ch = chapters.value[index]; if (!ch) return
  closeOtherPopovers('none')
  const target = Math.round(ch.fromSec * 1000)
  await player.seek(target)
  if (player.mpvActive) mpvClock.currentTime = player.positionMs / 1000
  showChapterHud('章节 · ', ch.content)
  wake()
}
function chapterNavAllowed(direction: 'previous' | 'next'): boolean {
  return scrubRatio.value === null && chapterNavigationTarget(chapters.value, player.positionMs, direction) !== null
}
/** Keyboard chapter navigation: [ replays the current chapter or goes back one, ] advances to the next chapter. */
async function navigateChapter(direction: 'previous' | 'next') {
  if (scrub) { cancelScrub(); lastMove = 0 }
  const target = chapterNavigationTarget(chapters.value, player.positionMs, direction)
  if (target === null) return
  const index = chapters.value.findIndex((ch) => Math.round(ch.fromSec * 1000) === target)
  if (player.mpvActive) mpvClock.currentTime = target / 1000
  await player.seek(target)
  if (index >= 0) showChapterHud(direction === 'next' ? '下一章 · ' : '章节 · ', chapters.value[index].content)
  wake()
}
function toggleRate() { const next = !rateOpen.value; closeOtherPopovers('rate'); rateOpen.value = next; wake() }
function toggleDmSettings() { const next = !dmSettingsOpen.value; closeOtherPopovers('dm'); dmSettingsOpen.value = next; wake() }
function toggleDesc() {
  const next = !descOpen.value; closeOtherPopovers('desc'); descOpen.value = next
  if (descOpen.value) { sideTab.value = 'related'; void loadRcmd() }
}
async function setMaxQn(v: number) {
  // One store-owned save/reconcile path. Do not write the cap twice: updateBiliQualityCap saves immediately and returns the normalized ceiling.
  const normalized = normalizeBiliQualityCap(v)
  const previousCap = player.biliMaxQn
  const currentQn = player.qualityQn
  try {
    // updateBiliQualityCap saves synchronously at entry before its first await; show the matching feedback immediately rather than after a long downgrade finishes.
    const updating = player.updateBiliQualityCap(normalized)
    const saved = player.biliMaxQn
    const feedback = qualityCapFeedback({ previousCap, nextCap: saved, currentQn, targetKnown: hasKnownQualityCapTarget(player.qualities, saved, currentQn), savedLabel: saved ? biliQualityCapLabel(saved) : '' })
    player.toast(feedback.text, feedback.kind)
    await updating
  } catch { /* Current-request errors are handled by setBilibiliQuality. */ }
}

async function changeDecodeMode(mode: string) {
  // Persist the choice and report the backend mpv actually selected; a saved preference alone is not proof of hardware decode.
  await player.setVideoDecodeMode(mode, { report: true })
}
async function changeVideoSync(mode: string) {
  const ok = await player.setVideoSyncMode(mode)
  if (!ok) return
  const labels: Record<string, string> = { 'audio': '音频为主', 'display-resample': '显示同步重采样', 'display-resample-desync': '显示同步（允许时钟漂移）' }
  player.toast('显示同步已设为「' + (labels[mode] ?? mode) + '」', 'success')
}
function openComments() {
  // The fullscreen comments drawer is teleported into this stage element, so close a non-modal rail
  // first to give the drawer room; playback and native subtitle track stay live behind it.
  closeOtherPopovers('none')
  const c = current.value; if (!c || c.source !== 'bilibili') return
  const bvid = bvidOf(c)
  const knownAid = aid.value || Number((c as any).aid || 0) || 0
  // Always send the bvid: the drawer can then resolve aid itself even if the video detail request has not finished yet (or failed).
  window.dispatchEvent(new CustomEvent('wplayer:comments', { detail: { target: 'open', provider: 'bilibili', id: 0, aid: knownAid, bvid, title: c.title, subtitle: c.subtitle } }))
}
async function likeVideo() { if (!requireBiliAid('点赞')) return; closeOtherPopovers('none');  try { const next = !isLikedVideo.value; await api.biliArchiveLikeSet(aid.value, next); isLikedVideo.value = next; player.toast(next ? '已点赞' : '已取消点赞', 'success') } catch (e) { player.toast((e as Error).message || '点赞失败', 'error') } }
async function toggleLater() { if (!requireBiliAid('使用稍后再看')) return; closeOtherPopovers('none'); if (laterBusy.value) return; laterBusy.value = true; try { const next = !inLater.value; await api.biliWatchLaterToggle(aid.value, !next); inLater.value = next; player.toast(next ? '已加入稍后再看' : '已从稍后再看移除', 'success') } catch (e) { player.toast((e as Error).message || '操作失败', 'error') } finally { laterBusy.value = false } }
function requireBiliAid(action: string): boolean {
  if (!isBili.value) return false
  if (!aid.value) { player.toast('正在获取视频信息，请稍候再' + action, 'info'); void initExtras(); return false }
  if (!library.biliNav?.loggedIn) { player.toast('登录哔哩哔哩后才能' + action, 'info'); return false }
  return true
}
function openCoin() { if (!requireBiliAid('投币')) return; const next = !coinOpen.value; closeOtherPopovers('coin'); coinOpen.value = next }
async function coinVideo(multiply: number) {
  if (!isBili.value || !aid.value || coinBusy.value) return
  if (!library.biliNav?.loggedIn) { player.toast('登录哔哩哔哩后才能投币', 'info'); return }
  coinBusy.value = true
  try { await api.biliCoin(aid.value, multiply, false); player.toast('已投 ' + multiply + ' 枚硬币，感谢支持 UP 主', 'success'); coinOpen.value = false } catch (e) { player.toast((e as Error).message || '投币失败，可能硬币不足或已投过币', 'error') } finally { coinBusy.value = false }
}
async function openFav() {
  if (!requireBiliAid('收藏视频')) return
  const mid = library.biliNav?.mid || 0
  const next = !favOpen.value; closeOtherPopovers('fav'); favOpen.value = next
  if (!favOpen.value) return
  try {
    favFolders.value = await api.biliFavoriteFolders(mid, 2)
    favSelected.value = []
    const folderList = [...favFolders.value]
    const token = extrasToken
    const aidSnap = aid.value
    // Populate real per-folder membership asynchronously; selected state is computed, never guessed.
    const results = await Promise.allSettled(folderList.map(f => api.biliFolderHasArchive(mid, f.id, aidSnap)))
    if (token !== extrasToken || aid.value !== aidSnap || !favOpen.value) return
    const selected: number[] = []
    results.forEach((r, i) => { if (r.status === 'fulfilled' && r.value) selected.push(folderList[i].id) })
    favSelected.value = selected
  } catch (e) { player.toast((e as Error).message, 'error') }
}
async function dealFav(folderId: number) { try { const add = !favSelected.value.includes(folderId); await api.biliFavoriteDeal(aid.value, add, [folderId]); favSelected.value = add ? [...favSelected.value, folderId] : favSelected.value.filter((x) => x !== folderId); isFav.value = favSelected.value.length > 0; player.toast(add ? '已收藏到「' + (favFolders.value.find((f) => f.id === folderId)?.title ?? '') + '」' : '已取消收藏', 'success') } catch (e) { player.toast((e as Error).message, 'error') } }
function playRelated(v: any) { void player.playItem(v) }
function shareVideo() { const c = current.value; if (!c) return; const url = c.webUrl ?? ''; if (url) { navigator.clipboard?.writeText(url).catch(() => {}); player.toast('已复制视频链接', 'success') } }

// ── Native libmpv surface sync ─────────────────────────────────────────
/** CSS-pixel rectangle of the native video surface. Always the full stage: the translucent top/bottom
 *  bars and every control popover float above the picture, so opening or closing any of them never
 *  changes the native bounds or the picture's aspect ratio. */
function measureVideoRegion(): { x: number; y: number; w: number; h: number; topInset: number; bottomInset: number; stageLeft: number; stageTop: number; stageW: number; stageH: number } | null {
  const el = wrap.value
  if (!el) return null
  const r = el.getBoundingClientRect()
  railTop.value = Math.round(r.top + 62)
  return measureStageRegion(r)
}
function syncMpvBounds() {
  if (!player.mpvActive) {
    snapshotShown.value = false; snapshotSrc.value = ''
    if (mpvWasActive) { mpvWasActive = false; void api.mpvSetBounds(0, 0, 0, 0, false).catch(() => {}) }
    return
  }
  mpvWasActive = true
  const geo = measureVideoRegion()
  if (!geo) { void api.mpvSetBounds(0, 0, 0, 0, false).catch(() => {}); return }
  const dpr = window.devicePixelRatio || 1
  const wanted = mpvNativeWanted.value
  const ci = { top: Math.round(geo.topInset), bottom: Math.round(geo.bottomInset), height: Math.max(40, Math.round(geo.stageH - geo.topInset - geo.bottomInset)) }
  if (canvasInsets.value.top !== ci.top || canvasInsets.value.bottom !== ci.bottom || canvasInsets.value.height !== ci.height) canvasInsets.value = ci
  // Freeze frame region relative to the stage element for CSS placement.
  snapshotBox.value = { left: geo.x - geo.stageLeft, top: geo.y - geo.stageTop, width: geo.w, height: geo.h }
  if (wanted) {
    snapshotShown.value = false; snapshotSrc.value = ''
    const b = nativeBoundsForStage({ left: geo.x, top: geo.y, width: geo.w, height: geo.h }, dpr)
    void api.mpvSetBounds(b.x, b.y, b.w, b.h, true).catch(() => {})
  } else {
    // Hide the native child immediately (it would cover DOM popovers/controls), then show a freeze-frame of the current picture instead of a black hole.
    void api.mpvSetBounds(0, 0, 0, 0, false).catch(() => {})
    // Keep a frame that has already been captured: the sync interval calls this every tick,
    // and clearing it here made the freeze-frame flash out before it could ever be painted.
    if (player.stage === 'video') { if (!snapshotShown.value) requestSnapshot() }
    else { snapshotShown.value = false; snapshotSrc.value = '' }
  }
}
function requestSnapshot() {
  const fn = (api as any).mpvSnapshot as undefined | (() => Promise<string>)
  if (!fn || !player.mpvActive || snapshotShown.value || Date.now() < snapshotNextAt) return
  if (snapshotBusy) { snapshotAgain = true; return }
  snapshotBusy = true
  fn.call(api).then((src) => {
    if (!src || !player.mpvActive) return
    snapshotSrc.value = src
    snapshotFailures = 0
    snapshotNextAt = 0
    // Only display the freeze frame if the native surface is still not wanted (popover still open / paused).
    if (!mpvNativeWanted.value && player.mpvActive && player.stage === 'video') snapshotShown.value = true
  }).catch((e) => {
    // Adapter missing or screenshot failed: surface stays hidden under the popover; log once to avoid noise.
    snapshotFailures++
    snapshotNextAt = Date.now() + 1500
    if (!ipcWarned) { ipcWarned = true; console.warn('[video-stage] 无法截取当前画面作为弹层背景：' + ((e as Error)?.message || e)) }
  }).finally(() => {
    snapshotBusy = false
    if (snapshotAgain) { snapshotAgain = false; window.setTimeout(requestSnapshot, 80) }
  })
}
function startMpvSync() {
  window.clearInterval(mpvTimer)
  mpvTimer = window.setInterval(async () => {
    // Always report bounds: when the stage is hidden or another page is shown the native surface is hidden too.
    syncMpvBounds()
    if (!player.mpvActive || player.stage !== 'video') return
    try {
      const st = await api.mpvState()
      if (!st.active) { mpvLastLoadSeq = -1; stalledTicks.value = 0; nativeStalled.value = false; return }
      const seq = Number((st as any).loadSeq ?? 0)
      // mpv (re)loaded a file (first play, quality switch, page switch): previous external subtitle tracks were discarded, re-attach danmaku.
      if (seq !== mpvLastLoadSeq) {
        mpvLastLoadSeq = seq
        if (seq > 0) {
          queueDanmakuPush(0)
          // queueDanmakuPush(0) above rebuilds the combined ASS with both danmaku and any selected Bilibili captions,
          // so a quality/page reload restores captions without competing for mpv's single subtitle selection.
        }
        historyVideoId = ''; historyVideoPos = -1; historyVideoSeq = 0
      }
      player.mpvHwdec = st.hwdec; player.mpvVo = st.vo; player.mpvSubtitle = st.subtitle
      if (st.durationMs > 0) player.durationMs = st.durationMs
      if (st.positionMs > 0 || st.ended) {
        // Do not flash 0:00 during the brief pre-seek window of a local auto-resumed video.
        const g = player._videoResumeGuard
        const pendingResumeSeek = !!g && g.id === player.current?.id && Date.now() < g.until && st.positionMs < g.targetMs - 5000 && !st.ended
        // A held scrub previews locally; only real native playback may move the store/bookmarks until pointerup commits.
        if (!pendingResumeSeek && scrubRatio.value === null) player.positionMs = st.positionMs
      }
      stats.value = { fps: Math.round(st.fps), dropped: st.droppedFrames, voDropped: Number(st.voDroppedFrames ?? 0), displaySync: !!st.displaySyncActive, displayFps: Number(st.displayFps ?? 0) || 0, width: st.videoW, height: st.videoH }
      // Native video resume bookmark: a fresh mpv load (new sequence) starts a new tracking session; force a flush at pause/end, otherwise throttle to >=5 s wall time and >=1.5 s movement.
      const progressSeq = Number(st.loadSeq || 0)
      if (player.mpvActive && player.current && progressSeq > 0 && st.videoW > 0 && st.durationMs > 0) {
        const curId = player.current.id
        if (progressMpvVideoId !== curId + '|' + progressSeq) {
          progressMpvVideoId = curId + '|' + progressSeq
          const saved = player.videoProgress[curId]
          // Start the throttle baseline from the saved bookmark when resuming so the first throttled write measures real movement; refresh the timestamp when this load actually begins advancing.
          player._videoProgressLastPos = saved ? saved.positionMs : 0
          player._videoProgressItemId = saved ? curId : ''
          player._videoProgressSavedAt = 0
        }
        if (st.ended) player.clearVideoProgress(curId)
        else {
          // Force a write at native pause/end; during playback the >=5 s wall / >=1.5 s movement throttle applies.
          const forceNow = st.paused || st.positionMs < 1
          if (forceNow ? player.shouldSaveVideoProgress(st.positionMs, st.durationMs, true) : (player.shouldSaveVideoProgress(st.positionMs, st.durationMs, false) || (player._videoProgressSavedAt === 0 && Math.abs(st.positionMs - player._videoProgressLastPos) >= 1500))) {
            player.recordVideoProgress(st.positionMs, st.durationMs, true)
          }
        }
      }
      // Clock for every other overlay driven by playback time (lyrics/subtitle text).
      mpvClock.paused = st.paused; mpvClock.ended = st.ended
      if (scrubRatio.value === null) { mpvClock.currentTime = st.positionMs / 1000; updateSub() }
      // Native libmpv does not fire the DOM <video> ended event. Keep the UI in sync and advance
      // the queue once per natural EOF, exactly like the built-in player path.
      if (st.ended) {
        if (!mpvEndedHandled) { mpvEndedHandled = true; const endedId = player.current?.id || ''; player.playing = false; player.engineState = 'ended'; player.onEnded(); void maybeAutoPlayRecommendation(endedId, seq) }
      } else mpvEndedHandled = false
      // Track a genuinely empty native surface over consecutive polls (~3s). A working video can
      // briefly report 0 frames while seeking/buffering, so require a few stable polls and reset
      // immediately once dimensions arrive or the file is loading.
      if (player.stage === 'video' && !st.videoW && !st.ended && !player.loading && !player.videoResolving && st.active) {
        stalledTicks.value += 1
        if (stalledTicks.value >= 15) nativeStalled.value = true
      } else if (st.videoW > 0 || st.ended || player.loading || player.videoResolving) { stalledTicks.value = 0; nativeStalled.value = false }
      // Native engine is the single source of truth for local-video history. The renderer only asks
      // the host to sample it once frames are visible and the clock is advancing (or playback ended).
      // The host independently rechecks real mpv frames/duration/progress and one entry per load.
      const localVideo = current.value?.source === 'local' && current.value.kind === 'video'
      const mayHavePlayed = localVideo && seq > 0 && st.videoW > 0 && st.durationMs > 0 && st.positionMs > 0 && ((!st.paused && !st.ended) || st.ended)
      if (mayHavePlayed && current.value && (historyVideoId !== current.value.id || historyVideoSeq !== seq || historyVideoPos !== st.positionMs)) {
        const id = current.value.id
        if (historyVideoId !== id || historyVideoSeq !== seq) { historyVideoId = id; historyVideoPos = -1; historyVideoSeq = seq }
        historyVideoPos = st.positionMs
        void api.historyNoteVideo(id, seq).then((written) => { if (written) player.syncPlaybackHistory() }).catch(() => {})
      } else if (!localVideo || seq !== historyVideoSeq) { historyVideoPos = -1 }
      player.loading = false
      // Recovery from a native EOF seek: only mark playing again after mpv actually left EOF
      // and its clock is advancing. A single stale poll must not flip a paused picture to playing.
      if (!st.ended && st.active && st.paused === false && mpvLastPos > 0 && st.positionMs > mpvLastPos && player.engineState !== 'playing') {
        player.engineState = 'playing'; player.playing = true
      }
      mpvLastPos = st.positionMs
    } catch { /* engine stopping */ }
  }, 200)
}
let mpvEndedHandled = false
async function toggleMpvSubs() {
  const on = readSubVisible(localStorage.getItem('wplayer.subVisible'))
  localStorage.setItem('wplayer.subVisible', on ? '0' : '1')
  await api.mpvSetSubVisibility(!on).catch(() => {})
  player.toast(!on ? '已开启内封/外挂字幕' : '已关闭字幕', 'info')
}
async function cycleMpvSubtitle() {
  const st = await api.mpvState().catch(() => null)
  const tracks = (st?.tracks ?? []).filter((x) => x.kind === 'sub' && !x.title.startsWith('WPlayer 弹幕') && x.title !== 'WPlayer 字幕')
  if (!tracks.length) { player.toast('未检测到字幕轨', 'info'); return }
  const cur = tracks.findIndex((x) => x.selected)
  const next = tracks[(cur + 1) % tracks.length]
  await api.mpvSetOption('sid', String(next.id)).catch(() => {})
  player.toast('字幕轨：' + (next.title || next.lang || ('#' + next.id)), 'success')
}
async function cycleMpvAudio() {
  const st = await api.mpvState().catch(() => null)
  const tracks = (st?.tracks ?? []).filter((x) => x.kind === 'audio')
  if (tracks.length < 2) { player.toast('该视频只有一条音轨', 'info'); return }
  const cur = tracks.findIndex((x) => x.selected)
  const next = tracks[(cur + 1) % tracks.length]
  await api.mpvSetOption('aid', String(next.id)).catch(() => {})
  player.toast('音轨：' + (next.title || next.lang || ('#' + next.id)), 'success')
}

// ── Danmaku → ASS script for libass (rendered above the native mpv surface) ──
// A transient failure (for example sub-add racing the previous loadfile/quality switch) used to leave
// the old ASS track attached with no further retry until another option changed. Track retries per push
// so a failed push is re-sent a few times with growing delay while it is still the newest request.
let dmPushRetryTimer = 0
let dmPushRetryCount = 0
function queueDanmakuPush(delay = 140) {
  window.clearTimeout(dmPushTimer)
  window.clearTimeout(dmPushRetryTimer)
  dmPushRetryCount = 0
  dmPushTimer = window.setTimeout(() => { void pushDanmakuToMpv() }, delay)
}
/** Debounce + coalesce pushes; seq drops stale completions so the newest script always wins. */
async function pushDanmakuToMpv() {
  if (!player.mpvActive || player.stage !== 'video') return
  const seq = ++dmPushSeq
  const on = player.danmakuOn
  const list = on ? (player.danmaku as Danmaku[]) : []
  const aspect = stats.value.width > 0 && stats.value.height > 0 ? stats.value.width / stats.value.height : 0
  // mpv only draws one selected subtitle track: online captions (when chosen) are merged into the same generated
  // ASS as the danmaku so neither suppresses the other, and toggling danmaku does not hide active captions.
  const captions = activeSub.value ? subLines.value : []
  const ass = buildDanmakuAndCaptionsAss(list, dmOpts.value, captions, aspect)
  try {
    if (seq !== dmPushSeq) return
    await api.mpvLoadDanmaku(ass, seq)
  } catch (e) {
    if (seq !== dmPushSeq) return
    if (!ipcWarned) { ipcWarned = true; console.warn('[video-stage] 弹幕加载失败：' + ((e as Error)?.message || e)) }
    if (shouldRetryDanmakuPush(true, dmPushRetryCount + 1)) {
      dmPushRetryCount += 1
      window.clearTimeout(dmPushRetryTimer)
      dmPushRetryTimer = window.setTimeout(() => { if (player.mpvActive && player.stage === 'video') void pushDanmakuToMpv() }, danmakuPushRetryDelay(dmPushRetryCount) ?? 300)
    }
  }
}
function startFpsMeter() {
  lastFrameAt = performance.now(); fpsWindowStart = lastFrameAt; frames = 0
  const loop = (now: number) => {
    fpsRaf = requestAnimationFrame(loop)
    frames++
    if (now - fpsWindowStart >= 1000) {
      const fps = Math.round((frames * 1000) / (now - fpsWindowStart))
      if (player.mpvActive) { frames = 0; fpsWindowStart = now; return }
      const v = videoRef.value
      const q = (v as any)?.getVideoPlaybackQuality?.()
      stats.value = { fps, dropped: q?.droppedVideoFrames ?? 0, voDropped: 0, displaySync: false, displayFps: 0, width: v?.videoWidth ?? 0, height: v?.videoHeight ?? 0 }
      frames = 0; fpsWindowStart = now
    }
  }
  fpsRaf = requestAnimationFrame(loop)
}

// ── Media element events ───────────────────────────────────────────────
function onTime() {
  if (scrubRatio.value !== null) return
  const el = videoRef.value; if (!el) return
  player.positionMs = Math.round(el.currentTime * 1000)
  if (Number.isFinite(el.duration) && el.duration > 0) player.durationMs = Math.round(el.duration * 1000)
  else player.durationMs = Math.max(player.durationMs, player.positionMs)
  player.playing = !el.paused && !el.ended
  if (el.ended) player.clearVideoProgress(current.value?.id || '')
  else if (player.durationMs > 0 && player.positionMs > 0 && player.current && !player.mpvActive) {
    if (progressVideoId !== player.current.id) { progressVideoId = player.current.id; player._videoProgressSavedAt = 0; player._videoProgressItemId = ''; player._videoProgressLastPos = 0 }
    if (player.shouldSaveVideoProgress(player.positionMs, player.durationMs, el.paused)) player.recordVideoProgress(player.positionMs, player.durationMs, true)
  }
  updateSub()
}
function onMeta() {
  const el = videoRef.value; if (!el) return
  if (Number.isFinite(el.duration) && el.duration > 0) { player.durationMs = Math.round(el.duration * 1000); const c = player.current; if (c?.source === 'local' && isTauriSafe()) void api.setVideoDuration(c.id, player.durationMs).catch(() => {}) }
  player.loading = false
  stats.value.width = el.videoWidth; stats.value.height = el.videoHeight
  requestAnimationFrame(() => { renderer?.resize(); syncMpvBounds() })
}
function isTauriSafe() { return '__TAURI_INTERNALS__' in window }
function onPlay() { player.playing = true; player.engineState = 'playing'; player.loading = false }
function onPause() { if (player.engineState !== 'ended') { player.playing = false; if (!player.isVideo || player.mpvActive) player.engineState = 'paused'; if (player.isVideo && player.current) player.recordVideoProgress(player.positionMs, player.durationMs, true) } }
function onWaiting() { player.loading = true }
function onPlaying() { player.loading = false; player.playing = true; player.engineState = 'playing' }
function onEnded() { player.playing = false; player.engineState = 'ended'; if (player.current && player.isVideo) player.clearVideoProgress(player.current.id); player.onEnded() }
function onError() { if (videoRef.value?.getAttribute('src')) { player.loading = false; player.toast('视频加载失败，可能是画质、版权或网络限制', 'error') } }
function onRateChange() { if (videoRef.value) rate.value = videoRef.value.playbackRate }

function updateSub() {
  // During native mpv playback libass draws the online captions through the `WPlayer 字幕` ASS track. A DOM caption
  // would be hidden behind the native child window and would duplicate the burned native caption in screenshots.
  if (player.mpvActive) { if (subText.value) subText.value = ''; return }
  // Do not float an old timed caption over a blank failed native surface; it returns once frames load.
  if (nativeStalled.value) { if (subText.value) subText.value = ''; return }
  if (!subLines.value.length) { if (subText.value) subText.value = ''; return }
  const t = scrubRatio.value !== null ? Math.round(scrubRatio.value * (player.durationMs || 0)) : player.positionMs
  let txt = ''
  for (const l of subLines.value) { if (l.startMs <= t && (l.endMs == null || t <= l.endMs)) txt = l.text }
  if (txt !== subText.value) subText.value = txt
}
async function selectSub(url: string, token = extrasToken) {
  activeSub.value = url
  if (!url) { subLines.value = []; subText.value = ''; if (player.mpvActive) queueDanmakuPush(0); return }
  let lyr = await api.biliSubtitle(url).catch(() => null)
  // Bilibili subtitle URLs are signed and can expire while the video stage stays open. Refresh the
  // per-cid subtitle list once and retry with the newly signed URL before giving up.
  if (!lyr?.lines?.length) {
    const b = bvidOf(current.value || {}); const cid = activeCid.value || Number(current.value?.cid || 0) || 0
    if (b && cid) {
      const fresh = await api.biliSubtitles(b, cid, aid.value || 0).catch(() => [])
      if (token !== extrasToken || activeSub.value !== url) return
      if (fresh.length) subtitles.value = fresh
      const retryUrl = fresh.find((s) => s.lan === subtitles.value.find((x) => x.url === url)?.lan)?.url || fresh[0]?.url || ''
      if (retryUrl) {
        if (retryUrl !== url) activeSub.value = retryUrl
        lyr = await api.biliSubtitle(retryUrl).catch(() => null)
        if (token !== extrasToken) return
      }
    }
  }
  // Stale subtitle responses must not overwrite a different page/language or a newly opened video.
  if (token !== extrasToken || !activeSub.value) return
  subLines.value = lyr?.lines ?? []
  subText.value = ''
  if (!subLines.value.length) { player.toast('在线字幕暂时无法载入，请刷新或切换其他字幕', 'info'); if (player.mpvActive) queueDanmakuPush(0); return }
  // Native mpv only shows one selected subtitle track; captions are merged into the generated danmaku ASS and
  // rebuilt whenever the chosen caption changes (also when it is switched off).
  if (player.mpvActive) queueDanmakuPush(0)
}
async function cycleOnlineSubtitle() {
  if (!subtitles.value.length) return
  if (!activeSub.value) { void selectSub(subtitles.value[0].url); return }
  const idx = subtitles.value.findIndex(s => s.url === activeSub.value)
  if (idx >= 0 && idx + 1 < subtitles.value.length) void selectSub(subtitles.value[idx + 1].url)
  else { void selectSub(''); player.toast('在线字幕已关闭（再次点击可开启）', 'info') }
}


// ── Pointer / touch gestures on the video picture ─────────────────────
function showGestureHud(text: string, kind: 'seek' | 'volume') {
  gestureHud.value = { text, kind }
  window.clearTimeout(gestureHudTimer)
  gestureHudTimer = window.setTimeout(() => { gestureHud.value = null }, 900)
}
function gestureStart(e: PointerEvent) {
  // A swipe/tap belongs to the pointer that started it. A second mouse button or touch must not replace that owner.
  if (gesture) return
  if (e.pointerType === 'mouse' && e.button !== 0) return
  // Ignore gestures starting on controls/popovers; only the picture surface handles them.
  if ((e.target as HTMLElement)?.closest?.('button, input, select, a, .vs-bottom, .vs-top, .vs-info, .pop-panel, .vs-chapters, .vs-heat-panel, .vs-pages, .vs-related, .vs-subtitle, .vs-gesture-hud')) return
  if (overlayOpen.value) return
  if (!backdropDismissAllowed(stageOpenedAt, performance.now())) return
  const box = wrap.value?.getBoundingClientRect(); if (!box) return
  const ratioX = Math.max(0, Math.min(1, (e.clientX - box.left) / Math.max(1, box.width)))
  gesture = { pointerId: e.pointerId, x: e.clientX, y: e.clientY, time: Date.now(), baseMs: player.positionMs, baseVol: player.volume, kind: 'none', applied: false, zone: gestureZone(ratioX) }
  try { (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId) } catch { /* best effort */ }
  window.clearTimeout(lastTapTimer)
  // A finished gesture's 900 ms summary timer must not erase the live preview of this new gesture.
  window.clearTimeout(gestureHudTimer); gestureHudTimer = 0; gestureHud.value = null
}
function onStagePointerMove(e: PointerEvent) { wake(); gestureMove(e) }
function gestureMove(e: PointerEvent) {
  if (!gesture || e.pointerId !== gesture.pointerId) return
  const dx = e.clientX - gesture.x, dy = e.clientY - gesture.y
  const adx = Math.abs(dx), ady = Math.abs(dy)
  if (gesture.kind === 'none') {
    if (Math.max(adx, ady) < 18) return
    gesture.kind = adx >= ady ? 'seek' : 'volume'
    gesture.applied = true
  }
  if (gesture.kind === 'seek') {
    const secs = swipeSeekSeconds(dx)
    if (!secs) { gestureHud.value = null; return }
    const target = previewSeekMs(gesture.baseMs, dx, player.durationMs || 0)
    gestureHud.value = { text: (secs > 0 ? '+' : '') + secs + 's  ' + fmt(target), kind: 'seek' }
  } else if (gesture.kind === 'volume') {
    const box = wrap.value?.getBoundingClientRect(); if (!box) return
    const delta = swipeVolumeDelta(dy, box.height)
    const next = Math.max(0, Math.min(1, Math.round((gesture.baseVol + delta) * 100) / 100))
    void player.setVolume(next)
    gestureHud.value = { text: '音量 ' + Math.round(next * 100) + '%', kind: 'volume' }
  }
}
async function gestureEnd(e: PointerEvent) {
  if (!gesture || e.pointerId !== gesture.pointerId) return
  const g = gesture; gesture = null
  const dx = e.clientX - g.x, dy = e.clientY - g.y
  const moved = g.kind !== 'none'
  if (moved) {
    if (g.kind === 'seek') {
      const secs = swipeSeekSeconds(dx)
      if (secs) { const target = previewSeekMs(g.baseMs, dx, player.durationMs || 0); await player.seek(target); showGestureHud(formatSeekHud(secs) + ' · ' + fmt(player.positionMs), 'seek') }
    } else if (g.kind === 'volume') { showGestureHud('音量 ' + Math.round(player.volume * 100) + '%', 'volume') }
    return
  }
  // A tap without movement: detect double-tap on left/right third for ±10s; single tap keeps play/pause.
  if (g.applied) return
  const now = Date.now()
  if (now - lastTapAt < 320 && Math.abs(e.clientX - lastTapX) < 60) {
    window.clearTimeout(lastTapTimer); lastTapAt = 0
    const secs = doubleTapSeekSeconds(g.zone)
    if (secs) { const target = Math.max(0, Math.min(player.durationMs || 0, player.positionMs + secs * 1000)); await player.seek(target); showGestureHud(formatSeekHud(secs), 'seek') }
    else void toggleFullscreen()
    return
  }
  lastTapAt = now; lastTapX = e.clientX
  const owner = current.value?.id ?? ''
  window.clearTimeout(lastTapTimer)
  lastTapTimer = window.setTimeout(() => {
    lastTapTimer = 0
    if (!owner || player.stage !== 'video' || !player.isVideo || player.current?.id !== owner) return
    togglePlay()
  }, 250)
}
function gestureCancel(e: PointerEvent) {
  if (!gesture || e.pointerId !== gesture.pointerId) return
  gesture = null
  // A cancelled swipe preview was never committed; remove it immediately (including any pending hide timer).
  window.clearTimeout(gestureHudTimer); gestureHudTimer = 0; gestureHud.value = null
}

// ── Controls ───────────────────────────────────────────────────────────
function togglePlay() { const el = videoRef.value; if (!el) return; if (player.mpvActive) { void player.toggle(); return } if (el.paused) void el.play().catch(() => {}); else el.pause() }
async function seekBy(delta: number) {
  const el = videoRef.value
  // delta is in seconds (buttons and arrow keys pass ±5); the player/mpv seek API takes milliseconds.
  if (player.mpvActive) { const target = Math.max(0, Math.min(player.durationMs || 0, player.positionMs + delta * 1000)); await player.seek(target); mpvClock.currentTime = player.positionMs / 1000; return }
  if (!el) return
  el.currentTime = Math.max(0, Math.min(el.duration || 0, el.currentTime + delta)); player.positionMs = Math.round(el.currentTime * 1000)
}
// ── Timeline press-drag-release scrubbing ──────────────────────────────
function keepControlsDuringScrub() { window.clearTimeout(hideTimer); hideTimer = 0; controlsVisible.value = true }
function applyScrubPreview(ratio: number) {
  if (!scrub) return
  scrub.ratio = ratio
  scrubRatio.value = ratio
  // Keep the danmaku/subtitle clock matched to the preview without sending a native seek for every pointer move.
  if (player.mpvActive) { mpvClock.currentTime = (ratio * (player.durationMs || 0)) / 1000; updateSub() }
  keepControlsDuringScrub()
}
function startScrub(e: PointerEvent) {
  // Only a primary left-button press or touch may seek. Right/middle presses and a second pointer must not steal an active drag.
  if (e.button !== 0 || scrub) return
  const bar = e.currentTarget as HTMLElement
  const ratio = scrubRatioAt(e.clientX, bar.getBoundingClientRect())
  if (ratio === null || scrubMsAt(ratio, player.durationMs || 0) === null) return
  e.preventDefault()
  // Chapter ticks are drawn over the bar. A press on a tick without horizontal movement still jumps to that chapter on release; pressing it and dragging scrubs like anywhere else on the bar.
  const tick = (e.target as HTMLElement | null)?.closest?.('.vs-chapter-seg') as HTMLElement | null
  const chapterIndex = tick && bar.contains(tick) ? Number(tick.dataset.chapterIndex ?? -1) : -1
  scrub = { pointerId: e.pointerId, ratio, chapterIndex: Number.isInteger(chapterIndex) && chapterIndex >= 0 ? chapterIndex : null, startX: e.clientX, dragged: false }
  try { bar.setPointerCapture(e.pointerId) } catch { /* capture is best-effort; pointerup on the bar still commits */ }
  try { bar.focus({ preventScroll: true }) } catch { /* focus is optional */ }
  applyScrubPreview(ratio)
}
function onScrubMove(e: PointerEvent) {
  if (!scrub || e.pointerId !== scrub.pointerId) return
  const bar = progressRef.value
  if (!bar) return
  const ratio = scrubRatioAt(e.clientX, bar.getBoundingClientRect())
  if (ratio === null) return
  e.preventDefault()
  if (Math.abs(e.clientX - scrub.startX) >= 4) scrub.dragged = true
  applyScrubPreview(ratio)
}
async function onScrubUp(e: PointerEvent) {
  if (!scrub || e.pointerId !== scrub.pointerId) return
  if (scrub.chapterIndex !== null && !scrub.dragged && Math.abs(e.clientX - scrub.startX) < 4) {
    const chapter = scrub.chapterIndex
    scrub = null; scrubRatio.value = null; lastMove = 0
    void jumpToChapter(chapter)
    return
  }
  const bar = progressRef.value || (e.currentTarget as HTMLElement)
  const ratio = scrubRatioAt(e.clientX, bar.getBoundingClientRect())
  if (ratio !== null) scrub.ratio = ratio
  const target = scrubMsAt(scrub.ratio, player.durationMs || 0)
  scrub = null
  if (target === null) { scrubRatio.value = null; lastMove = 0; wake(); return }
  if (player.mpvActive) mpvClock.currentTime = target / 1000
  // player.seek assigns the store position synchronously before its first native await, so drop the local preview now.
  const pending = player.seek(target)
  scrubRatio.value = null
  lastMove = 0
  wake()
  await pending.catch(() => {})
}
/** Drop a held preview without seeking. The store position was never changed, so playback resumes from the true native/DOM position. */
function cancelScrub() {
  if (!scrub) return false
  const id = scrub.pointerId
  scrub = null
  scrubRatio.value = null
  try { progressRef.value?.releasePointerCapture?.(id) } catch { /* already released */ }
  if (player.mpvActive) { mpvClock.currentTime = player.positionMs / 1000; updateSub() }
  return true
}
function onScrubCancel(e: PointerEvent) {
  if (!scrub || e.pointerId !== scrub.pointerId) return
  cancelScrub()
  lastMove = 0
  wake()
}
function onVideoProgressKey(e: KeyboardEvent) {
  const target = videoProgressKeyTarget(e.key, player.positionMs, player.durationMs || 0, e.shiftKey)
  if (target !== null && scrub) { cancelScrub(); lastMove = 0 }
  if (target === null) return
  e.preventDefault()
  void seekToMs(target)
}
async function seekToMs(targetMs: number) {
  if (player.mpvActive) { mpvClock.currentTime = targetMs / 1000 }
  await player.seek(targetMs)
  wake()
}
async function toggleFullscreen() {
  const el = wrap.value; if (!el) return
  try {
    if (document.fullscreenElement) await document.exitFullscreen()
    else await el.requestFullscreen()
  } catch (e) { player.toast('当前环境不支持全屏：' + ((e as Error)?.message || ''), 'info') }
  onFullscreenChange()
}
async function togglePip() { const el = videoRef.value; if (!el) return; if (player.mpvActive) { player.toast('原生硬解模式暂不支持画中画', 'info'); return } try { if (document.pictureInPictureElement) await document.exitPictureInPicture(); else await el.requestPictureInPicture() } catch { player.toast('当前环境不支持画中画', 'info') } }
function wake() { if (scrubRatio.value !== null) { keepControlsDuringScrub(); return } const now = Date.now(); if (now - lastMove < 80) return; lastMove = now; controlsVisible.value = true; window.clearTimeout(hideTimer); hideTimer = window.setTimeout(() => { if (player.playing && !qualityOpen.value && !dmSettingsOpen.value && !rateOpen.value && !subOpen.value && !favOpen.value && !coinOpen.value && !descOpen.value && !chaptersOpen.value && !heatOpen.value) controlsVisible.value = false }, 2800) }
// Capture Escape before App.vue's global window handler can collapse the stage as well. A plain Escape
// first dismisses only the open in-stage popover; without one it is left for App.vue to close higher
// overlays or leave the stage. Text entry keeps Escape to blur itself, and upper overlays keep priority.
function onStageEscapeCapture(e: KeyboardEvent) {
  if (player.stage !== 'video' || !player.isVideo) return
  const upperOverlay = !!(nav.commentsOpen || nav.loginOpen || nav.queueOpen || nav.paletteOpen || player.eqOpen || showPages.value)
  // Only true text-entry controls keep Escape to blur themselves inside the staged popover. Non-text buttons, checkboxes and range sliders (which may still hold focus after a click) must dismiss the stage popover first instead of consuming Escape as a generic editable-target blur.
  if (upperOverlay || isTextEntryTarget(e.target)) return
  const hasStagePanel = subOpen.value || qualityOpen.value || rateOpen.value || dmSettingsOpen.value || favOpen.value || coinOpen.value || descOpen.value || chaptersOpen.value || heatOpen.value
  if (videoStageEscapeAction(e, hasStagePanel, upperOverlay) !== 'close-panel') return
  e.preventDefault()
  e.stopPropagation()
  closeOtherPopovers('none')
}
function onKey(e: KeyboardEvent) {
  // Sliders/menus that already handled the key (for example .vs-progress seeking with Arrow keys or Shift+Arrow) call preventDefault(); never apply the stage-wide shortcut a second time.
  if (e.defaultPrevented) return
  // The stage stays mounted (v-show) while browsing other pages so a video can play in the background.
  // Its picture shortcuts must only exist while that picture is actually on screen.
  if (player.stage !== 'video' || !player.isVideo) return
  const tag = (e.target as HTMLElement)?.tagName
  if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return
  if (e.key === 'Escape') {
    // A plain Escape first dismisses only the in-stage popover. App.vue listens on window too; explicitly
    // consuming the event here keeps that global handler from also collapsing the whole video stage.
    const hasStagePanel = subOpen.value || qualityOpen.value || rateOpen.value || dmSettingsOpen.value || favOpen.value || coinOpen.value || descOpen.value || chaptersOpen.value || heatOpen.value
    if (videoStageEscapeAction(e, hasStagePanel) === 'close-panel') {
      e.preventDefault()
      closeOtherPopovers('none')
      return
    }
    // Without a local stage panel, leave Escape to the app-level handler (higher overlays first, then exit the stage).
    return
  }
  // Chapter keys only when nothing is covering the stage and there is a meaningful destination; otherwise leave the key unconsumed.
  if ((e.key === '[' || e.key === ']') && !overlayOpen.value && !e.ctrlKey && !e.metaKey && !e.altKey && !e.isComposing) {
    const direction = e.key === '[' ? 'previous' : 'next'
    if (chapterNavAllowed(direction)) { e.preventDefault(); void navigateChapter(direction) }
    return
  }
  const action = videoStageKeyAction(e, true)
  if (!action) return
  e.preventDefault()
  if (action === 'seek-forward') void seekBy(5)
  else if (action === 'seek-back') void seekBy(-5)
  else if (action === 'volume-up') void player.setVolume(player.volume + 0.05)
  else if (action === 'volume-down') void player.setVolume(player.volume - 0.05)
  else player.toggleDanmaku()
}
function fmt(ms: number) { const s = Math.floor(Math.max(0, ms) / 1000); return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0') }
async function exitStage() {
  if (document.fullscreenElement) { try { await document.exitFullscreen() } catch { /* ignore */ } }
  player.leaveVideoStage()
}
async function toggleLike() { const c = player.current; if (!c || c.source !== 'netease') return; if (!library.neteaseAccount) { player.toast('登录网易云音乐后即可喜欢歌曲', 'info'); return } try { const id = Number(c.nativeId ?? c.id.replace('ne:', '')); await api.neLike(id, !likedNow.value); await library.refreshLikes() } catch (e) { player.toast((e as Error).message, 'error') } }
async function pickQuality(qn: number) { qualityOpen.value = false; await nextTick(); await player.setBilibiliQuality(qn) }
function setRate(r: number) { rateOpen.value = false; const next = clampVideoRate(r); rate.value = next; void player.setVideoRate(next) }
function toggleDmSetting(key: keyof DanmakuOptions) { const cur = dmOpts.value[key]; if (typeof cur === 'boolean') { (dmOpts.value as any)[key] = !cur } applyDmOptions() }
function setNum(key: keyof DanmakuOptions, v: number) { (dmOpts.value as any)[key] = v; applyDmOptions() }
function resetDm() { dmSuspendedRules.value = []; saveSuspendedDanmakuRules([]); dmOpts.value = { ...DEFAULT_DANMAKU_OPTIONS, blockKeywords: [] }; dmKeywordInput.value = ''; applyDmOptions() }
// Keyword blocking: user edits a free-form rule list; on change it is parsed, saved with the other danmaku
// options and pushed to both the Canvas fallback and the libmpv/libass ASS track immediately.
const dmKeywordInput = ref((dmOpts.value.blockKeywords || []).join('\n'))
// Rules temporarily switched off with the one-click control; persisted so they can be restored after switching videos or reopening the stage without retyping.
const dmSuspendedRules = ref<string[]>(readSuspendedDanmakuRules())
function onDmKeywordEnter(e: KeyboardEvent) {
  // Enter that confirms an IME candidate belongs to composition (with or without Ctrl), not to saving rules.
  if (!isPlainEnterSubmit(e)) return
  e.preventDefault()
  applyDmKeywords()
}
function applyDmKeywords() {
  const rules = parseDanmakuBlockRules(dmKeywordInput.value)
  dmKeywordInput.value = rules.join('\n')
  dmSuspendedRules.value = []
  saveSuspendedDanmakuRules([])
  dmOpts.value = { ...dmOpts.value, blockKeywords: rules }
  applyDmOptions()
}
function disableAllDmRules() {
  if (!dmOpts.value.blockKeywords.length) return
  const off = suspendDanmakuBlockRules(dmOpts.value.blockKeywords)
  dmSuspendedRules.value = off.suspended
  saveSuspendedDanmakuRules(off.suspended)
  dmOpts.value = { ...dmOpts.value, blockKeywords: off.active }
  dmKeywordInput.value = ''
  applyDmOptions()
}
function restoreSuspendedDmRules() {
  if (!dmSuspendedRules.value.length) return
  const rules = restoreDanmakuBlockRules(dmSuspendedRules.value, dmOpts.value.blockKeywords)
  dmSuspendedRules.value = []
  saveSuspendedDanmakuRules([])
  dmOpts.value = { ...dmOpts.value, blockKeywords: rules }
  dmKeywordInput.value = rules.join('\n')
  applyDmOptions()
}
function removeDmRule(rule: string) {
  const rules = removeDanmakuBlockRule(dmOpts.value.blockKeywords, rule)
  dmOpts.value = { ...dmOpts.value, blockKeywords: rules }
  dmKeywordInput.value = rules.join('\n')
  applyDmOptions()
}
</script>

<template>
  <section v-if="current" ref="wrap" class="video-stage" :class="{ idle: !controlsVisible && player.playing && !qualityOpen && !dmSettingsOpen && !rateOpen && !subOpen && !chaptersOpen && !heatOpen, 'native-active': player.mpvActive, 'native-live': player.mpvActive, 'native-opaque': snapshotShown || blockingOverlayOpen, 'has-rail': railPanelOpen }" :style="{ '--vs-top-inset': canvasInsets.top + 'px', '--vs-bottom-inset': canvasInsets.bottom + 'px', '--vs-rail-top': railTop + 'px' }" @pointerdown="gestureStart" @pointermove="onStagePointerMove" @pointerup="gestureEnd" @pointercancel="gestureCancel">
        <div class="vs-win-strip" data-tauri-drag-region="" @pointerdown="vsWinStartDrag">
      <div class="vs-win-space"></div>
      <div class="vs-win-btns">
        <button class="vs-win-btn" title="最小化" @pointerdown.stop @click.stop="vsWinMin"><Minus :size="14" /></button>
        <button class="vs-win-btn" :title="vsWinMax ? '还原' : '最大化'" @pointerdown.stop @click.stop="vsWinMaxToggle"><Copy v-if="vsWinMax" :size="12" /><Square v-else :size="11" /></button>
        <button class="vs-win-btn close" title="关闭" @pointerdown.stop @click.stop="vsWinClose"><X :size="14" /></button>
      </div>
    </div>
<div class="vs-backdrop"></div>
    <!-- Native libmpv surface placeholder (mouse-transparent child window positioned over the measured video region). -->
    <div v-show="player.mpvActive" ref="mpvSurface" class="mpv-surface" aria-hidden="true"></div>
    <!-- Freeze frame of the native surface while DOM popovers / drawers cover it (or paused): the picture stays visible. -->
    <img v-if="showSnapshot" class="vs-snapshot" :src="snapshotSrc" :style="snapshotStyle" alt="" aria-hidden="true" draggable="false" />
    <!-- Transparent DOM input layer over the native picture: click = play/pause, double click = fullscreen. -->
    <div v-if="player.mpvActive" class="vs-hit" :style="snapshotStyle" aria-hidden="true"></div>
    <video v-show="showDomVideo" ref="videoRef" class="vs-video" playsinline preload="auto" :poster="current.coverUrl || undefined"
      @timeupdate="onTime" @loadedmetadata="onMeta" @durationchange="onTime" @play="onPlay" @pause="onPause" @waiting="onWaiting" @playing="onPlaying" @ended="onEnded" @error="onError" @ratechange="onRateChange"></video>
    <div v-if="gestureHud" class="vs-gesture-hud" :class="gestureHud.kind" role="status" aria-live="polite">{{ gestureHud.text }}</div>
    <!-- Canvas danmaku overlay (GPU-friendly, single layer) -->
    <canvas v-show="showCanvasDm" ref="dmCanvas" class="dm-canvas" :style="{ top: canvasInsets.top + 'px', height: canvasInsets.height + 'px' }" aria-hidden="true"></canvas>

    <!-- Always-available window drag zone along the top edge; stays active even while controls are idle. -->
    <div class="vs-drag-zone" data-tauri-drag-region="" title="按住拖动窗口" @pointerdown="vsWinStartDrag"></div>

    <!-- Top overlay -->
    <div ref="topRef" class="vs-top" data-tauri-drag-region="" @pointerdown="vsWinStartDrag">
      <button class="glass-chip" title="返回页面（视频在后台继续播放）" @click="exitStage"><ArrowLeft :size="16" /> 返回</button>
      <div class="vs-title" data-tauri-drag-region="" title="按住拖动窗口">
        <div class="vs-eyebrow mono">{{ current.source === 'local' ? 'LOCAL VIDEO' : current.source === 'netease' ? 'NETEASE MV' : 'BILIBILI' }}</div>
        <div class="vs-name ellipsis">{{ current.title }}</div>
        <div v-if="player.engineState === 'ended'" class="vs-ended-tag">播放已结束 · 点击重播</div>
        <div class="vs-owner ellipsis">{{ current.subtitle }}</div>
      </div>
      <div class="vs-top-actions">
        <span class="chip violet" v-if="isBili">{{ isBangumi ? '哔哩哔哩 · 番剧' : '哔哩哔哩' }}</span>
        <div class="vs-action-group vs-social-group">
        <button v-if="isBiliArchive" class="glass-chip" :class="{ on: isLikedVideo }" title="点赞视频" @click="likeVideo"><ThumbsUp :size="15" :fill="isLikedVideo ? 'currentColor' : 'none'" /> {{ isLikedVideo ? '已赞' : '点赞' }}</button>
        <div v-if="isBiliArchive" class="coin-wrap"><button class="glass-chip" :class="{ on: coinOpen }" title="给视频投币" @click="openCoin"><Coins :size="15" /> 投币</button>
          <div v-if="coinOpen" class="coin-pop glass-strong"><div class="coin-title">投币支持 UP 主</div><button class="btn sm primary" :disabled="coinBusy" @click="coinVideo(1)">投 1 枚硬币</button><button class="btn sm" :disabled="coinBusy" @click="coinVideo(2)">投 2 枚硬币</button><div class="muted small">硬币不可退回，请确认后再投</div></div>
        </div>
        <button v-if="isBiliArchive" class="glass-chip" :class="{ on: isFav }" title="收藏视频" @click="openFav"><Star :size="15" :fill="isFav ? 'currentColor' : 'none'" /> {{ isFav ? '已收藏' : '收藏' }}</button>
        <button v-if="isBiliArchive" class="glass-chip" :class="{ on: inLater }" title="稍后再看" @click="toggleLater"><component :is="inLater ? BookmarkCheck : Bookmark" :size="15" /> {{ inLater ? '已在稍后再看' : '稍后再看' }}</button>
        <button v-if="isBiliArchive" class="glass-chip" title="查看评论" @click="openComments"><MessageSquareText :size="15" /> 评论</button>
        </div>
        <div class="vs-action-group vs-tool-group">
        <button v-if="isBili" class="glass-chip" :class="{ on: descOpen }" title="简介与推荐视频" @click="toggleDesc"><Sparkles :size="15" /> {{ descOpen ? '收起推荐' : '推荐视频' }}</button>
        <button v-if="isBili" class="glass-chip" :class="{ on: autoPlayRcmd }" :aria-label="autoPlayRcmd ? '自动连播推荐视频，已开启' : '自动连播推荐视频，已关闭'" :aria-pressed="autoPlayRcmd ? 'true' : 'false'" :title="autoPlayRcmd ? '队列结束后自动播放相关/推荐视频（已开启）' : '队列结束后自动播放相关/推荐视频（当前关闭）'" @click="toggleAutoPlayRcmd"><ListVideo :size="15" /> 自动连播 <span class="auto-dot" :class="{ on: autoPlayRcmd }"></span></button>
        <button v-if="isBili && (highlights.length || heatPeaks.length)" class="glass-chip heat-chip" :class="{ on: heatOpen }" :title="heatTooltip || '查看高能看点与本地弹幕热度'" @click="toggleHeat"><Flame :size="15" /> {{ highlights.length ? '高能看点 ' + highlights.length : '弹幕高能' }} <ChevronDown :size="12" :style="{ transform: heatOpen ? 'rotate(180deg)' : '' }" /></button>
        <button v-if="isBili && chapters.length" class="glass-chip" :class="{ on: chaptersOpen }" title="视频章节（点击跳转对应进度；[ 上一章/重播，] 下一章）" @click="toggleChapters"><ListVideo :size="15" /> 章节 {{ chapters.length }} <ChevronDown :size="12" :style="{ transform: chaptersOpen ? 'rotate(180deg)' : '' }" /></button>
        <button v-if="resumeBookmarkMs > 0" class="glass-chip resume-chip" :class="{ on: resumePercent > 0 }" :title="'上次看到 ' + formatVideoResumeTime(resumeBookmarkMs) + '（约 ' + resumePercent + '%）· 点击从头播放并清除续播进度'" @click="restartFromBeginning"><RotateCcw :size="15" /> 已看到 {{ formatVideoResumeTime(resumeBookmarkMs) }} · 从头播</button>
        <button v-if="isBili" class="glass-chip" :class="{ on: player.danmakuOn }" title="开关弹幕 (D)" @click="player.toggleDanmaku()"><MessageSquare v-if="player.danmakuOn" :size="15" /><MessageSquareOff v-else :size="15" /> 弹幕 {{ player.danmaku.length || '' }}</button>
        <button v-if="player.mpvActive && !isBili" class="glass-chip" title="切换内封/外挂字幕轨" @click="cycleMpvSubtitle"><Captions :size="15" /> 字幕轨</button>
        <button v-if="player.mpvActive && !isBili" class="glass-chip" title="开关字幕显示" @click="toggleMpvSubs"><CaptionsOff :size="15" /> 字幕开关</button>
        <button v-if="player.mpvActive && !isBili" class="glass-chip" title="切换音轨" @click="cycleMpvAudio"><Radio :size="15" /> 音轨</button>
        <div v-if="isBili" class="pop-wrap sub-wrap">
          <button class="glass-chip" title="选择 B 站在线字幕（可多轨切换或关闭）" @aria-expanded="subOpen ? 'true' : 'false'" @click="toggleSubPanel"><CaptionsOff v-if="!activeSub" :size="15" /><Captions v-else :size="15" /> {{ activeSub ? (activeSubDoc || '在线字幕') : (subLoading ? '字幕查询中…' : (subtitles.length ? '在线字幕（已关）' : '在线字幕')) }}</button>
          <Transition name="pop"><div v-if="subOpen" class="pop-panel glass-strong narrow">
            <div class="pop-title">B 站在线字幕 <button class="reset-btn" :disabled="subLoading" @click="refreshSubtitles">{{ subLoading ? '查询中…' : '刷新' }}</button></div>
            <div v-if="subLoading && !subtitles.length" class="pop-note muted">正在查询在线字幕…</div>
            <div v-else-if="!subtitles.length" class="pop-note muted">当前视频未提供在线字幕（可点右上角刷新重试）。<br>如需播放本地字幕，可在同目录放置同名 .srt/.ass 文件。</div>
            <template v-else>
              <button class="pop-item" :class="{ on: !activeSub }" @click="selectSub(''); subOpen = false"><span class="pop-label">关闭在线字幕</span><Check v-if="!activeSub" :size="15" /></button>
              <button v-for="s in subtitles" :key="s.url" class="pop-item" :class="{ on: activeSub === s.url }" @click="selectSub(s.url); subOpen = false"><span class="pop-label ellipsis">{{ s.lanDoc || s.lan }}</span><span v-if="/ai|自动/i.test(s.lanDoc || s.lan || '')" class="chip muted">AI</span><Check v-if="activeSub === s.url" :size="15" /></button>
            </template>
          </div></Transition>
        </div>
        <button v-if="isNetease" class="glass-chip" @click="toggleLike"><Heart :size="15" :fill="likedNow ? 'currentColor' : 'none'" /> {{ likedNow ? '已喜欢' : '喜欢' }}</button>
        <button class="glass-chip" @click="togglePip"><PictureInPicture2 :size="15" /> 画中画</button>
        </div>
      </div>
      <Transition name="pop"><div v-if="chaptersOpen && chapters.length" class="vs-chapters glass-strong" role="menu" aria-label="视频章节">
        <div class="vs-chapters-head"><ListVideo :size="14" /> 视频章节 <span class="muted">· 来自 B 站公开章节</span><button class="icon-btn" title="关闭章节" @click="chaptersOpen = false"><X :size="14" /></button></div>
        <div class="vs-chapters-list"><button v-for="(ch, i) in chapters" :key="i" class="vs-chapter-row" :class="{ on: i === activeChapter }" role="menuitem" @click="jumpToChapter(i)"><span class="mono vs-chapter-time">{{ fmtChapterTime(ch.fromSec) }}</span><span class="ellipsis grow">{{ ch.content }}</span><span v-if="i === activeChapter" class="vs-chapter-now">正在播放</span></button></div>
        <div class="vs-chapters-hint muted"><kbd>[</kbd> 上一章 / 重播当前章 <kbd>]</kbd> 下一章</div>
      </div></Transition>
      <Transition name="pop"><div v-if="heatOpen && (highlights.length || heatPeaks.length)" class="vs-heat-panel glass-strong" role="dialog" aria-label="高能看点与弹幕热度" @pointerdown.stop>
        <div class="vs-chapters-head"><Flame :size="14" /> 高能看点 <span class="muted">· B 站公开看点 + 本地弹幕热度</span><button class="icon-btn" title="关闭高能面板" @click="heatOpen = false"><X :size="14" /></button></div>
        <div v-if="highlights.length" class="vs-heat-block">
          <div class="vs-heat-sub">官方看点 <span class="muted">{{ highlights.length }} 个 · 点击跳转</span></div>
          <div class="vs-heat-list"><button v-for="(h, i) in highlights" :key="'h' + i" class="vs-chapter-row vs-highlight-row" role="menuitem" @click="jumpToTime(h.fromSec)"><img v-if="coverThumb(h.imgUrl)" :src="coverThumb(h.imgUrl)" alt="" class="vs-highlight-thumb" /><span class="mono vs-chapter-time">{{ fmtChapterTime(h.fromSec) }}</span><span class="ellipsis grow">{{ h.content }}</span><span v-if="coverThumb(h.imgUrl)" class="vs-chapter-now">跳到看点</span></button></div>
        </div>
        <div v-if="heatCurve && heatPath" class="vs-heat-block">
          <div class="vs-heat-sub">本地弹幕热度 <span class="muted">{{ heatCurve.totalValid }} 条有效弹幕 · {{ heatCurve.bucketCount }} 段</span></div>
          <div class="vs-heat-chart" :title="heatTooltip"><svg viewBox="0 0 100 20" preserveAspectRatio="none" aria-hidden="true"><path :d="heatPath" class="vs-heat-area" /><line x1="0" y1="1" x2="100" y2="1" class="vs-heat-peakline" /><line :x1="player.progress * 100" y1="0" :x2="player.progress * 100" y2="20" class="vs-heat-now" /></svg></div>
          <div class="vs-heat-peaks"><span class="muted">密度峰值：</span><button v-for="(h, i) in heatPeaks" :key="'p' + i" class="vs-heat-peak" :title="h.count + ' 条弹幕 / 采样段'" @click="jumpToTime(h.atMs / 1000)">{{ heatPeakLabels[i] }} <small>{{ h.count }}条</small></button></div>
          <div class="muted vs-heat-note">曲线由本机对当前稿件已加载的公开弹幕按时间分桶归一化计算，仅表示弹幕密度，不是官方 PBP 数据；B 站官方高能进度接口在匿名请求下返回 404，因此未使用官方曲线。</div>
        </div>
        <div v-if="!heatCurve && !highlights.length" class="muted vs-heat-note">当前稿件暂无可用弹幕热度或官方看点数据。</div>
      </div></Transition>
    </div>

    <!-- Danmaku layer -->
    <div v-if="subText && !nativeStalled && !player.mpvActive" class="vs-subtitle">{{ subText }}</div>

    <!-- Center loading / play hint -->
    <div v-if="player.loading || player.videoResolving" class="vs-center"><LoaderCircle :size="40" class="spin" /><span>正在解析视频流…</span></div>
    <div v-else-if="nativeStalled && !overlayOpen && !snapshotShown" class="vs-center vs-stalled" role="status"><CircleAlert :size="34" /><span><b>视频画面尚未载入</b><small>可能遇到 CDN 节点拒绝或网络中断；可重新获取视频流，无需关闭播放器。</small></span><button class="btn sm primary" :disabled="player.loading || player.videoResolving" @click="player.retryVideoPlayback()"><RefreshCw :size="14" /> 重新加载视频</button></div>
    <button v-else-if="!player.playing && !nativeStalled" class="vs-bigplay" @click="togglePlay"><Play :size="34" fill="currentColor" /></button>

    <!-- Bottom controls -->
    <div ref="bottomRef" class="vs-bottom" @pointerdown="wake" @pointerenter="wake">
      <div ref="progressRef" class="vs-progress" role="slider" tabindex="0" aria-label="视频播放进度" title="视频进度（按住拖动预览，松开跳转；←/→ 或 ↑/↓ 5 秒，Shift 1 秒，PageUp/PageDown 30 秒，Home/End 首尾）" :aria-valuemin="0" :aria-valuemax="Math.round(player.durationMs || 0)" :aria-valuenow="Math.round(shownPositionMs)" :aria-valuetext="fmt(shownPositionMs) + ' / ' + fmt(player.durationMs)" :class="{ scrubbing: scrubRatio !== null }" @keydown="onVideoProgressKey" @pointerdown="startScrub" @pointermove="onScrubMove" @pointerup="onScrubUp" @pointercancel="onScrubCancel" @lostpointercapture="onScrubCancel"><div v-if="heatCurve && heatPath" class="vs-heat-track" :title="heatTooltip" aria-hidden="true"><svg viewBox="0 0 100 20" preserveAspectRatio="none"><path :d="heatPath" /></svg></div><div class="vs-progress-fill" :style="{ width: (shownRatio * 100) + '%' }"></div><template v-if="chapters.length && player.durationMs > 0"><div v-for="(ch, i) in chapters" :key="i" :data-chapter-index="i" class="vs-chapter-seg" :class="{ on: i === activeChapter }" :style="{ left: chapterSpanPercent(ch, player.durationMs).left + '% ', width: chapterSpanPercent(ch, player.durationMs).width + '%' }" :title="fmtChapterTime(ch.fromSec) + ' ' + ch.content"></div></template><div class="vs-progress-thumb" :style="{ left: (shownRatio * 100) + '%' }"></div><div v-if="scrubRatio !== null" class="vs-scrub-tip mono" :style="{ left: scrubTipPercent(scrubRatio) + '%' }" aria-hidden="true">{{ fmt(shownPositionMs) }}</div></div>
      <div class="vs-ctrls">
        <button class="vs-btn" title="播放 / 暂停 (空格)" @click="togglePlay"><LoaderCircle v-if="player.loading" :size="22" class="spin" /><Pause v-else-if="player.playing" :size="22" fill="currentColor" /><Play v-else :size="22" fill="currentColor" /></button>
        <button class="vs-btn" title="上一首" @click="player.prev()"><SkipBack :size="19" /></button>
        <button class="vs-btn" title="下一首" @click="player.next()"><SkipForward :size="19" /></button>
        <button class="vs-btn" title="后退 5 秒 (←)" @click="seekBy(-5)"><RotateCcw :size="17" /></button>
        <span class="vs-time mono">{{ fmt(shownPositionMs) }} <span class="muted">/ {{ fmt(player.durationMs) }}</span></span>
        <div class="grow"></div>

        <!-- Quality picker -->
        <div v-if="isBili" class="pop-wrap">
          <button class="glass-chip vs-ctl-chip" title="清晰度" @click="toggleQuality">
            <Settings2 :size="15" /> {{ currentQualityLabel }}
          </button>
          <Transition name="pop">
            <div v-if="qualityOpen" class="pop-panel glass-strong quality-panel">
              <div class="pop-title">清晰度 <span class="muted">· 当前会话可用</span></div>
              <div v-if="biliDiag" class="qcap bili-clarity">
                <div class="qcap-title"><Gauge :size="13" /> 本次取流诊断</div>
                <div class="bili-clarity-head">{{ biliDiagHeadline }}</div>
                <div v-for="(ln, i) in biliDiagLines" :key="i" class="muted qcap-note">{{ ln }}</div>
              </div>
              <div v-if="filteredQualities.length === 0" class="pop-note muted">正在探测可用清晰度…</div>
              <button v-for="q in filteredQualities" :key="q.qn" class="pop-item" :class="{ on: q.qn === player.qualityQn }" @click="pickQuality(q.qn)">
                <span class="pop-label">{{ q.label }}</span><span class="pop-sub mono">{{ q.qn }}</span>
                <Check v-if="q.qn === player.qualityQn" :size="15" />
              </button>
              <div v-if="pageList.length > 1" class="qcap">
                <div class="qcap-title"><ListVideo :size="13" /> 分 P 选集 <span class="muted">{{ pageList.length }} P</span></div>
                <button v-for="pg in pageList" :key="pg.cid" class="pop-item" :class="{ on: pg.cid === activeCid }" @click="switchPage(pg)"><span class="pop-label ellipsis">{{ pg.page }}. {{ pg.title }}</span><Check v-if="pg.cid === activeCid" :size="14" /></button>
              </div>
              <div class="qcap">
                <div class="qcap-title"><Gauge :size="13" /> 清晰度上限</div>
                <select class="qcap-select" :value="maxQn" @change="setMaxQn(Number(($event.target as HTMLSelectElement).value))"><option v-for="c in qnCaps" :key="c.v" :value="c.v">{{ c.l }}</option></select>
                <div class="muted qcap-note">上限只用于按需限制本机的自动选择和手动切换，默认“不限制（自动最高）”时 WPlayer 会直接请求最高档并采用本次接口实际送达的最高档。4K/HDR/8K 等档位还要看 B 站账号权益与片源本身；最终以“本次取流诊断”为准。</div>
              </div>
              <div class="qcap">
                <div class="qcap-title"><Cpu :size="13" /> 硬件解码方式（本机 + B 站）</div>
                <select class="qcap-select" :value="player.videoDecodeMode" @change="changeDecodeMode(($event.target as HTMLSelectElement).value)"><option v-for="m in VIDEO_DECODE_MODES" :key="m.value" :value="m.value">{{ m.label }}</option></select>
                <div class="muted qcap-note">{{ VIDEO_DECODE_MODES.find((m) => m.value === player.videoDecodeMode)?.hint }} 选择后立即对正在播放的视频生效并记住。</div>
              </div>
              <div class="qcap">
                <div class="qcap-title"><MonitorPlay :size="13" /> 显示同步 / 帧率步调</div>
                <select class="qcap-select" :value="player.videoSyncMode" @change="changeVideoSync(($event.target as HTMLSelectElement).value)"><option value="display-resample">显示同步重采样（默认，高帧率帧步调同步显示器）</option><option value="display-resample-desync">显示同步（允许时钟漂移）</option><option value="audio">音频为主（不追显示刷新，省电/低干扰）</option></select>
                <div class="muted qcap-note">默认启用显示同步重采样，让 60/120 fps 高帧率视频的帧步调跟随显示器刷新率，实测可减少显示丢帧；若出现音画不同步或明显卡顿可切回「音频为主」。修改立即对当前视频生效并记住。</div>
              </div>
            </div>
          </Transition>
        </div>

        <!-- Rate -->
        <div class="pop-wrap">
          <button class="glass-chip vs-ctl-chip" title="播放倍速" @click="toggleRate"><Gauge :size="15" /> {{ rate }}x</button>
          <Transition name="pop">
            <div v-if="rateOpen" class="pop-panel glass-strong narrow">
              <div class="pop-title">播放倍速</div>
              <button v-for="r in rates" :key="r" class="pop-item" :class="{ on: r === rate }" @click="setRate(r)"><span class="pop-label">{{ r }}x</span><Check v-if="r === rate" :size="15" /></button>
            </div>
          </Transition>
        </div>

        <!-- Danmaku settings -->
        <div v-if="isBili" class="pop-wrap">
          <button class="glass-chip vs-ctl-chip" title="弹幕设置" @click="toggleDmSettings"><MessageSquare :size="15" /> 弹幕设置</button>
          <Transition name="pop">
            <div v-if="dmSettingsOpen" class="pop-panel glass-strong dm-panel">
              <div class="pop-title">弹幕设置 <button class="reset-btn" @click="resetDm">恢复默认</button></div>
              <label class="dm-row"><span>显示滚动弹幕</span><input type="checkbox" :checked="!dmOpts.blockScroll" @change="toggleDmSetting('blockScroll')" /></label>
              <label class="dm-row"><span>显示顶部弹幕</span><input type="checkbox" :checked="!dmOpts.blockTop" @change="toggleDmSetting('blockTop')" /></label>
              <label class="dm-row"><span>显示底部弹幕</span><input type="checkbox" :checked="!dmOpts.blockBottom" @change="toggleDmSetting('blockBottom')" /></label>
              <label class="dm-slider"><span>不透明度 <b class="mono">{{ Math.round(dmOpts.opacity * 100) }}%</b></span><input type="range" min="0.2" max="1" step="0.02" :value="dmOpts.opacity" @input="setNum('opacity', Number(($event.target as HTMLInputElement).value))" /></label>
              <label class="dm-slider"><span>字号 <b class="mono">{{ Math.round(dmOpts.scale * 100) }}%</b></span><input type="range" min="0.7" max="1.4" step="0.05" :value="dmOpts.scale" @input="setNum('scale', Number(($event.target as HTMLInputElement).value))" /></label>
              <label class="dm-slider"><span>显示区域 <b class="mono">{{ Math.round(dmOpts.area * 100) }}%</b></span><input type="range" min="0.35" max="1" step="0.05" :value="dmOpts.area" @input="setNum('area', Number(($event.target as HTMLInputElement).value))" /></label>
              <label class="dm-slider"><span>弹幕速度 <b class="mono">{{ dmOpts.speed.toFixed(1) }}x</b></span><input type="range" min="0.6" max="1.6" step="0.1" :value="dmOpts.speed" @input="setNum('speed', Number(($event.target as HTMLInputElement).value))" /></label>
              <label class="dm-slider"><span>同屏上限 <b class="mono">{{ dmOpts.density }}</b></span><input type="range" min="8" max="80" step="2" :value="dmOpts.density" @input="setNum('density', Number(($event.target as HTMLInputElement).value))" /></label>
              <div class="dm-block">
                <div class="dm-block-title"><span>弹幕关键词屏蔽</span><span class="muted">{{ dmOpts.blockKeywords.length ? '已启用 ' + dmOpts.blockKeywords.length + ' 条规则' : (dmSuspendedRules.length ? '已暂停 ' + dmSuspendedRules.length + ' 条规则' : '未启用') }}</span></div>
                <div v-if="dmOpts.blockKeywords.length || dmSuspendedRules.length" class="dm-rule-bar">
                  <button v-if="dmOpts.blockKeywords.length" class="dm-rule-toggle" title="暂时停用全部关键词规则（保留输入，可随时恢复）" @click="disableAllDmRules">一键停用全部</button>
                  <button v-if="dmSuspendedRules.length" class="dm-rule-toggle restore" title="恢复刚才停用的关键词规则" @click="restoreSuspendedDmRules">恢复已停用的 {{ dmSuspendedRules.length }} 条</button>
                </div>
                <div v-if="dmOpts.blockKeywords.length" class="dm-rule-chips">
                  <button v-for="rule in dmOpts.blockKeywords" :key="rule" class="dm-rule-chip" :title="'点击移除规则：' + rule" @click="removeDmRule(rule)">{{ rule }} <span aria-hidden="true">×</span></button>
                </div>
                <textarea v-model="dmKeywordInput" class="dm-block-input" rows="2" placeholder="输入要屏蔽的关键词，多个用换行或逗号分隔，例如：剧透、广告" spellcheck="false" @change="applyDmKeywords" @blur="applyDmKeywords" @keydown.ctrl.enter="onDmKeywordEnter" @keydown.enter.exact="onDmKeywordEnter" />
                <div class="dm-block-actions"><span class="muted">子串匹配，不区分大小写；Canvas 与原生 mpv 弹幕同时生效</span><button class="btn sm" @click="applyDmKeywords">应用规则</button></div>
              </div>
            </div>
          </Transition>
        </div>

        <button class="vs-btn" title="静音" @click="player.toggleMute()"><VolumeX v-if="player.muted || player.volume <= 0.001" :size="18" /><Volume2 v-else :size="18" /></button>
        <input class="vs-vol" type="range" min="0" max="1" step="0.01" :value="player.muted ? 0 : player.volume" @input="player.setVolume(Number(($event.target as HTMLInputElement).value))" />
        <button class="vs-btn" title="全屏 (双击画面)" @click="toggleFullscreen"><Maximize :size="18" /></button>
      </div>
      <div class="vs-statline mono">
        <span v-if="player.mpvActive" class="hw-badge">{{ decodeBadgeText(player.mpvHwdec) }}</span><span v-if="player.mpvActive">·</span><span>{{ stats.width }}×{{ stats.height }}</span><span>·</span><span :class="{ warn: stats.fps > 0 && stats.fps < 24 }">{{ stats.fps }} FPS</span><span>·</span><span :class="{ warn: player.mpvActive && (stats.voDropped > 0 || stats.dropped > 0) }">丢帧 {{ player.mpvActive ? (stats.dropped + stats.voDropped) : stats.dropped }}</span><span v-if="player.mpvActive" class="muted" :title="'解码丢帧 ' + stats.dropped + ' · 显示丢帧 ' + stats.voDropped + (stats.displaySync ? ' · 显示同步已启用' : ' · 未启用显示同步') + (stats.displayFps > 0 ? ' · 显示器约 ' + Math.round(stats.displayFps * 100) / 100 + ' Hz' : '') + ' · 输出 ' + (player.mpvVo || '未知')">（解码 {{ stats.dropped }} / 显示 {{ stats.voDropped }}{{ stats.displaySync ? ' · 同步' : '' }}）</span><span>·</span><span>弹幕 {{ player.danmaku.length }}</span><span v-if="player.danmaku.length && dmOpts.blockKeywords.length" class="muted" :title="'已按当前规则屏蔽的弹幕条数（总 ' + player.danmaku.length + ' 条）'">（屏蔽 {{ countBlockedDanmaku(player.danmaku as any, dmOpts.blockKeywords) }}）</span>
        <span v-if="playbackHint" class="vs-advice" :class="playbackHint.level" :title="playbackHint.detail"><CircleAlert v-if="playbackHint.level === 'warn'" :size="11" />{{ playbackHint.short }}</span>
      </div>
    </div>

    <!-- Side info panel -->
    <Transition name="slide-info">
      <aside v-if="descOpen && isBili" class="vs-info glass-strong">
        <div class="row" style="justify-content:space-between"><div class="row gap-8"><button class="vs-side-tab" :class="{ on: sideTab === 'info' }" @click="sideTab = 'info'">简介 / 标签</button><button class="vs-side-tab" :class="{ on: sideTab === 'related' }" @click="sideTab = 'related'; void loadRcmd()">推荐视频</button></div><button class="icon-btn" @click="descOpen = false"><X :size="16" /></button></div>
        <template v-if="sideTab === 'info'">
          <div v-if="pageList.length > 1" class="vs-pages"><button v-for="pg in pageList" :key="pg.cid" class="vs-page-chip" :class="{ on: pg.cid === activeCid }" @click="switchPage(pg)">P{{ pg.page }} · {{ pg.title }}</button></div>
          <p>{{ isBangumi ? (current.subtitle || '番剧剧集') : (detailDesc || '暂无简介') }}</p>
          <div v-if="tags.length" class="vs-tags"><span v-for="t in tags" :key="t" class="chip cyan">{{ t }}</span></div>
          <p v-if="isBangumi" class="muted small">番剧剧集来自哔哩哔哩 PGC 片库，不提供普通投稿的点赞、投币、收藏与评论区。</p>
          <button class="btn sm" @click="api.openExternal(current.webUrl!).catch(() => {})">在 B 站打开 ↗</button>
        </template>
        <template v-else>
          <div class="vs-side-sub"><Sparkles :size="13" /> 为你推荐 <span class="muted">· 基于观看兴趣</span></div>
          <div v-if="rcmdLoading && !rcmdVideos.length" class="muted small">正在获取推荐视频…</div>
          <div v-else-if="!rcmdVideos.length" class="muted small">暂时没有推荐视频</div>
          <button v-for="r in rcmdVideos" :key="r.id" class="vs-related" @click="playRelated(r)"><img v-if="r.coverUrl" :src="r.coverUrl" alt="" loading="lazy" referrerpolicy="no-referrer" /><div class="grow" style="min-width:0"><div class="ellipsis vs-rel-title">{{ r.title }}</div><div class="muted small ellipsis">{{ r.subtitle }}</div></div></button>
          <div v-if="relatedVideos.length" class="vs-side-sub" style="margin-top:6px"><MessageSquareText :size="13" /> 相关推荐</div>
          <button v-for="r in relatedVideos" :key="r.id" class="vs-related" @click="playRelated(r)"><img v-if="r.coverUrl" :src="r.coverUrl" alt="" loading="lazy" referrerpolicy="no-referrer" /><div class="grow" style="min-width:0"><div class="ellipsis vs-rel-title">{{ r.title }}</div><div class="muted small ellipsis">{{ r.subtitle }}</div></div></button>
        </template>
      </aside>
    </Transition>
    <Transition name="slide-info">
      <aside v-if="favOpen" class="vs-info glass-strong" style="z-index:8">
        <div class="row" style="justify-content:space-between"><h3>收藏到收藏夹</h3><button class="icon-btn" @click="favOpen = false"><X :size="16" /></button></div>
        <div v-if="favFolders.length === 0" class="muted small">没有可用收藏夹</div>
        <button v-for="f in favFolders" :key="f.id" class="vs-fav-item" :class="{ on: favSelected.includes(f.id) }" @click="dealFav(f.id)"><Star :size="14" :fill="favSelected.includes(f.id) ? 'currentColor' : 'none'" /><span class="grow ellipsis">{{ f.title }}</span><span class="muted small">{{ f.mediaCount }}</span></button>
      </aside>
    </Transition>
  </section>
</template>

<style scoped>
.coin-wrap { position: relative; display: inline-flex; }
.coin-pop { position: absolute; top: 42px; right: 0; z-index: 20; display: flex; flex-direction: column; gap: 8px; padding: 12px; border-radius: 14px; min-width: 180px; }
.coin-title { font-size: 12px; font-weight: 600; margin-bottom: 2px; }
.video-stage { position: absolute; inset: 0; background: #03040a; overflow: hidden; display: flex; flex-direction: column; touch-action: none; user-select: none; }
/* While the native video surface is active, keep the stage below drawers/modals/queue (z-index tokens) so comments, login and EQ are never hidden behind the video window. */
.video-stage { z-index: 5; }
/* Transparent draggable window strip: no visual overhead, controls appear on hover/focus. */
.vs-win-strip { position: absolute; z-index: 8; top: 0; right: 0; left: 0; height: 28px; display: flex; justify-content: flex-end; pointer-events: none; }
/* Always-on drag surface along the top edge of the video stage. It sits above the transparent hit layer
   (z-index 3) but below the bars/controls (z-index 5+), so empty title-bar space can move the window at
   any time, while buttons and the picture remain fully interactive. */
.vs-drag-zone { position: absolute; z-index: 4; top: 0; left: 0; right: 112px; height: 50px; cursor: grab; touch-action: none; }
.vs-drag-zone:active { cursor: grabbing; }
.video-stage:fullscreen .vs-drag-zone { display: none; }
.vs-top, .vs-title, .vs-drag-zone { cursor: grab; -webkit-app-region: drag; app-region: drag; }
.vs-top button, .vs-title button, .vs-top-actions button, .vs-win-btns button, .vs-top .pop-wrap, .vs-top .coin-wrap, .vs-top-actions, .vs-win-strip, .vs-win-btns, .vs-top .pop-panel, .vs-top .coin-pop { cursor: pointer; -webkit-app-region: no-drag; app-region: no-drag; }
.video-stage:fullscreen .vs-top, .video-stage:fullscreen .vs-title, .video-stage:fullscreen .vs-drag-zone { -webkit-app-region: no-drag; app-region: no-drag; }
.vs-win-btns { display: flex; gap: 2px; padding: 2px 6px 0 0; pointer-events: auto; opacity: 0; transition: opacity .18s; }
.video-stage:hover .vs-win-btns, .vs-win-btns:focus-within { opacity: .92; }
.video-stage:fullscreen .vs-win-strip { display: none; }
.vs-win-btn { width: 30px; height: 24px; border-radius: 7px; display: grid; place-items: center; color: rgba(255,255,255,.8); background: rgba(3,5,12,.38); border: 1px solid rgba(255,255,255,.08); }
.vs-win-btn:hover { color: #fff; background: rgba(255,255,255,.16); }
.vs-win-btn.close:hover { background: rgba(210,50,70,.78); }
.video-stage.native-live { background: transparent !important; }
.vs-backdrop { display: none !important; }
.video-stage.native-live .vs-video { object-fit: contain; }
/* While a modal overlay hides the native child or shows a paused frame, keep the stage opaque so desktop never shows through. */
.video-stage.native-live.native-opaque { background: #03040a !important; }
.video-stage.native-live.native-opaque .vs-backdrop { display: block; }
.video-stage.native-live .vs-snapshot { background: #03040a; }

.vs-backdrop { position: absolute; inset: 0; background: radial-gradient(60% 60% at 50% 45%, color-mix(in srgb, var(--accent-b) 26%, #05070f), #03040a 80%); }
.vs-video { position: absolute; inset: 0; z-index: 1; width: 100%; height: 100%; object-fit: contain; background: transparent; will-change: transform; transform: translateZ(0); }
.mpv-surface { position: absolute; z-index: 1; left: 0; right: 0; top: 0; bottom: 0; background: transparent; pointer-events: none; }
/* Freeze-frame shown while the native child window is hidden under a DOM panel or paused: the picture (with libass danmaku) stays visible. */
.vs-snapshot { position: absolute; z-index: 1; object-fit: fill; pointer-events: none; user-select: none; -webkit-user-drag: none; background: #03040a; }
/* Transparent DOM hit layer exactly over the native picture: click = play/pause, double click = fullscreen (the child window is mouse-transparent input-wise, so the WebView receives gestures). */
.vs-hit { position: absolute; z-index: 3; background: transparent; pointer-events: auto; }
.vs-hit:active { background: transparent; }
.vs-gesture-hud { position: absolute; left: 50%; top: 30%; transform: translate(-50%, -50%); z-index: 9; pointer-events: none; padding: 10px 20px; border-radius: 99px; font-size: 17px; font-weight: 650; font-variant-numeric: tabular-nums; color: #fff; background: rgba(8, 12, 26, 0.78); border: 1px solid rgba(255,255,255,0.18); box-shadow: 0 8px 28px rgba(0,0,0,0.35); backdrop-filter: blur(8px); white-space: nowrap; }
.vs-gesture-hud.volume { color: #b8f3ff; }
.hw-badge { color: var(--accent-a); font-weight: 700; }
/* Canvas fallback danmaku: exactly the video region between the DOM top/bottom insets measured from the real bars. */
.dm-canvas { position: absolute; z-index: 2; left: 0; right: 0; top: var(--vs-top-inset, 72px); width: 100%; height: calc(100% - var(--vs-top-inset, 72px) - var(--vs-bottom-inset, 104px)); pointer-events: none; }
/* Floating info strip + transport bar: one shared base for both edges. They are always mounted and only
   fade opacity while idle; no transform/position/background change and no duplicated .native-live rules,
   so showing/hiding controls never flashes an older bar style over the live picture. */
.vs-top, .vs-bottom { transition: opacity 0.18s linear; will-change: opacity; }
.vs-top { position: absolute; z-index: 5; top: 0; left: 0; right: 0; display: flex; align-items: center; gap: 10px; padding: 6px 14px 10px; background: linear-gradient(to bottom, rgba(3,5,12,0.82), rgba(3,5,12,0.42) 72%, transparent); }
.video-stage.idle .vs-top, .video-stage.idle .vs-bottom { opacity: 0; pointer-events: none; }
.video-stage.idle { cursor: none; }
.video-stage.idle .vs-hit { cursor: none; }
/* Overlay chips sit on top of the transparent native-video WebView. A backdrop blur here re-rasterises the
   whole transparent surface on every hover/fade and caused the old-style flicker; a slightly stronger
   translucent fill looks the same over video and costs no extra compositing layer. */
.glass-chip { display: inline-flex; align-items: center; gap: 6px; height: 32px; padding: 0 13px; border-radius: 99px; font-size: 12.5px; font-weight: 550; color: #fff; background: rgba(12,16,30,0.52); border: 1px solid rgba(255,255,255,0.14); transition: background var(--dur-fast), color var(--dur-fast); white-space: nowrap; }
.glass-chip:hover { background: rgba(255,255,255,0.20); }
.glass-chip.on { color: var(--accent-a); border-color: color-mix(in srgb, var(--accent-a) 40%, transparent); background: color-mix(in srgb, var(--accent-a) 14%, rgba(12,16,30,0.52)); }
.vs-ctl-chip { height: 26px; padding: 0 9px; font-size: 11.5px; }
/* One compact line keeps the top overlay slim so the native picture gets more vertical room. */
.vs-title { display: flex; align-items: center; gap: 8px; flex: 0 1 auto; min-width: 120px; max-width: 430px; text-align: left; overflow: hidden; white-space: nowrap; line-height: 20px; }
.vs-eyebrow { font-size: 9.5px; letter-spacing: 0.16em; color: var(--accent-a); flex-shrink: 0; }
.vs-name { font-size: 14px; font-weight: 700; margin-top: 0; text-shadow: 0 2px 10px rgba(0,0,0,0.7); line-height: 20px; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: 0 1 auto; }
.vs-owner { font-size: 11.5px; color: rgba(255,255,255,0.66); margin-top: 0; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: 0 1 auto; }
.vs-ended-tag { font-size: 11px; color: var(--accent-a); margin-top: 0; font-weight: 600; flex-shrink: 0; }
/* Floating control panels: translucent glass cards anchored to the right edge above the video, never a layout rail.
   They paint over the transparent WebView, so the native mpv picture behind them stays live and keeps
   its full size and aspect ratio. z-index 40+ keeps them above both bars and the fullscreen backdrop. */
.video-stage.has-rail .pop-panel { position: fixed; right: 20px; top: var(--vs-rail-top, 116px); bottom: auto; width: 340px; min-width: 340px; max-width: 340px; max-height: calc(100vh - var(--vs-rail-top, 116px) - 120px); z-index: 40; border: 1px solid rgba(255,255,255,0.16); background: rgba(12,16,30,0.86); box-shadow: 0 24px 70px rgba(0,0,0,0.55), 0 2px 12px rgba(0,0,0,0.35); }
.video-stage.has-rail .pop-panel.narrow { width: auto; min-width: 150px; max-width: 260px; }
.video-stage.has-rail .vs-chapters { position: fixed; right: 20px; left: auto; top: var(--vs-rail-top, 116px); width: 340px; min-width: 340px; max-width: 340px; max-height: calc(100vh - var(--vs-rail-top, 116px) - 120px); z-index: 40; background: rgba(12,16,30,0.86); border: 1px solid rgba(255,255,255,0.16); box-shadow: 0 24px 70px rgba(0,0,0,0.55), 0 2px 12px rgba(0,0,0,0.35); }
.video-stage.has-rail .vs-heat-panel { position: fixed; right: 20px; top: var(--vs-rail-top, 116px); width: 340px; max-width: 340px; max-height: calc(100vh - var(--vs-rail-top, 116px) - 120px); overflow-y: auto; z-index: 40; margin-top: 0; background: rgba(12,16,30,0.86); border: 1px solid rgba(255,255,255,0.16); box-shadow: 0 24px 70px rgba(0,0,0,0.55), 0 2px 12px rgba(0,0,0,0.35); }
.video-stage.has-rail .vs-info { right: 20px; top: 70px; width: 320px; z-index: 41; background: rgba(12,16,30,0.88); }
.video-stage.has-rail .coin-pop { z-index: 42; background: rgba(12,16,30,0.9); }
.vs-top-actions { display: flex; align-items: center; gap: 8px; flex: 1 1 auto; min-width: 0; flex-wrap: nowrap; justify-content: flex-end; overflow-x: auto; overflow-y: visible; scrollbar-width: none; padding: 0; margin: 0; height: 34px; }
.vs-top-actions::-webkit-scrollbar { display: none; }
.vs-action-group { display: flex; align-items: center; gap: 2px; padding: 2px; border-radius: 999px; background: rgba(8,12,24,0.62); border: 1px solid rgba(255,255,255,0.09); box-shadow: 0 8px 24px rgba(0,0,0,0.22); flex-shrink: 0; }
.vs-action-group .glass-chip { height: 28px; padding: 0 9px; gap: 5px; font-size: 12px; color: rgba(255,255,255,0.82); background: transparent; border-color: transparent; backdrop-filter: none; border-radius: 999px; }
.vs-action-group .glass-chip:hover { background: rgba(255,255,255,0.13); color: #fff; }
.vs-action-group .glass-chip.on { color: var(--accent-a); background: color-mix(in srgb, var(--accent-a) 13%, transparent); border-color: transparent; }
.vs-action-group .glass-chip.resume-chip { color: rgba(255,255,255,0.62); font-variant-numeric: tabular-nums; }
.vs-tool-group { gap: 1px; }
.vs-tool-group .glass-chip { padding: 0 8px; }
.vs-top > .glass-chip { height: 28px; padding: 0 10px; flex-shrink: 0; }
.auto-dot { width: 6px; height: 6px; border-radius: 50%; background: rgba(255,255,255,0.26); flex-shrink: 0; }
.auto-dot.on { background: var(--accent-a); box-shadow: 0 0 7px var(--accent-a); }
.vs-subtitle { position: absolute; z-index: 4; left: 50%; bottom: 128px; transform: translateX(-50%); max-width: 78%; text-align: center; font-size: clamp(17px, 2vw, 25px); font-weight: 700; color: #fff; padding: 5px 16px; border-radius: 10px; background: rgba(0,0,0,0.42); backdrop-filter: blur(8px); text-shadow: 0 2px 4px rgba(0,0,0,0.8); }
.vs-center { position: absolute; z-index: 4; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; color: rgba(255,255,255,0.85); font-size: 13px; pointer-events: none; }
.vs-stalled { z-index: 7; pointer-events: auto; gap: 14px; padding: 28px; text-align: center; background: rgba(4, 8, 18, 0.56); }
.vs-stalled > span { display: flex; flex-direction: column; align-items: center; gap: 6px; max-width: 380px; }
.vs-stalled b { font-size: 16px; color: #fff; font-weight: 700; }
.vs-stalled small { font-size: 12px; line-height: 1.7; color: var(--text-mid); }
.vs-stalled .btn { display: inline-flex; align-items: center; gap: 6px; }
.vs-stalled .btn:disabled { opacity: 0.5; }
.vs-bigplay { position: absolute; z-index: 4; left: 50%; top: 50%; width: 84px; height: 84px; transform: translate(-50%, -50%); border-radius: 50%; display: grid; place-items: center; color: #050a14; background: linear-gradient(135deg, var(--accent-a), var(--accent-b)); box-shadow: 0 16px 50px -8px color-mix(in srgb, var(--accent-b) 80%, transparent); transition: transform var(--dur-fast) var(--ease-spring); }
.vs-bigplay:hover { transform: translate(-50%, -50%) scale(1.08); }
/* Floating transport bar: overlays the bottom edge of the stage with a translucent scrim. */
.vs-bottom { position: absolute; z-index: 6; left: 0; right: 0; bottom: 0; padding: 10px 16px 4px; background: linear-gradient(to top, rgba(3,5,12,0.88), rgba(3,5,12,0.5) 72%, transparent); }
.vs-progress { position: relative; height: 14px; display: flex; align-items: center; cursor: pointer; touch-action: none; user-select: none; -webkit-user-select: none; }
.vs-progress::before { content: ''; position: absolute; left: 0; right: 0; height: 4px; border-radius: 99px; background: rgba(255,255,255,0.18); }
.vs-progress-fill { position: relative; height: 4px; border-radius: 99px; background: linear-gradient(90deg, var(--accent-a), var(--accent-b)); box-shadow: 0 0 12px color-mix(in srgb, var(--accent-b) 60%, transparent); pointer-events: none; }
.vs-progress-thumb { position: absolute; top: 50%; width: 12px; height: 12px; border-radius: 50%; background: #fff; transform: translate(-50%, -50%); box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent-b) 50%, transparent); pointer-events: none; }
.vs-ctrls { display: flex; align-items: center; gap: 3px; margin-top: 2px; color: #fff; }
.vs-btn { width: 30px; height: 30px; border-radius: 50%; display: grid; place-items: center; color: rgba(255,255,255,0.88); transition: background var(--dur-fast), color var(--dur-fast); flex-shrink: 0; }
.vs-btn:hover { background: rgba(255,255,255,0.12); color: #fff; }
.vs-time { font-size: 12px; margin-left: 7px; line-height: 20px; font-variant-numeric: tabular-nums; white-space: nowrap; }
.vs-vol { width: 76px; accent-color: var(--accent-a); cursor: pointer; margin: 0 4px; }
.vs-statline { display: flex; align-items: center; gap: 6px; padding: 1px 2px 0; font-size: 10px; line-height: 14px; color: rgba(255,255,255,0.55); }
.vs-statline .warn { color: #ffcf6b; }
.pop-wrap { position: relative; }
.pop-panel { position: absolute; right: 0; bottom: 44px; min-width: 230px; max-width: 300px; padding: 10px; border-radius: 18px; box-shadow: var(--shadow-deep); display: flex; flex-direction: column; gap: 2px; color: var(--text-hi); z-index: 20; max-height: 62vh; overflow-y: auto; }
.pop-panel.narrow { min-width: 150px; }
.pop-panel.dm-panel { min-width: 290px; padding: 14px 16px; gap: 8px; max-height: 62vh; overflow-y: auto; }
.pop-title { display: flex; align-items: center; justify-content: space-between; gap: 8px; font-size: 12px; font-weight: 650; padding: 2px 6px 6px; color: var(--text-hi); }
.pop-title .muted { font-weight: 400; font-size: 11px; }
.pop-item { display: flex; align-items: center; gap: 8px; width: 100%; padding: 8px 10px; border-radius: 11px; font-size: 13px; color: var(--text-mid); text-align: left; transition: background var(--dur-fast); }
.pop-item:hover { background: var(--glass-2); color: var(--text-hi); }
.pop-item.on { color: var(--accent-a); background: color-mix(in srgb, var(--accent-a) 14%, transparent); font-weight: 600; }
.pop-label { flex: 1; }
.pop-sub { font-size: 10.5px; opacity: 0.6; }
.pop-note { font-size: 11px; line-height: 1.6; padding: 8px 6px 2px; border-top: 1px solid var(--glass-stroke); margin-top: 4px; }
.reset-btn { font-size: 11.5px; color: var(--accent-a); font-weight: 500; }
.dm-row { display: flex; align-items: center; justify-content: space-between; font-size: 12.5px; color: var(--text-mid); padding: 2px 2px; cursor: pointer; }
.dm-row input { accent-color: var(--accent-a); width: 16px; height: 16px; }
.dm-slider { display: flex; flex-direction: column; gap: 4px; font-size: 12.5px; color: var(--text-mid); }
.dm-slider span { display: flex; justify-content: space-between; }
.dm-slider b { font-weight: 500; color: var(--accent-a); }
.dm-slider input { accent-color: var(--accent-a); width: 100%; }
.dm-block { display: flex; flex-direction: column; gap: 6px; padding-top: 8px; margin-top: 4px; border-top: 1px solid var(--glass-stroke); }
.dm-block-title { display: flex; justify-content: space-between; align-items: center; font-size: 12.5px; color: var(--text-mid); }
.dm-block-input { width: 100%; min-height: 48px; resize: vertical; padding: 7px 9px; border-radius: 9px; font-size: 12px; line-height: 1.55; color: var(--text-hi); background: rgba(6, 12, 26, 0.55); border: 1px solid var(--glass-stroke); outline: none; font-family: inherit; }
.dm-block-input:focus { border-color: var(--accent-a); }
.dm-block-actions { display: flex; align-items: center; justify-content: space-between; gap: 8px; font-size: 10.5px; line-height: 1.45; }
.pop-enter-active, .pop-leave-active { transition: opacity 0.18s, transform 0.22s var(--ease-out); }
.pop-enter-from, .pop-leave-to { opacity: 0; transform: translateY(8px) scale(0.97); }
.vs-progress { cursor: pointer; }
.vs-progress.scrubbing { cursor: grabbing; }
.vs-progress.scrubbing .vs-progress-thumb { width: 16px; height: 16px; box-shadow: 0 0 0 4px color-mix(in srgb, var(--accent-b) 55%, transparent), 0 2px 10px rgba(0,0,0,0.5); }
.vs-scrub-tip { position: absolute; bottom: 24px; z-index: 3; transform: translateX(-50%); padding: 4px 8px; border-radius: 7px; pointer-events: none; white-space: nowrap; color: #fff; font-size: 12px; line-height: 1.25; font-variant-numeric: tabular-nums; background: rgba(8, 12, 26, 0.88); border: 1px solid rgba(255,255,255,0.2); box-shadow: 0 6px 18px rgba(0,0,0,0.35); }
.vs-chapter-seg { position: absolute; top: 50%; height: 4px; transform: translateY(-50%); border-radius: 99px; background: rgba(255,255,255,0.42); pointer-events: auto; cursor: pointer; opacity: 0.9; transition: background 0.2s, opacity 0.2s; }
.vs-chapter-seg:hover { opacity: 1; background: #fff; }
.vs-chapter-seg.on { background: #ffd166; box-shadow: 0 0 8px rgba(255,209,102,0.65); }
.vs-chapters { position: absolute; left: 16px; top: calc(100% + 8px); width: min(460px, calc(100vw - 360px)); min-width: 280px; max-height: 300px; border-radius: 16px; padding: 10px 10px 8px; display: flex; flex-direction: column; gap: 6px; z-index: 6; }
.vs-chapters-head { display: flex; align-items: center; gap: 6px; font-size: 12px; font-weight: 650; color: var(--text-hi); padding: 0 4px 2px; }
.vs-chapters-head .muted { font-weight: 400; font-size: 11px; }
.vs-chapters-head .icon-btn { margin-left: auto; }
.vs-chapters-list { display: flex; flex-direction: column; gap: 2px; overflow-y: auto; max-height: 240px; }
.vs-chapters-hint { display: flex; align-items: center; gap: 5px; padding: 8px 4px 0; border-top: 1px solid rgba(255,255,255,0.08); font-size: 11px; }
.vs-chapters-hint kbd { display: inline-grid; place-items: center; min-width: 19px; height: 19px; padding: 0 5px; border-radius: 5px; font: 600 11px/1 ui-monospace, monospace; color: #fff; background: rgba(255,255,255,0.1); border: 1px solid rgba(255,255,255,0.18); }
.vs-chapter-row { display: flex; align-items: center; gap: 10px; width: 100%; text-align: left; padding: 7px 10px; border-radius: 10px; font-size: 12.5px; color: var(--text-mid); transition: background var(--dur-fast), color var(--dur-fast); }
.vs-chapter-row:hover { background: var(--glass-2); color: var(--text-hi); }
.vs-chapter-row.on { background: color-mix(in srgb, #ffd166 14%, transparent); color: var(--text-hi); }
.vs-chapter-time { color: #ffd166; font-size: 11.5px; flex-shrink: 0; min-width: 42px; }
.vs-chapter-now { font-size: 10.5px; color: #ffd166; flex-shrink: 0; }
.heat-chip { color: #ffcf70; }
.vs-heat-panel { display: flex; flex-direction: column; gap: 8px; margin-top: 12px; padding: 10px 12px; border-radius: 16px; position: relative; width: min(560px, calc(100vw - 120px)); }
.vs-heat-panel .vs-chapters-head { padding: 0; }
.vs-heat-block { display: flex; flex-direction: column; gap: 5px; }
.vs-heat-sub { font-size: 11.5px; font-weight: 650; color: var(--text-hi); }
.vs-heat-list { display: flex; flex-direction: column; gap: 2px; max-height: 150px; overflow-y: auto; }
.vs-highlight-row { padding-top: 5px; padding-bottom: 5px; }
.vs-highlight-thumb { width: 64px; height: 36px; flex-shrink: 0; border-radius: 8px; object-fit: cover; background: rgba(255,255,255,0.08); border: 1px solid var(--glass-stroke); pointer-events: none; }
.vs-heat-chart { position: relative; width: 100%; height: 56px; border-radius: 10px; background: linear-gradient(180deg, rgba(255, 207, 112, 0.12), rgba(157, 123, 255, 0.06)); border: 1px solid var(--glass-stroke); overflow: hidden; }
.vs-heat-chart svg { width: 100%; height: 100%; display: block; }
.vs-heat-area { fill: rgba(255, 176, 103, 0.46); stroke: #ffcf70; stroke-width: 0.6; vector-effect: non-scaling-stroke; }
.vs-heat-peakline { stroke: rgba(255, 207, 112, 0.3); stroke-width: 0.5; stroke-dasharray: 2 1; vector-effect: non-scaling-stroke; }
.vs-heat-now { stroke: rgba(255, 255, 255, 0.75); stroke-width: 0.7; vector-effect: non-scaling-stroke; }
.vs-heat-peaks { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; font-size: 11px; }
.vs-heat-peak { padding: 2px 8px; border-radius: 99px; border: 1px solid var(--glass-stroke); background: var(--glass-2); color: var(--text-hi); font-size: 11px; cursor: pointer; }
.vs-heat-peak:hover { border-color: #ffcf70; color: #fff; }
.vs-heat-peak small { opacity: 0.7; margin-left: 2px; }
.vs-heat-note { font-size: 10.5px; line-height: 1.55; }
.vs-heat-track { position: absolute; left: 0; right: 0; top: -6px; height: 16px; pointer-events: none; opacity: 0.85; }
.vs-heat-track svg { width: 100%; height: 100%; display: block; overflow: visible; }
.vs-heat-track path { fill: rgba(255, 207, 112, 0.32); stroke: rgba(255, 207, 112, 0.65); stroke-width: 0.5; vector-effect: non-scaling-stroke; }
.vs-info { position: absolute; z-index: 7; right: 20px; top: 70px; width: 320px; max-height: 60%; overflow-y: auto; border-radius: 20px; padding: 16px; display: flex; flex-direction: column; gap: 10px; }
.vs-info h3 { margin: 0; font-size: 15px; }
.vs-info p { margin: 0; font-size: 12.5px; color: var(--text-mid); white-space: pre-wrap; line-height: 1.7; user-select: text; }
.qcap { display: flex; flex-direction: column; gap: 4px; margin-top: 8px; padding-top: 8px; border-top: 1px solid var(--glass-stroke); flex-shrink: 0; }
.qcap-title { display: flex; align-items: center; gap: 5px; font-size: 11.5px; font-weight: 650; color: var(--text-mid); padding: 0 6px; }
.qcap-select { height: 30px; border-radius: 10px; padding: 0 8px; font-size: 12px; color: var(--text-hi); background: var(--glass-2); border: 1px solid var(--glass-stroke); outline: none; }
.qcap-select option { background: #10162e; color: #fff; }
.qcap-note { font-size: 10.5px; line-height: 1.55; padding: 2px 6px 0; }
.quality-panel { min-width: 320px; max-width: 336px; }
.bili-clarity { gap: 4px; padding-bottom: 4px; border-bottom: 1px solid var(--glass-stroke); margin-bottom: 4px; max-height: none; overflow: visible; }
.bili-clarity-head { font-size: 11.5px; font-weight: 650; color: var(--text-hi); padding: 0 6px; line-height: 1.5; user-select: text; }
.bili-clarity .qcap-note { user-select: text; }
.vs-pages { display: flex; flex-wrap: wrap; gap: 5px; }
.vs-page-chip { padding: 3px 9px; border-radius: 99px; font-size: 11.5px; color: var(--text-mid); background: var(--glass-2); border: 1px solid transparent; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vs-page-chip.on { color: var(--accent-a); border-color: color-mix(in srgb, var(--accent-a) 40%, transparent); }
.vs-side-sub { display: flex; align-items: center; gap: 5px; font-size: 11.5px; font-weight: 650; color: var(--text-mid); }
.slide-info-enter-active, .slide-info-leave-active { transition: opacity 0.25s, transform 0.3s var(--ease-out); }
.slide-info-enter-from, .slide-info-leave-to { opacity: 0; transform: translateX(20px); }
.vs-side-tab { font-size: 12.5px; padding: 4px 10px; border-radius: 99px; color: var(--text-low); }
.vs-side-tab.on { color: var(--text-hi); background: var(--glass-2); font-weight: 650; }
.vs-tags { display: flex; flex-wrap: wrap; gap: 5px; }
.vs-related { display: flex; gap: 8px; align-items: center; padding: 6px; border-radius: 12px; text-align: left; color: var(--text-hi); transition: background var(--dur-fast); }
.vs-related:hover { background: var(--glass-2); }
.vs-related img { width: 108px; height: 64px; border-radius: 8px; object-fit: cover; flex-shrink: 0; background: var(--glass-2); }
.vs-rel-title { font-size: 12.5px; font-weight: 600; line-height: 1.4; white-space: normal; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; }
.vs-fav-item { display: flex; align-items: center; gap: 8px; padding: 8px 10px; border-radius: 10px; font-size: 13px; color: var(--text-mid); text-align: left; }
.vs-fav-item:hover { background: var(--glass-2); color: var(--text-hi); }
.vs-fav-item.on { color: var(--accent-a); }
.small { font-size: 11px; }

.resume-chip { color: #ffe4c4; border-color: rgba(255,196,128,0.38); }
.resume-chip:hover { background: rgba(255,196,128,0.2); }

.vs-advice { display: inline-flex; align-items: center; gap: 4px; margin-left: 8px; padding: 1px 7px; border-radius: 99px; font-size: 11px; font-weight: 600; border: 1px solid transparent; cursor: help; vertical-align: middle; }
.vs-advice.warn { color: #ffd8a8; background: rgba(255,146,64,0.16); border-color: rgba(255,170,90,0.36); }
.vs-advice.info { color: #bfe3ff; background: rgba(80,170,255,0.14); border-color: rgba(120,190,255,0.3); }

.dm-rule-bar { display: flex; gap: 6px; flex-wrap: wrap; }
.dm-rule-toggle { font-size: 11px; padding: 2px 8px; border-radius: 99px; color: #ffd8a8; background: rgba(255,146,64,0.14); border: 1px solid rgba(255,170,90,0.34); cursor: pointer; }
.dm-rule-toggle.restore { color: #bfe3ff; background: rgba(80,170,255,0.14); border-color: rgba(120,190,255,0.3); }
.dm-rule-chips { display: flex; flex-wrap: wrap; gap: 5px; max-height: 72px; overflow-y: auto; }
.dm-rule-chip { display: inline-flex; align-items: center; gap: 4px; max-width: 140px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 11px; padding: 2px 7px; border-radius: 6px; color: #ffe4c4; background: rgba(5,8,18,0.55); border: 1px solid rgba(255,196,128,0.32); cursor: pointer; }
.dm-rule-chip:hover { background: rgba(255,146,64,0.2); }

.vs-progress:focus-visible { outline: 2px solid var(--accent-a); outline-offset: 4px; border-radius: 8px; }
</style>
