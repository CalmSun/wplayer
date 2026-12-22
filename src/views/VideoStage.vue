<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { Play, Pause, SkipBack, SkipForward, Volume2, VolumeX, Maximize, PictureInPicture2, Captions, CaptionsOff, MessageSquare, ArrowLeft, Heart, LoaderCircle, RotateCcw, Settings2, Check, Gauge, X, MessageSquareText, Star, ThumbsUp, Share2, Radio, Coins, Bookmark, BookmarkCheck, Sparkles, ChevronDown, CheckCircle2, ListVideo } from 'lucide-vue-next'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'
import { useLibraryStore } from '@/stores/library'
import { api, type Danmaku } from '@/api'
import { DanmakuRenderer, DEFAULT_DANMAKU_OPTIONS, type DanmakuOptions } from '@/lib/danmaku'

const player = usePlayerStore()
const nav = useNavStore()
// Any drawer/modal opened above the video stage hides the native child window (the webview cannot draw over it), while playback keeps running.
const library = useLibraryStore()
const wrap = ref<HTMLDivElement | null>(null)
const videoRef = ref<HTMLVideoElement | null>(null)
const mpvSurface = ref<HTMLDivElement | null>(null)
let mpvTimer = 0
let mpvLastPos = 0
const dmCanvas = ref<HTMLCanvasElement | null>(null)
const controlsVisible = ref(true)
const subtitles = ref<{ lan: string; lanDoc: string; url: string }[]>([])
const activeSub = ref<string>('')
const subText = ref('')
const subLines = ref<{ startMs: number; endMs?: number | null; text: string }[]>([])
const detailDesc = ref('')
const descOpen = ref(false)
const qualityOpen = ref(false)
const dmSettingsOpen = ref(false)
const rateOpen = ref(false)
const rates = [0.75, 1, 1.25, 1.5, 2]
const rate = ref(1)
const stats = ref({ fps: 0, dropped: 0, width: 0, height: 0 })
const aid = ref(0)
const isFav = ref(false)
const isLikedVideo = ref(false)
const rcmdVideos = ref<any[]>([])
const rcmdLoading = ref(false)
const showPages = ref(false)
const pageList = ref<{ cid: number; page: number; title: string; durationMs: number }[]>([])
const activeCid = ref(0)
const maxQn = ref(Number(localStorage.getItem('wplayer.biliMaxQn') || '0') || 0)
const qnCaps = [{ v: 0, l: '不限制（自动最高）' }, { v: 127, l: '8K' }, { v: 126, l: '杜比视界' }, { v: 125, l: 'HDR' }, { v: 120, l: '4K' }, { v: 116, l: '1080P 60帧' }, { v: 112, l: '1080P 高码率' }, { v: 80, l: '1080P' }, { v: 64, l: '720P' }, { v: 32, l: '480P' }, { v: 16, l: '360P' }]
const activePage = computed(() => pageList.value.find((x) => x.cid === activeCid.value)?.page ?? 1)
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
const dmSpeed = ref(1)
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

function loadDmOptions(): Partial<DanmakuOptions> { try { return JSON.parse(localStorage.getItem('wplayer.danmakuOpts') || '{}') } catch { return {} } }
function saveDmOptions() { try { localStorage.setItem('wplayer.danmakuOpts', JSON.stringify(dmOpts.value)); } catch { /* ignore */ } }
function applyDmOptions() { renderer?.setOptions(dmOpts.value); saveDmOptions() }

// Any drawer/modal opened above the video hides the native mpv child window (WebView cannot paint over it); playback keeps running behind.
const overlayOpen = computed(() => !!(nav.commentsOpen || nav.loginOpen || nav.queueOpen || nav.paletteOpen || player.eqOpen || descOpen.value || favOpen.value || coinOpen.value || qualityOpen.value || dmSettingsOpen.value || rateOpen.value || showPages.value))
const current = computed(() => player.current)
const isBili = computed(() => current.value?.source === 'bilibili')
const isNetease = computed(() => current.value?.source === 'netease')
const likedNow = computed(() => isNetease.value && (library.likedIds as number[]).includes(Number(current.value?.nativeId ?? current.value?.id.replace('ne:', ''))))
const qualityOptions = computed(() => player.qualities)
const currentQualityLabel = computed(() => { const l = player.qualityLabel || (current.value?.badges?.[0] ?? '自动'); return maxQn.value > 0 ? l + ' · 上限 ' + (qnCaps.find((x) => x.v === maxQn.value)?.l ?? maxQn.value) : l })
const filteredQualities = computed(() => maxQn.value > 0 ? qualityOptions.value.filter((q) => q.qn <= maxQn.value) : qualityOptions.value)

onMounted(() => {
  if (videoRef.value) player.attachVideo(videoRef.value)
  if (dmCanvas.value) {
    try {
      renderer = new DanmakuRenderer(dmCanvas.value, (_fps, low) => { if (low) player.toast('检测到帧率偏低，已自动降低弹幕密度', 'info') })
      renderer.setOptions(dmOpts.value)
    } catch { renderer = null }
  }
  ro = new ResizeObserver(() => { renderer?.resize() })
  if (dmCanvas.value) ro.observe(dmCanvas.value)
  window.addEventListener('mousemove', wake)
  window.addEventListener('keydown', onKey)
  // Keep the canvas renderer attached to the current video element and data.
  watch(() => player.danmaku, (list) => { renderer?.setData(list as Danmaku[]); void pushDanmakuToMpv(list as Danmaku[]) }, { immediate: true })
  watch(() => player.danmakuOn, (on) => { if (!on) renderer?.clear() })
  if (videoRef.value && renderer) { renderer.attach(videoRef.value); renderer.start() }
  startFpsMeter()
  startMpvSync()
  window.addEventListener('resize', syncMpvBounds)
  watch(overlayOpen, (open) => { player.mpvSurfaceHidden = open; syncMpvBounds() })
  if (current.value) void initExtras()
})
onBeforeUnmount(() => {
  window.removeEventListener('mousemove', wake); window.removeEventListener('keydown', onKey)
  window.clearTimeout(hideTimer); cancelAnimationFrame(fpsRaf); window.clearInterval(statsTimer); window.clearInterval(mpvTimer); window.removeEventListener('resize', syncMpvBounds); ro?.disconnect()
  if (player.mpvActive) { void api.mpvSetBounds(0, 0, 0, 0, false).catch(() => {}) }
  renderer?.stop(); renderer = null
  if (player.videoEl === videoRef.value) player.attachVideo(null)
})

async function initExtras() {
  const c = current.value
  if (!c) return
  if (c.source === 'bilibili') {
    const bvid = c.nativeId ?? c.id.replace('bili:', '')
    if (c.cid) {
      const d = await api.biliView(bvid).catch(() => null)
      detailDesc.value = d?.desc ?? ''
      aid.value = d?.aid ?? 0
      if (aid.value) {
        api.biliRelated(bvid).then((l) => { if (current.value?.id === c.id) relatedVideos.value = l.slice(0, 16) }).catch(() => {})
        api.biliTags(bvid).then((t) => { if (current.value?.id === c.id) tags.value = t }).catch(() => {})
        api.biliArchiveFavorite(aid.value).then((f) => { if (current.value?.id === c.id) isFav.value = f }).catch(() => {})
        api.biliArchiveLike(aid.value).then((f) => { if (current.value?.id === c.id) isLikedVideo.value = f }).catch(() => {})
        api.biliIsInLater(aid.value).then((f) => { if (current.value?.id === c.id) inLater.value = f }).catch(() => {})
      }
      if (d?.pages?.length) { pageList.value = d.pages; activeCid.value = c.cid || d.pages[0].cid } else { pageList.value = [] }
      void loadRcmd()
      const subs = await api.biliSubtitles(bvid, c.cid, d?.aid ?? 0).catch(() => [])
      subtitles.value = subs
      if (subs.length) { activeSub.value = subs[0].url; const lyr = await api.biliSubtitle(subs[0].url).catch(() => null); subLines.value = lyr?.lines ?? [] }
    }
  }
}

async function loadRcmd() {
  if (!isBili.value || rcmdLoading.value) return
  rcmdLoading.value = true
  try { rcmdVideos.value = (await api.biliRcmd(12)).slice(0, 12) } catch { rcmdVideos.value = [] } finally { rcmdLoading.value = false }
}
function switchPage(p: { cid: number; page: number; title: string; durationMs: number }) {
  showPages.value = false
  const c = current.value; if (!c || c.source !== 'bilibili' || p.cid === activeCid.value) return
  activeCid.value = p.cid
  const it: any = { ...c, id: c.id + '#p' + p.page + '' + p.cid, cid: p.cid, durationMs: p.durationMs || c.durationMs, title: c.title + (pageList.value.length > 1 ? ' · P' + p.page : '') }
  void player.playItem(it)
}
function toggleDesc() { descOpen.value = !descOpen.value; if (descOpen.value) { favOpen.value = false; coinOpen.value = false; sideTab.value = 'related'; void loadRcmd() } }
async function setMaxQn(v: number) { maxQn.value = v; localStorage.setItem('wplayer.biliMaxQn', String(v)); player.biliMaxQn = v; player.toast(v ? '清晰度上限已设为 ' + (qnCaps.find((x) => x.v === v)?.l ?? String(v)) : '已取消清晰度上限', 'success'); if (v > 0 && player.qualityQn > v) { const best = qualityOptions.value.filter((q) => q.qn <= v).sort((a, b) => b.qn - a.qn)[0]; if (best) { await player.setBilibiliQuality(best.qn) } } }
function openComments() { const c = current.value; if (!c || c.source !== 'bilibili') return; window.dispatchEvent(new CustomEvent('wplayer:comments', { detail: { target: 'open', provider: 'bilibili', id: 0, aid: aid.value || (c as any).aid || 0, title: c.title, subtitle: c.subtitle } })) }
async function likeVideo() { if (!isBili.value || !aid.value) return; if (!library.biliNav?.loggedIn) { player.toast('登录哔哩哔哩后才能点赞视频', 'info'); return } try { const next = !isLikedVideo.value; await api.biliArchiveLikeSet(aid.value, next); isLikedVideo.value = next; player.toast(next ? '已点赞' : '已取消点赞', 'success') } catch (e) { player.toast((e as Error).message || '点赞失败', 'error') } }
async function toggleLater() { if (!isBili.value || !aid.value) return; if (!library.biliNav?.loggedIn) { player.toast('登录哔哩哔哩后才能使用稍后再看', 'info'); return } if (laterBusy.value) return; laterBusy.value = true; try { const next = !inLater.value; await api.biliWatchLaterToggle(aid.value, !next); inLater.value = next; player.toast(next ? '已加入稍后再看' : '已从稍后再看移除', 'success') } catch (e) { player.toast((e as Error).message || '操作失败', 'error') } finally { laterBusy.value = false } }
function openCoin() { if (!isBili.value || !aid.value) return; if (!library.biliNav?.loggedIn) { player.toast('登录哔哩哔哩后才能投币', 'info'); return } coinOpen.value = !coinOpen.value }
async function coinVideo(multiply: number) {
  if (!isBili.value || !aid.value || coinBusy.value) return
  if (!library.biliNav?.loggedIn) { player.toast('登录哔哩哔哩后才能投币', 'info'); return }
  coinBusy.value = true
  try { await api.biliCoin(aid.value, multiply, false); player.toast('已投 ' + multiply + ' 枚硬币，感谢支持 UP 主', 'success'); coinOpen.value = false } catch (e) { player.toast((e as Error).message || '投币失败，可能硬币不足或已投过币', 'error') } finally { coinBusy.value = false }
}
async function openFav() { if (!isBili.value || !aid.value) return; if (!library.biliNav?.loggedIn) { player.toast('登录哔哩哔哩后才能收藏视频', 'info'); return } try { favFolders.value = await api.biliFavoriteFolders(library.biliNav.mid, 2); favOpen.value = true; descOpen.value = false; coinOpen.value = false } catch (e) { player.toast((e as Error).message, 'error') } }
async function dealFav(folderId: number) { try { const add = !favSelected.value.includes(folderId); await api.biliFavoriteDeal(aid.value, add, [folderId]); favSelected.value = add ? [...favSelected.value, folderId] : favSelected.value.filter((x) => x !== folderId); isFav.value = favSelected.value.length > 0; player.toast(add ? '已收藏到「' + (favFolders.value.find((f) => f.id === folderId)?.title ?? '') + '」' : '已取消收藏', 'success') } catch (e) { player.toast((e as Error).message, 'error') } }
function playRelated(v: any) { void player.playItem(v) }
function shareVideo() { const c = current.value; if (!c) return; const url = c.webUrl ?? ''; if (url) { navigator.clipboard?.writeText(url).catch(() => {}); player.toast('已复制视频链接', 'success') } }
function openCommentsNet() { openComments() }
// ── Native libmpv surface sync ─────────────────────────────────────────
function syncMpvBounds() {
  const el = mpvSurface.value
  if (!el) return
  const r = el.getBoundingClientRect()
  const dpr = window.devicePixelRatio || 1
  // Leave the top and bottom strips free for the control overlays; the native child window cannot be overdrawn by the webview.
  const topInset = 58; const bottomInset = Math.min(110, Math.round(r.height * 0.14))
  const visible = player.mpvActive && player.stage === 'video' && !overlayOpen.value && r.width > 8 && r.height > topInset + bottomInset + 40
  const vy = r.top + topInset; const vh = Math.max(1, r.height - topInset - bottomInset)
  void api.mpvSetBounds(Math.round(r.left * dpr), Math.round(vy * dpr), Math.round(r.width * dpr), Math.round(vh * dpr), visible).catch(() => {})
}
function startMpvSync() {
  window.clearInterval(mpvTimer)
  mpvTimer = window.setInterval(async () => {
    // Always report bounds: when the stage is hidden or another page is shown the native surface is hidden too.
    syncMpvBounds()
    if (!player.mpvActive || player.stage !== 'video') return
    try {
      const st = await api.mpvState()
      if (!st.active) { mpvDmPushed = false; return }
      if (!mpvDmPushed && player.danmaku.length) { mpvDmPushed = true; void pushDanmakuToMpv(player.danmaku as Danmaku[]) }
      player.mpvHwdec = st.hwdec; player.mpvVo = st.vo; player.mpvSubtitle = st.subtitle
      if (st.durationMs > 0) player.durationMs = st.durationMs
      if (st.positionMs > 0 || st.ended) player.positionMs = st.positionMs
      stats.value = { fps: Math.round(st.fps), dropped: st.droppedFrames, width: st.videoW, height: st.videoH }
      if (st.ended && !mpvEndedHandled) { mpvEndedHandled = true; player.playing = false; player.onEnded() }
      if (!st.ended && st.positionMs < mpvLastPos - 1500) mpvEndedHandled = false
      mpvLastPos = st.positionMs
      player.playing = !st.paused && !st.ended
      player.loading = false
    } catch { /* engine stopping */ }
  }, 200)
}
let mpvEndedHandled = false
let mpvDmPushed = false
async function toggleMpvSubs() {
  const on = localStorage.getItem('wplayer.subVisible') !== '0'
  localStorage.setItem('wplayer.subVisible', on ? '0' : '1')
  await api.mpvSetSubVisibility(!on).catch(() => {})
  player.toast(!on ? '已开启内封/外挂字幕' : '已关闭字幕', 'info')
}
async function cycleMpvSubtitle() {
  const st = await api.mpvState().catch(() => null)
  const tracks = (st?.tracks ?? []).filter((x) => x.kind === 'sub')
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
function assColor(bgr: number, alpha = 0) { return '&H' + alpha.toString(16).padStart(2, '0').toUpperCase().padStart(2, '0') + (bgr & 0xFFFFFF).toString(16).padStart(6, '0').toUpperCase() }
function buildDanmakuAss(list: Danmaku[]): string {
  const o = dmOpts.value
  const W = 1920, H = 1080
  const fs = Math.round(42 * (o.scale || 1))
  const head = '[Script Info]\nScriptType: v4.00+\nPlayResX: ' + W + '\nPlayResY: ' + H + '\nWrapStyle: 2\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Scroll,Microsoft YaHei,' + fs + ',' + assColor(0xFFFFFF) + ',' + assColor(0xFFFFFF) + ',' + assColor(0x000000, 0x60) + ',&H00000000,0,0,0,0,100,100,0,0,1,2,0,7,0,0,0,1\nStyle: Fix,Microsoft YaHei,' + fs + ',' + assColor(0xFFFFFF) + ',' + assColor(0xFFFFFF) + ',' + assColor(0x000000, 0x60) + ',&H00000000,0,0,0,0,100,100,0,0,1,2,0,8,0,0,0,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n'
  const lines: string[] = []
  const active = list.filter((d) => d.mode <= 6 && d.text.trim()).slice().sort((a, b) => a.timeMs - b.timeMs)
  const lanes = 14
  const laneFree: number[] = new Array(lanes).fill(0)
  const area = Math.max(0.35, Math.min(1, o.area || 0.6))
  const speed = o.speed || 1
  const alphaHex = Math.round((1 - Math.max(0.2, Math.min(1, o.opacity || 0.9))) * 255).toString(16).padStart(2, '0')
  const limit = o.density || 30
  let count = 0
  const fmt = (ms: number) => { const t = Math.max(0, ms) / 1000; const h = Math.floor(t / 3600); const m = Math.floor((t % 3600) / 60); const s = t % 60; return h + ':' + String(m).padStart(2, '0') + ':' + s.toFixed(2).padStart(5, '0') }
  for (const d of active) {
    if (count >= 6000) break
    const text = d.text.replace(/[{}]/g, '').replace(/\\/g, '＼').replace(/\r?\n/g, ' ')
    const color = assColor(d.color || 0xFFFFFF, parseInt(alphaHex, 16)).replace(/^&H../, '&H' + alphaHex)
    const dur = 8000 / speed
    if (d.mode === 5) { if (o.blockTop) continue; lines.push('Dialogue: 1,' + fmt(d.timeMs) + ',' + fmt(d.timeMs + 5000) + ',Fix,,0,0,0,,' + '{\\an8\\pos(' + (W / 2) + ',' + Math.round(H * 0.08) + ')\\c' + color + '}' + text); count++; continue }
    if (d.mode === 4) { if (o.blockBottom) continue; lines.push('Dialogue: 1,' + fmt(d.timeMs) + ',' + fmt(d.timeMs + 5000) + ',Fix,,0,0,0,,' + '{\\an2\\pos(' + (W / 2) + ',' + Math.round(H * 0.86) + ')\\c' + color + '}' + text); count++; continue }
    if (o.blockScroll) continue
    const lane = laneFree.findIndex((f) => f <= d.timeMs)
    let idx = lane
    if (lane < 0) { if (count >= limit) continue; idx = Math.floor(Math.random() * Math.min(lanes, Math.max(1, Math.round(lanes * area)))) }
    else { laneFree[lane] = d.timeMs + Math.round(dur * 0.45) }
    const y = Math.round(H * 0.06 + idx * fs * 1.55)
    if (y > H * (0.1 + area * 0.8)) continue
    const widthEst = text.length * fs * 0.95
    lines.push('Dialogue: 0,' + fmt(d.timeMs) + ',' + fmt(d.timeMs + dur) + ',Scroll,,0,0,0,,' + '{\\move(' + W + ',' + y + ',' + (-Math.ceil(widthEst)) + ',' + y + ')\\c' + color + '}' + text)
    count++
  }
  return head + lines.join('\n') + '\n'
}
async function pushDanmakuToMpv(list: Danmaku[]) {
  if (!player.mpvActive) return
  try { await api.mpvLoadDanmaku(buildDanmakuAss(list)) } catch { /* danmaku optional */ }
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
      stats.value = { fps, dropped: q?.droppedVideoFrames ?? 0, width: v?.videoWidth ?? 0, height: v?.videoHeight ?? 0 }
      frames = 0; fpsWindowStart = now
    }
  }
  fpsRaf = requestAnimationFrame(loop)
}

// ── Media element events ───────────────────────────────────────────────
function onTime() {
  const el = videoRef.value; if (!el) return
  player.positionMs = Math.round(el.currentTime * 1000)
  if (Number.isFinite(el.duration) && el.duration > 0) player.durationMs = Math.round(el.duration * 1000)
  else player.durationMs = Math.max(player.durationMs, player.positionMs)
  player.playing = !el.paused && !el.ended
  updateSub()
}
function onMeta() {
  const el = videoRef.value; if (!el) return
  if (Number.isFinite(el.duration) && el.duration > 0) { player.durationMs = Math.round(el.duration * 1000); const c = player.current; if (c?.source === 'local' && isTauriSafe()) void api.setVideoDuration(c.id, player.durationMs).catch(() => {}) }
  player.loading = false
  stats.value.width = el.videoWidth; stats.value.height = el.videoHeight
}
function isTauriSafe() { return '__TAURI_INTERNALS__' in window }
function onPlay() { player.playing = true; player.loading = false }
function onPause() { player.playing = false }
function onWaiting() { player.loading = true }
function onPlaying() { player.loading = false; player.playing = true }
function onEnded() { player.playing = false; player.onEnded() }
function onError() { if (videoRef.value?.getAttribute('src')) { player.loading = false; player.toast('视频加载失败，可能是画质、版权或网络限制', 'error') } }
function onRateChange() { if (videoRef.value) rate.value = videoRef.value.playbackRate }

function updateSub() {
  if (!subLines.value.length) return
  const t = player.positionMs
  let txt = ''
  for (const l of subLines.value) { if (l.startMs <= t && (l.endMs == null || t <= l.endMs)) txt = l.text }
  subText.value = txt
}
async function selectSub(url: string) { activeSub.value = url; if (!url) { subLines.value = []; subText.value = ''; return } const lyr = await api.biliSubtitle(url).catch(() => null); subLines.value = lyr?.lines ?? [] }

// ── Controls ───────────────────────────────────────────────────────────
function togglePlay() { const el = videoRef.value; if (!el) return; if (el.paused) void el.play().catch(() => {}); else el.pause() }
function seekBy(delta: number) { const el = videoRef.value; if (!el) return; el.currentTime = Math.max(0, Math.min(el.duration || 0, el.currentTime + delta)); player.positionMs = Math.round(el.currentTime * 1000) }
function seekTo(e: PointerEvent) {
  const el = videoRef.value; const bar = e.currentTarget as HTMLElement; const r = bar.getBoundingClientRect()
  const ratio = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width))
  if (el && Number.isFinite(el.duration)) { el.currentTime = ratio * el.duration; player.positionMs = Math.round(el.currentTime * 1000) }
  else { void player.seekRatio(ratio) }
}
async function toggleFullscreen() { const el = wrap.value; if (!el) return; if (document.fullscreenElement) await document.exitFullscreen().catch(() => {}); else await el.requestFullscreen().catch(() => {}) }
async function togglePip() { const el = videoRef.value; if (!el) return; try { if (document.pictureInPictureElement) await document.exitPictureInPicture(); else await el.requestPictureInPicture() } catch { player.toast('当前环境不支持画中画', 'info') } }
function wake() { const now = Date.now(); if (now - lastMove < 80) return; lastMove = now; controlsVisible.value = true; window.clearTimeout(hideTimer); hideTimer = window.setTimeout(() => { if (player.playing && !qualityOpen.value && !dmSettingsOpen.value && !rateOpen.value) controlsVisible.value = false }, 2800) }
function onKey(e: KeyboardEvent) {
  const tag = (e.target as HTMLElement)?.tagName
  if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return
  if (e.key === 'ArrowRight') seekBy(5); else if (e.key === 'ArrowLeft') seekBy(-5)
  else if (e.key === 'ArrowUp') void player.setVolume(player.volume + 0.05); else if (e.key === 'ArrowDown') void player.setVolume(player.volume - 0.05)
  else if (e.key === 'd' || e.key === 'D') player.toggleDanmaku()
}
function fmt(ms: number) { const s = Math.floor(Math.max(0, ms) / 1000); return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0') }
function exitStage() { if (document.fullscreenElement) void document.exitFullscreen().catch(() => {}); player.leaveVideoStage() }
async function toggleLike() { const c = player.current; if (!c || c.source !== 'netease') return; if (!library.neteaseAccount) { player.toast('登录网易云音乐后即可喜欢歌曲', 'info'); return } try { const id = Number(c.nativeId ?? c.id.replace('ne:', '')); await api.neLike(id, !likedNow.value); await library.refreshLikes() } catch (e) { player.toast((e as Error).message, 'error') } }
async function pickQuality(qn: number) { qualityOpen.value = false; await player.setBilibiliQuality(qn) }
function setRate(r: number) { rateOpen.value = false; rate.value = r; void player.setVideoRate(r) }
function toggleDmSetting(key: keyof DanmakuOptions) { const cur = dmOpts.value[key]; if (typeof cur === 'boolean') { (dmOpts.value as any)[key] = !cur } applyDmOptions() }
function setNum(key: keyof DanmakuOptions, v: number) { (dmOpts.value as any)[key] = v; applyDmOptions() }
function resetDm() { dmOpts.value = { ...DEFAULT_DANMAKU_OPTIONS }; applyDmOptions() }
</script>

<template>
  <section v-if="current" ref="wrap" class="video-stage fade-up" :class="{ idle: !controlsVisible && player.playing && !qualityOpen && !dmSettingsOpen }" @pointermove="wake">
    <div class="vs-backdrop"></div>
    <!-- Native libmpv video surface placeholder: the native child window is positioned over this box. -->
    <div v-show="player.mpvActive" ref="mpvSurface" class="mpv-surface"></div>
    <video v-show="!player.mpvActive" ref="videoRef" class="vs-video" playsinline preload="auto" :poster="current.coverUrl || undefined"
      @timeupdate="onTime" @loadedmetadata="onMeta" @durationchange="onTime" @play="onPlay" @pause="onPause" @waiting="onWaiting" @playing="onPlaying" @ended="onEnded" @error="onError" @ratechange="onRateChange" @click="togglePlay" @dblclick="toggleFullscreen"></video>
    <!-- Canvas danmaku overlay (GPU-friendly, single layer) -->
    <canvas v-show="isBili && player.danmakuOn" ref="dmCanvas" class="dm-canvas" aria-hidden="true"></canvas>

    <!-- Top overlay -->
    <div class="vs-top">
      <button class="glass-chip" title="返回页面（视频在后台继续播放）" @click="exitStage"><ArrowLeft :size="16" /> 返回</button>
      <div class="vs-title">
        <div class="vs-eyebrow mono">{{ current.source === 'local' ? 'LOCAL VIDEO' : current.source === 'netease' ? 'NETEASE MV' : 'BILIBILI' }}</div>
        <div class="vs-name ellipsis">{{ current.title }}</div>
        <div class="vs-owner ellipsis">{{ current.subtitle }}</div>
      </div>
      <div class="vs-top-actions">
        <span class="chip violet" v-if="isBili">哔哩哔哩</span>
        <button v-if="isBili" class="glass-chip" :class="{ on: isLikedVideo }" title="点赞视频" @click="likeVideo"><ThumbsUp :size="15" :fill="isLikedVideo ? 'currentColor' : 'none'" /> {{ isLikedVideo ? '已赞' : '点赞' }}</button>
        <div v-if="isBili" class="coin-wrap"><button class="glass-chip" :class="{ on: coinOpen }" title="给视频投币" @click="openCoin"><Coins :size="15" /> 投币</button>
          <div v-if="coinOpen" class="coin-pop glass-strong"><div class="coin-title">投币支持 UP 主</div><button class="btn sm primary" :disabled="coinBusy" @click="coinVideo(1)">投 1 枚硬币</button><button class="btn sm" :disabled="coinBusy" @click="coinVideo(2)">投 2 枚硬币</button><div class="muted small">硬币不可退回，请确认后再投</div></div>
        </div>
        <button v-if="isBili" class="glass-chip" :class="{ on: isFav }" title="收藏视频" @click="openFav"><Star :size="15" :fill="isFav ? 'currentColor' : 'none'" /> {{ isFav ? '已收藏' : '收藏' }}</button>
        <button v-if="isBili" class="glass-chip" :class="{ on: inLater }" title="稍后再看" @click="toggleLater"><component :is="inLater ? BookmarkCheck : Bookmark" :size="15" /> {{ inLater ? '已在稍后再看' : '稍后再看' }}</button>
        <button v-if="isBili" class="glass-chip" title="查看评论" @click="openComments"><MessageSquareText :size="15" /> 评论</button>
        <button v-if="isBili" class="glass-chip" :class="{ on: descOpen }" title="简介与推荐视频" @click="toggleDesc"><Sparkles :size="15" /> {{ descOpen ? '收起推荐' : '推荐视频' }}</button>
        <button v-if="isBili" class="glass-chip" :class="{ on: player.danmakuOn }" title="开关弹幕 (D)" @click="player.toggleDanmaku()"><MessageSquare v-if="player.danmakuOn" :size="15" /><MessageSquareOff v-else :size="15" /> 弹幕 {{ player.danmaku.length || '' }}</button>
        <button v-if="player.mpvActive && !isBili" class="glass-chip" title="切换内封/外挂字幕轨" @click="cycleMpvSubtitle"><Captions :size="15" /> 字幕轨</button>
        <button v-if="player.mpvActive && !isBili" class="glass-chip" title="开关字幕显示" @click="toggleMpvSubs"><CaptionsOff :size="15" /> 字幕开关</button>
        <button v-if="player.mpvActive && !isBili" class="glass-chip" title="切换音轨" @click="cycleMpvAudio"><Radio :size="15" /> 音轨</button>
        <button v-if="subtitles.length && isBili" class="glass-chip" @click="selectSub(activeSub ? '' : subtitles[0].url)"><CaptionsOff v-if="activeSub" :size="15" /><Captions v-else :size="15" /> 在线字幕</button>
        <button v-if="isNetease" class="glass-chip" @click="toggleLike"><Heart :size="15" :fill="likedNow ? 'currentColor' : 'none'" /> {{ likedNow ? '已喜欢' : '喜欢' }}</button>
        <button class="glass-chip" @click="togglePip"><PictureInPicture2 :size="15" /> 画中画</button>
      </div>
    </div>

    <!-- Danmaku layer -->
    <div v-if="subText" class="vs-subtitle">{{ subText }}</div>

    <!-- Center loading / play hint -->
    <div v-if="player.loading || player.videoResolving" class="vs-center"><LoaderCircle :size="40" class="spin" /><span>正在解析视频流…</span></div>
    <button v-else-if="!player.playing" class="vs-bigplay" @click="togglePlay"><Play :size="34" fill="currentColor" /></button>

    <!-- Bottom controls -->
    <div class="vs-bottom" @pointerdown="wake" @pointerenter="wake">
      <div class="vs-progress" @pointerdown="seekTo"><div class="vs-progress-fill" :style="{ width: (player.progress * 100) + '%' }"></div><div class="vs-progress-thumb" :style="{ left: (player.progress * 100) + '%' }"></div></div>
      <div class="vs-ctrls">
        <button class="vs-btn" title="播放 / 暂停 (空格)" @click="togglePlay"><LoaderCircle v-if="player.loading" :size="22" class="spin" /><Pause v-else-if="player.playing" :size="22" fill="currentColor" /><Play v-else :size="22" fill="currentColor" /></button>
        <button class="vs-btn" title="上一首" @click="player.prev()"><SkipBack :size="19" /></button>
        <button class="vs-btn" title="下一首" @click="player.next()"><SkipForward :size="19" /></button>
        <button class="vs-btn" title="后退 5 秒 (←)" @click="seekBy(-5)"><RotateCcw :size="17" /></button>
        <span class="vs-time mono">{{ fmt(player.positionMs) }} <span class="muted">/ {{ fmt(player.durationMs) }}</span></span>
        <div class="grow"></div>

        <!-- Quality picker -->
        <div v-if="isBili" class="pop-wrap">
          <button class="glass-chip vs-ctl-chip" title="清晰度" @click="qualityOpen = !qualityOpen; rateOpen = false; dmSettingsOpen = false">
            <Settings2 :size="15" /> {{ currentQualityLabel }}
          </button>
          <Transition name="pop">
            <div v-if="qualityOpen" class="pop-panel glass-strong">
              <div class="pop-title">清晰度 <span class="muted">· 当前会话可用</span></div>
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
                <div class="muted qcap-note">上限用于限制自动选择和手动切换的最高清晰度，避免卡顿或流量消耗；实际可用档位取决于账号与视频本身。</div>
              </div>
            </div>
          </Transition>
        </div>

        <!-- Rate -->
        <div class="pop-wrap">
          <button class="glass-chip vs-ctl-chip" title="播放倍速" @click="rateOpen = !rateOpen; qualityOpen = false; dmSettingsOpen = false"><Gauge :size="15" /> {{ rate }}x</button>
          <Transition name="pop">
            <div v-if="rateOpen" class="pop-panel glass-strong narrow">
              <div class="pop-title">播放倍速</div>
              <button v-for="r in rates" :key="r" class="pop-item" :class="{ on: r === rate }" @click="setRate(r)"><span class="pop-label">{{ r }}x</span><Check v-if="r === rate" :size="15" /></button>
            </div>
          </Transition>
        </div>

        <!-- Danmaku settings -->
        <div v-if="isBili" class="pop-wrap">
          <button class="glass-chip vs-ctl-chip" title="弹幕设置" @click="dmSettingsOpen = !dmSettingsOpen; qualityOpen = false; rateOpen = false"><MessageSquare :size="15" /> 弹幕设置</button>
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
            </div>
          </Transition>
        </div>

        <button class="vs-btn" title="静音" @click="player.toggleMute()"><VolumeX v-if="player.muted || player.volume <= 0.001" :size="18" /><Volume2 v-else :size="18" /></button>
        <input class="vs-vol" type="range" min="0" max="1" step="0.01" :value="player.muted ? 0 : player.volume" @input="player.setVolume(Number(($event.target as HTMLInputElement).value))" />
        <button class="vs-btn" title="全屏 (双击画面)" @click="toggleFullscreen"><Maximize :size="18" /></button>
      </div>
      <div class="vs-statline mono">
        <span v-if="player.mpvActive" class="hw-badge">{{ player.mpvHwdec ? '硬解 ' + player.mpvHwdec : 'GPU 渲染' }}</span><span v-if="player.mpvActive">·</span><span>{{ stats.width }}×{{ stats.height }}</span><span>·</span><span :class="{ warn: stats.fps > 0 && stats.fps < 24 }">{{ stats.fps }} FPS</span><span>·</span><span>丢帧 {{ stats.dropped }}</span><span>·</span><span>弹幕 {{ player.danmaku.length }}</span>
      </div>
    </div>

    <!-- Side info panel -->
    <Transition name="slide-info">
      <aside v-if="descOpen && isBili" class="vs-info glass-strong">
        <div class="row" style="justify-content:space-between"><div class="row gap-8"><button class="vs-side-tab" :class="{ on: sideTab === 'info' }" @click="sideTab = 'info'">简介 / 标签</button><button class="vs-side-tab" :class="{ on: sideTab === 'related' }" @click="sideTab = 'related'; void loadRcmd()">推荐视频</button></div><button class="icon-btn" @click="descOpen = false"><X :size="16" /></button></div>
        <template v-if="sideTab === 'info'">
          <div v-if="pageList.length > 1" class="vs-pages"><button v-for="pg in pageList" :key="pg.cid" class="vs-page-chip" :class="{ on: pg.cid === activeCid }" @click="switchPage(pg)">P{{ pg.page }} · {{ pg.title }}</button></div>
          <p>{{ detailDesc || '暂无简介' }}</p>
          <div v-if="tags.length" class="vs-tags"><span v-for="t in tags" :key="t" class="chip cyan">{{ t }}</span></div>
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
      <aside v-if="descOpen && isBili" class="vs-info glass-strong">
        <div class="row" style="justify-content:space-between"><div class="row gap-8"><button class="vs-side-tab" :class="{ on: sideTab === 'info' }" @click="sideTab = 'info'">简介 / 标签</button><button class="vs-side-tab" :class="{ on: sideTab === 'related' }" @click="sideTab = 'related'">相关推荐 {{ relatedVideos.length }}</button></div><button class="icon-btn" @click="descOpen = false"><X :size="16" /></button></div>
        <template v-if="sideTab === 'info'">
          <p>{{ detailDesc || '暂无简介' }}</p>
          <div v-if="tags.length" class="vs-tags"><span v-for="t in tags" :key="t" class="chip cyan">{{ t }}</span></div>
          <button class="btn sm" @click="api.openExternal(current.webUrl!).catch(() => {})">在 B 站打开 ↗</button>
        </template>
        <template v-else>
          <div v-if="relatedVideos.length === 0" class="muted small">暂无相关推荐</div>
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
.video-stage { position: absolute; inset: 0; background: #03040a; overflow: hidden; display: flex; flex-direction: column; }
/* While the native video surface is active, keep the stage below drawers/modals/queue (z-index tokens) so comments, login and EQ are never hidden behind the video window. */
.video-stage { z-index: 5; }
.vs-backdrop { position: absolute; inset: 0; background: radial-gradient(60% 60% at 50% 45%, color-mix(in srgb, var(--accent-b) 26%, #05070f), #03040a 80%); }
.vs-video { position: relative; z-index: 1; width: 100%; height: 100%; object-fit: contain; background: transparent; will-change: transform; transform: translateZ(0); }
.mpv-surface { position: absolute; z-index: 1; left: 0; right: 0; top: 0; bottom: 0; background: transparent; pointer-events: none; }
.hw-badge { color: var(--accent-a); font-weight: 700; }
.dm-canvas { position: absolute; z-index: 2; left: 0; right: 0; top: 64px; bottom: 96px; width: 100%; height: calc(100% - 160px); pointer-events: none; }
.vs-top { position: absolute; z-index: 5; top: 0; left: 0; right: 0; display: flex; align-items: flex-start; gap: 16px; padding: 14px 20px 34px; background: linear-gradient(to bottom, rgba(3,5,12,0.82), transparent); transition: opacity 0.3s, transform 0.3s var(--ease-out); }
.video-stage.idle .vs-top { opacity: 0; transform: translateY(-10px); pointer-events: none; }
.video-stage.idle .vs-bottom { opacity: 0; transform: translateY(10px); pointer-events: none; }
.video-stage.idle { cursor: none; }
.glass-chip { display: inline-flex; align-items: center; gap: 6px; height: 32px; padding: 0 13px; border-radius: 99px; font-size: 12.5px; font-weight: 550; color: #fff; background: rgba(255,255,255,0.09); border: 1px solid rgba(255,255,255,0.12); backdrop-filter: blur(16px); transition: background var(--dur-fast); white-space: nowrap; }
.glass-chip:hover { background: rgba(255,255,255,0.18); }
.glass-chip.on { color: var(--accent-a); border-color: color-mix(in srgb, var(--accent-a) 40%, transparent); }
.vs-ctl-chip { height: 30px; padding: 0 11px; font-size: 12px; }
.vs-title { flex: 1; min-width: 0; text-align: left; }
.vs-eyebrow { font-size: 10px; letter-spacing: 0.22em; color: var(--accent-a); }
.vs-name { font-size: 17px; font-weight: 700; margin-top: 2px; text-shadow: 0 2px 12px rgba(0,0,0,0.6); }
.vs-owner { font-size: 12px; color: rgba(255,255,255,0.62); margin-top: 2px; }
.vs-top-actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; justify-content: flex-end; }
.vs-subtitle { position: absolute; z-index: 4; left: 50%; bottom: 128px; transform: translateX(-50%); max-width: 78%; text-align: center; font-size: clamp(17px, 2vw, 25px); font-weight: 700; color: #fff; padding: 5px 16px; border-radius: 10px; background: rgba(0,0,0,0.42); backdrop-filter: blur(8px); text-shadow: 0 2px 4px rgba(0,0,0,0.8); }
.vs-center { position: absolute; z-index: 4; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; color: rgba(255,255,255,0.85); font-size: 13px; pointer-events: none; }
.vs-bigplay { position: absolute; z-index: 4; left: 50%; top: 50%; width: 84px; height: 84px; transform: translate(-50%, -50%); border-radius: 50%; display: grid; place-items: center; color: #050a14; background: linear-gradient(135deg, var(--accent-a), var(--accent-b)); box-shadow: 0 16px 50px -8px color-mix(in srgb, var(--accent-b) 80%, transparent); transition: transform var(--dur-fast) var(--ease-spring); }
.vs-bigplay:hover { transform: translate(-50%, -50%) scale(1.08); }
.vs-bottom { position: absolute; z-index: 6; left: 0; right: 0; bottom: 0; padding: 40px 22px 10px; background: linear-gradient(to top, rgba(3,5,12,0.92), rgba(3,5,12,0.45) 62%, transparent); transition: opacity 0.3s, transform 0.3s var(--ease-out); }
.vs-progress { position: relative; height: 16px; display: flex; align-items: center; cursor: pointer; }
.vs-progress::before { content: ''; position: absolute; left: 0; right: 0; height: 4px; border-radius: 99px; background: rgba(255,255,255,0.18); }
.vs-progress-fill { position: relative; height: 4px; border-radius: 99px; background: linear-gradient(90deg, var(--accent-a), var(--accent-b)); box-shadow: 0 0 12px color-mix(in srgb, var(--accent-b) 60%, transparent); pointer-events: none; }
.vs-progress-thumb { position: absolute; top: 50%; width: 12px; height: 12px; border-radius: 50%; background: #fff; transform: translate(-50%, -50%); box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent-b) 50%, transparent); pointer-events: none; }
.vs-ctrls { display: flex; align-items: center; gap: 4px; margin-top: 6px; color: #fff; }
.vs-btn { width: 36px; height: 36px; border-radius: 50%; display: grid; place-items: center; color: rgba(255,255,255,0.88); transition: background var(--dur-fast), color var(--dur-fast); flex-shrink: 0; }
.vs-btn:hover { background: rgba(255,255,255,0.12); color: #fff; }
.vs-time { font-size: 12.5px; margin-left: 8px; font-variant-numeric: tabular-nums; white-space: nowrap; }
.vs-vol { width: 76px; accent-color: var(--accent-a); cursor: pointer; margin: 0 4px; }
.vs-statline { display: flex; align-items: center; gap: 6px; padding: 5px 2px 0; font-size: 10.5px; color: rgba(255,255,255,0.5); }
.vs-statline .warn { color: #ffcf6b; }
.pop-wrap { position: relative; }
.pop-panel { position: absolute; right: 0; bottom: 44px; min-width: 230px; max-width: 300px; padding: 10px; border-radius: 18px; box-shadow: var(--shadow-deep); display: flex; flex-direction: column; gap: 2px; color: var(--text-hi); z-index: 20; }
.pop-panel.narrow { min-width: 150px; }
.pop-panel.dm-panel { min-width: 290px; padding: 14px 16px; gap: 8px; max-height: 70vh; overflow-y: auto; }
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
.pop-enter-active, .pop-leave-active { transition: opacity 0.18s, transform 0.22s var(--ease-out); }
.pop-enter-from, .pop-leave-to { opacity: 0; transform: translateY(8px) scale(0.97); }
.vs-info { position: absolute; z-index: 7; right: 20px; top: 70px; width: 320px; max-height: 60%; overflow-y: auto; border-radius: 20px; padding: 16px; display: flex; flex-direction: column; gap: 10px; }
.vs-info h3 { margin: 0; font-size: 15px; }
.vs-info p { margin: 0; font-size: 12.5px; color: var(--text-mid); white-space: pre-wrap; line-height: 1.7; user-select: text; }
.qcap { display: flex; flex-direction: column; gap: 4px; margin-top: 8px; padding-top: 8px; border-top: 1px solid var(--glass-stroke); max-height: 220px; overflow-y: auto; }
.qcap-title { display: flex; align-items: center; gap: 5px; font-size: 11.5px; font-weight: 650; color: var(--text-mid); padding: 0 6px; }
.qcap-select { height: 30px; border-radius: 10px; padding: 0 8px; font-size: 12px; color: var(--text-hi); background: var(--glass-2); border: 1px solid var(--glass-stroke); outline: none; }
.qcap-select option { background: #10162e; color: #fff; }
.qcap-note { font-size: 10.5px; line-height: 1.55; padding: 2px 6px 0; }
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
</style>