<script setup lang="ts">
import { computed, onActivated, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { Settings, FolderPlus, Trash2, HardDrive, Palette, Info, Keyboard, Cloud, Tv, RefreshCw, Activity, CheckCircle2, Heart, Github, Scale, Volume2, Sun, Moon, Database, ShieldCheck, ExternalLink, Sparkles, ListMusic, X, DownloadCloud, LoaderCircle, Bell, MonitorUp, SlidersHorizontal, MessageSquareText, Rocket, FolderOpen, Download, Music2, Type, Eraser, Save, Gauge } from 'lucide-vue-next'
import { api, isTauri, listen } from '@/api'
import { useLibraryStore } from '@/stores/library'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'
import { formatVideoResumeTime, videoResumePositionMs } from '@/lib/videoProgress'
import { confirmOnTargetCount } from '@/lib/confirmTwoClick'
import { mergeDesktopLyricsStyle } from '@/lib/desktopLyricsStyle'
import { NETEASE_QUALITY_OPTIONS } from '@/lib/neteaseQuality'
import { isPlainEnterSubmit } from '@/lib/replySubmit'

const library = useLibraryStore()
const player = usePlayerStore()
const nav = useNavStore()
const emit = defineEmits<{ login: [provider: 'netease' | 'bilibili'] }>()
const info = ref<{ version: string; dataDir: string; platform: string; arch: string } | null>(null)
const defaultPlayer = ref<import('@/api').DefaultPlayerStatus | null>(null)
const defaultPlayerBusy = ref(false)
let defaultPlayerRefresh = 0
async function loadDefaultPlayer() { if (!isTauri()) return; try { defaultPlayer.value = await api.defaultPlayerStatus() } catch { defaultPlayer.value = null } }
/** Refresh the status after a one-click action while the user confirms in Windows Settings.
 *  Windows applies the new choices asynchronously, so poll a few times and also refresh on focus. */
let defaultPlayerPoll = 0
function scheduleDefaultPlayerRefresh() {
  window.clearTimeout(defaultPlayerRefresh); window.clearTimeout(defaultPlayerPoll)
  const poll = (left: number) => {
    defaultPlayerPoll = window.setTimeout(async () => {
      await loadDefaultPlayer()
      const d = defaultPlayer.value
      if (d && d.pendingConfirm && left > 1) poll(left - 1)
      else if (!d || !d.pendingConfirm) player.toast(d?.allDefault ? 'WPlayer 已设为全部音视频格式的默认播放器' : '已刷新默认播放器状态', d?.allDefault ? 'success' : 'info')
    }, 1800)
  }
  poll(5)
}
async function setDefaultPlayer() { if (defaultPlayerBusy.value) return; defaultPlayerBusy.value = true; try { defaultPlayer.value = await api.defaultPlayerSetDefault(); player.toast(defaultPlayer.value?.message || '已打开 Windows 默认应用确认页面', defaultPlayer.value?.needsUserConfirm ? 'info' : 'success'); if (defaultPlayer.value?.needsUserConfirm) scheduleDefaultPlayerRefresh() } catch (e) { player.toast((e as Error).message || '设置默认播放器失败', 'error') } finally { defaultPlayerBusy.value = false } }
async function registerDefaultPlayer() { if (defaultPlayerBusy.value) return; defaultPlayerBusy.value = true; try { defaultPlayer.value = await api.defaultPlayerRegister(); player.toast(defaultPlayer.value?.message || '已注册为可选播放器', 'success') } catch (e) { player.toast((e as Error).message || '注册默认播放器失败', 'error') } finally { defaultPlayerBusy.value = false } }
async function unregisterDefaultPlayer() { if (defaultPlayerBusy.value) return; const cur = defaultPlayer.value; if (cur && cur.defaultAudioCount + cur.defaultVideoCount > 0) { player.toast('当前仍被 Windows 用作默认打开方式，请先在默认应用设置中改为其他播放器，再取消注册', 'info'); return } defaultPlayerBusy.value = true; try { defaultPlayer.value = await api.defaultPlayerUnregister(); player.toast('已移除 WPlayer 的默认播放器注册', 'info') } catch (e) { player.toast((e as Error).message || '取消注册失败', 'error') } finally { defaultPlayerBusy.value = false } }
async function openDefaultAppSettings() { try { await api.defaultPlayerOpenSettings() } catch (e) { player.toast((e as Error).message || '无法打开 Windows 默认应用设置', 'error') } }
const defaultPlayerRemaining = computed(() => { const d = defaultPlayer.value; return d ? Math.max(0, d.audioTotal + d.videoTotal - d.defaultAudioCount - d.defaultVideoCount) : 0 })
const defaultPlayerTotal = computed(() => { const d = defaultPlayer.value; return d ? d.audioTotal + d.videoTotal : 0 })
const defaultPlayerDone = computed(() => { const d = defaultPlayer.value; return d ? Math.min(defaultPlayerTotal.value, d.defaultAudioCount + d.defaultVideoCount) : 0 })
const defaultPlayerPercent = computed(() => defaultPlayerTotal.value > 0 ? Math.round((defaultPlayerDone.value / defaultPlayerTotal.value) * 100) : 0)
const defaultPlayerPendingAudio = computed(() => defaultPlayer.value?.pendingAudioExts ?? [])
const defaultPlayerPendingVideo = computed(() => defaultPlayer.value?.pendingVideoExts ?? [])
const manualPath = ref('')
const downloadDir = ref('')
const cacheDir = ref('')
const dirMsg = ref('')
const dlBusy = ref(false)
const DL_STYLE_DEFAULT = { opacity: 1, scale: 1, translation: true, accent: '#3ef0c8', accentB: '#9d7bff', accentCustom: false, accentBCustom: false, bg: 'transparent', bgColor: '#0a0e1e', showNext: true, stroke: true, bold: true }
const dlStyle = ref({ ...DL_STYLE_DEFAULT })
async function loadDirs() { if (!isTauri()) return; try { downloadDir.value = await api.neDownloadDirGet(); cacheDir.value = await api.audioCacheGetDir() } catch { /* ignore */ } }
async function pickDownloadDir() { if (!isTauri()) return; try { const d = await api.neDownloadPickDir(); if (d) { downloadDir.value = await api.neDownloadDirSet(d); dirMsg.value = '下载目录已设置为 ' + downloadDir.value } } catch (e) { dirMsg.value = (e as Error).message || '设置下载目录失败' } }
async function applyDownloadDir(dir: string) { if (dlBusy.value || !isTauri()) return; dlBusy.value = true; try { downloadDir.value = await api.neDownloadDirSet(dir.trim()); dirMsg.value = dir.trim() ? '下载目录已设置为 ' + downloadDir.value : '已恢复默认下载目录：' + downloadDir.value } catch (e) { dirMsg.value = (e as Error).message || '设置下载目录失败' } finally { dlBusy.value = false } }
async function pickCacheDir() { if (!isTauri()) return; try { const d = await api.pickFolder(); if (d) { cacheDir.value = await api.audioCacheSetDir(d); dirMsg.value = '音频缓存目录已设置为 ' + cacheDir.value } } catch (e) { dirMsg.value = (e as Error).message || '设置缓存目录失败' } }
async function applyCacheDir(dir: string) { if (dlBusy.value || !isTauri()) return; dlBusy.value = true; try { cacheDir.value = await api.audioCacheSetDir(dir.trim()); dirMsg.value = dir.trim() ? '音频缓存目录已设置为 ' + cacheDir.value : '已恢复默认缓存目录：' + cacheDir.value } catch (e) { dirMsg.value = (e as Error).message || '设置缓存目录失败' } finally { dlBusy.value = false } }
async function resetCacheDir() { await applyCacheDir('') }
function saveLyricsStyle() { try { const style = { ...dlStyle.value }; localStorage.setItem('wplayer.desktopLyricsStyle', JSON.stringify(style)); if (isTauri()) { void api.lyricsWindowSaveState(style as any).catch(() => {}); void api.lyricsBroadcast({ style } as any).catch(() => {}) } player.toast('桌面歌词样式已保存', 'success') } catch { /* ignore */ } }
function resetLyricsStyle() { dlStyle.value = { ...DL_STYLE_DEFAULT }; saveLyricsStyle() }
function setDlAccent(which: 'accent' | 'accentB', value: string) {
  dlStyle.value = which === 'accent' ? { ...dlStyle.value, accent: value, accentCustom: true } : { ...dlStyle.value, accentB: value, accentBCustom: true }
}
let stopLyricsStyleListener: (() => void) | null = null
/** Reload the live style when this keep-alive view is revisited or the desktop-lyrics window saves edits. */
async function loadLyricsStyle() {
  let next = { ...DL_STYLE_DEFAULT }
  try { const raw = localStorage.getItem('wplayer.desktopLyricsStyle'); if (raw) next = mergeDesktopLyricsStyle(next, JSON.parse(raw)) } catch { /* ignore */ }
  try { if (isTauri()) { const saved = await api.lyricsWindowReadState(); if (saved && Object.keys(saved).length) next = mergeDesktopLyricsStyle(next, saved) } } catch { /* ignore */ }
  dlStyle.value = next
}
async function listenLyricsStyle() {
  if (!isTauri() || stopLyricsStyleListener) return
  try {
    stopLyricsStyleListener = await listen<any>('lyrics://state', (payload) => {
      // api.listen already unwraps the Tauri event payload; playback broadcasts have no `style` field.
      const patch = payload?.style
      if (patch && typeof patch === 'object') dlStyle.value = mergeDesktopLyricsStyle(dlStyle.value, patch)
    })
  } catch { /* listener is best-effort; onActivated still reloads persisted style */ }
}

const activeSection = ref<'library' | 'accounts' | 'appearance' | 'downloads' | 'shortcuts' | 'about'>('library')
// A two-click confirmation is only valid while its target section stays on screen.
watch(activeSection, (section) => { if (section !== 'library') resetBookmarkConfirm() })
watch(() => nav.settingsSectionSeed, () => { if (nav.view !== 'settings') return; const sec = nav.consumeSettingsSectionRequest(); if (sec) { activeSection.value = sec as typeof activeSection.value; if (sec === 'about') scrollToUpdateCard() } }, { immediate: true })
const qualities = NETEASE_QUALITY_OPTIONS
// Video quality / hardware acceleration preferences shared with VideoStage and BangumiView via localStorage.
import { BILI_QUALITY_CAPS, biliQualityCapLabel, normalizeBiliQualityCap, readBiliQualityCap } from '@/lib/biliQualityCap'
import { VIDEO_DECODE_MODES, VIDEO_DECODE_STORAGE_KEY, readVideoDecodeMode, videoDecodeLabel } from '@/lib/videoDecode'
import { hasKnownQualityCapTarget, mayRequireQualityDowngrade, qualityCapFeedback } from '@/lib/qualityCapTarget'
// SettingsView is kept alive by App.vue, so mirror the player store's single source of truth reactively:
// a cap changed from the video stage updates this select and the effective-config summary immediately.
const biliCap = computed({ get: () => player.biliMaxQn, set: (v: number) => { player.biliMaxQn = normalizeBiliQualityCap(v) } })
async function setBiliCap(v: number) {
  // One store-owned save/reconcile path. Do not write the cap twice: updateBiliQualityCap saves immediately and returns the normalized ceiling.
  const normalized = normalizeBiliQualityCap(v)
  const label = normalized ? biliQualityCapLabel(normalized) : ''
  // While an automatic downgrade owns the surface (fetching, native open pending or recovery), mpvActive is intentionally false; still hand the newest cap to the store so it can invalidate the stale plan.
  if (!player.biliCapLiveFollowup || !player.current || player.current.source !== 'bilibili') {
    const saved = player.setBiliQualityCap(normalized)
    player.toast(saved ? '清晰度上限已保存为 ' + biliQualityCapLabel(saved) + '；下一次开播或手动选档时生效' : '已取消清晰度上限；下一次开播或手动选档时可选择实际送达的更高档位', 'success')
    return
  }
  const mayDowngrade = mayRequireQualityDowngrade(normalized, player.qualityQn)
  if (!mayDowngrade) {
    const feedback = qualityCapFeedback({ previousCap: player.biliMaxQn, nextCap: normalized, currentQn: player.qualityQn, targetKnown: false, savedLabel: label })
  player.toast(feedback.text, feedback.kind)
    // Raising or clearing the cap normally needs no switch, but it must still reach the store so an automatic downgrade already fetching or awaiting its native reply is invalidated.
    try { await player.updateBiliQualityCap(normalized) } catch { /* Current-request errors are handled by setBilibiliQuality. */ }
    return
  }
  const targetKnown = hasKnownQualityCapTarget(player.qualities, normalized, player.qualityQn)
  if (!targetKnown) {
    // Before the actual target is known, neither promise an automatic downgrade nor an unchanged stream.
    player.toast('清晰度上限已保存为 ' + label + '；正在按上限检查当前视频…', 'info')
    try { await player.updateBiliQualityCap(normalized) } catch { /* Current-request errors are handled by setBilibiliQuality. */ }
    return
  }
  player.toast('清晰度上限已设为 ' + label + '，正在切换到上限内的清晰度…', 'success')
  try { await player.updateBiliQualityCap(normalized) } catch { /* Current-request errors are handled by setBilibiliQuality. */ }
}

const decodeMode = ref(readVideoDecodeMode())
async function setDecodeMode(v: string) { const ok = await player.setVideoDecodeMode(v, { report: true }); if (ok) decodeMode.value = player.videoDecodeMode }
const syncMode = ref(player.videoSyncMode)
// SettingsView stays alive (keep-alive): if the user changes decode/sync from the video stage popover,
// the selects and effective-config summary here follow the store immediately.
watch(() => [player.videoDecodeMode, player.videoSyncMode], () => { decodeMode.value = player.videoDecodeMode; syncMode.value = player.videoSyncMode })
const SYNC_LABELS: Record<string, string> = { 'display-resample': '显示同步重采样（默认，高帧率帧步调同步显示器）', 'display-resample-desync': '显示同步（允许时钟漂移）', 'audio': '音频为主（不追显示刷新，省电/低干扰）' }
// On-demand native mpv diagnostics (decode backend fallback reasons, VO warnings) for troubleshooting 4K/8K playback.
import { diagHeadline, summarizeDiagLines } from '@/lib/mpvDiagnostics'
import { biliClarityHeadline, biliClarityReportLines } from '@/lib/biliStreamReport'
const diag = ref<any>(null)
const biliDiag = computed(() => player.biliStreamDiag)
const biliDiagLines = computed(() => (biliDiag.value ? biliClarityReportLines(biliDiag.value) : []))
const diagBusy = ref(false)
const diagError = ref('')
async function loadMpvDiag() { if (!isTauri() || !api.mpvDiag) { diagError.value = '仅在桌面端可读取原生播放器诊断'; return } diagBusy.value = true; diagError.value = ''; try { diag.value = await api.mpvDiag() } catch (e) { diagError.value = (e as Error).message || '读取诊断失败' } finally { diagBusy.value = false } }
function syncLabel(v: string): string { return SYNC_LABELS[v] ?? v }
async function setSyncMode(v: string) { const ok = await player.setVideoSyncMode(v); if (ok) { syncMode.value = player.videoSyncMode; player.toast('显示同步偏好已更新', 'success') } }
// NetEase audio quality lives in the player store so Settings and the cached NetEase page stay in sync both ways.
const quality = computed(() => player.neteaseQuality)
const theme = computed(() => nav.theme)
import { useUpdaterStore } from '@/stores/updater'
import { downloadLabel, formatBytes, updateAssetLabel, updatePublishedText, updateSourceLabel, updateStatusDetail, updateStatusTitle } from '@/lib/updater'
const updater = useUpdaterStore()
const updateCardRef = ref<HTMLElement | null>(null)
function scrollToUpdateCard() { window.setTimeout(() => { updateCardRef.value?.scrollIntoView({ block: 'center', behavior: 'smooth' }) }, 120) }
const updateBusy = computed(() => updater.checking || !!updater.download?.active)
async function doCheckUpdate() {
  if (!isTauri()) { player.toast('检查更新仅在桌面端可用', 'info'); return }
  const info = await updater.check(false)
  if (info?.error) player.toast(info.error, 'error')
  else if (info?.hasUpdate) player.toast(`发现新版本 v${info.latest}，可在此直接下载安装包`, 'success')
  else if (info?.latest) player.toast(`当前已是最新版本 v${info.latest}`, 'info')
}
async function downloadUpdate() {
  if (!updater.info?.assetUrl) { const url = updater.info?.url; if (url) void api.openExternal(url).catch(() => {}); return }
  const started = await updater.startDownload()
  if (started) player.toast('已开始下载更新安装包，可继续使用播放器', 'info')
  else if (updater.download?.error) player.toast(updater.download.error, 'error')
}
async function cancelUpdateDownload() { await updater.cancelDownload(); player.toast('已请求取消下载', 'info') }
async function openDownloadedInstaller(reveal = false) { try { await updater.openDownloaded(reveal); if (!reveal) player.toast('已调用安装程序，请按安装向导完成更新', 'info') } catch (e) { player.toast((e as Error).message || '无法打开更新安装包', 'error') } }
function openReleasePage() { const url = updater.info?.url; if (url) void api.openExternal(url).catch(() => {}) }
const updateTitle = computed(() => { const cur = updater.info?.current || info.value?.version; return `${cur ? '当前版本 v' + cur + ' · ' : ''}${updateStatusTitle(updater.info, updater.checking)}`.trim() })
const updateNotesLines = computed(() => (updater.info?.notes || '').split(/\r?\n/).map(x => x.trim()).filter(Boolean).slice(0, 8))
onMounted(() => { void loadDefaultPlayer() })
// When the user switches back from Windows Settings after confirming, refresh the default-player status.
const onSettingsFocus = () => { if (activeSection.value === 'library') { void loadDefaultPlayer(); window.clearTimeout(defaultPlayerRefresh); defaultPlayerRefresh = window.setTimeout(() => { void loadDefaultPlayer() }, 900) } }
onMounted(() => { window.addEventListener('focus', onSettingsFocus) })
onMounted(async () => { if (isTauri()) { try { info.value = await api.appInfo() } catch { /* ignore */ } }
  void loadDirs()
  await loadLyricsStyle()
  void listenLyricsStyle()
})
onActivated(() => { resetBookmarkConfirm(); void loadLyricsStyle() })
onActivated(() => { if (activeSection.value === 'library') void loadDefaultPlayer() })
onBeforeUnmount(() => { resetBookmarkConfirm(); stopLyricsStyleListener?.(); stopLyricsStyleListener = null; window.removeEventListener('focus', onSettingsFocus); window.clearTimeout(defaultPlayerRefresh) })
async function persistFolders() { if (!isTauri()) return; try { const i = await api.appInfo(); await api.savePrefs({ ...i.prefs, folders: library.folders }) } catch { /* ignore */ } }
async function addFolder() { const rep = await library.addFolders(); if (rep) player.toast(`扫描完成：新增 ${rep.audioAdded} 首音乐、${rep.videoAdded} 个视频`, 'success') }
function onManualKeydown(e: KeyboardEvent) {
  // Enter that confirms an IME candidate belongs to the text composition, not to adding a library folder.
  if (!isPlainEnterSubmit(e)) return
  e.preventDefault()
  void addManual()
}
async function addManual() {
  const p = manualPath.value.trim(); if (!p) return
  if (!library.folders.includes(p)) { library.folders = [...library.folders, p]; await persistFolders() }
  manualPath.value = ''
  const rep = await library.scan(); if (rep) player.toast(`扫描完成：新增 ${rep.audioAdded} 首音乐、${rep.videoAdded} 个视频`, 'success')
}
async function removeFolder(f: string) { library.folders = library.folders.filter((x) => x !== f); await persistFolders(); player.toast('已从监视列表移除（不会删除磁盘上的文件）', 'info') }
async function rescan() { const rep = await library.scan(); if (rep) player.toast(`曲库已同步：新增 ${rep.audioAdded + rep.videoAdded}，移除 ${rep.removed}`, 'success') }
function setQuality(q: string) { player.setNeteaseQuality(q) }
function open(url: string) { void api.openExternal(url).catch(() => {}) }
const shortcuts = [
  ['Ctrl K', '唤起指令中心 / 全局搜索'], ['Space', '播放 / 暂停'], ['F', '进入或退出沉浸播放页'], ['Esc', '关闭面板 / 退出播放页'], ['M', '静音 / 取消静音'], ['Alt + → / ←', '下一首 / 上一首'], ['Ctrl + → / ←', '快进 / 快退 10 秒'], ['Alt + ↑ / ↓', '音量增大 / 减小'], ['视频中 ← / →', '后退 / 前进 5 秒'], ['双击卡片', '立即播放'], ['Alt + Shift + L', '开关桌面歌词'], ['Alt + Shift + U', '解锁 / 锁定桌面歌词'],
]
const cacheBusy = ref(false)
const cacheMsg = ref('')
// Saved video resume bookmarks (localStorage wplayer.videoProgress.v1) shown read-only here; clearing is explicit and separate from playback history.
const videoBookmarkRows = computed(() => {
  const map = player.videoProgress || {}
  return Object.entries(map)
    .map(([id, e]) => ({ id, pos: videoResumePositionMs(e, 0), rawPos: e.positionMs, dur: e.durationMs || 0, updatedAt: e.updatedAt || 0, resumable: videoResumePositionMs(e, 0) > 0 }))
    .filter((r) => r.rawPos > 0)
    .sort((a, b) => b.updatedAt - a.updatedAt)
})
const videoBookmarkQuery = ref('')
const videoBookmarkKind = ref<'all' | 'local' | 'bilibili'>('all')
const videoBookmarkLimit = ref(8)
const videoBookmarkFiltered = computed(() => {
  const q = videoBookmarkQuery.value.trim().toLowerCase()
  return videoBookmarkRows.value.filter((r) => {
    if (videoBookmarkKind.value === 'local' && !r.id.startsWith('local:')) return false
    if (videoBookmarkKind.value === 'bilibili' && !r.id.startsWith('bili')) return false
    return !q || r.id.toLowerCase().includes(q)
  })
})
const videoBookmarkShown = computed(() => videoBookmarkFiltered.value.slice(0, videoBookmarkLimit.value))
watch([videoBookmarkQuery, videoBookmarkKind], () => { videoBookmarkLimit.value = 8 })
function showMoreVideoBookmarks() { videoBookmarkLimit.value += 16 }
const videoBookmarkCount = computed(() => videoBookmarkRows.value.length)
const videoBookmarkResumable = computed(() => videoBookmarkRows.value.filter((r) => r.resumable).length)
const videoBookmarkConfirm = ref(false)
let videoBookmarkConfirmTimer = 0
watch(videoBookmarkCount, (n) => { const next = confirmOnTargetCount({ pending: videoBookmarkConfirm.value }, n); if (!next.pending && videoBookmarkConfirm.value) { videoBookmarkConfirm.value = false; window.clearTimeout(videoBookmarkConfirmTimer) } if (n === 0) { videoBookmarkQuery.value = ''; videoBookmarkKind.value = 'all'; videoBookmarkLimit.value = 8; videoBookmarkConfirm.value = false; window.clearTimeout(videoBookmarkConfirmTimer) } })
function resetBookmarkConfirm() {
  videoBookmarkConfirm.value = false
  window.clearTimeout(videoBookmarkConfirmTimer)
  videoBookmarkConfirmTimer = 0
}
function clearVideoBookmarks() {
  if (!videoBookmarkConfirm.value) {
    videoBookmarkConfirm.value = true
    window.clearTimeout(videoBookmarkConfirmTimer)
    videoBookmarkConfirmTimer = window.setTimeout(() => { videoBookmarkConfirm.value = false }, 4000)
    return
  }
  videoBookmarkConfirm.value = false; window.clearTimeout(videoBookmarkConfirmTimer)
  player.clearAllVideoProgress()
  player.toast('已清除全部视频续播进度；曲库、播放记录和当前播放不受影响', 'info')
}
function fmtBookmarkUpdated(ms: number): string {
  if (!ms) return '—'
  try { return new Date(ms).toLocaleString('zh-CN', { hour12: false, month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' }) } catch { return '—' }
}
async function clearAudioCache() {
  if (!isTauri()) return
  cacheBusy.value = true
  try { const freed = await api.audioCacheClear(); cacheMsg.value = '已清理 ' + (freed / 1048576).toFixed(1) + ' MB。' } catch (e) { cacheMsg.value = (e as Error).message || '清理失败' } finally { cacheBusy.value = false }
}
</script>

<template>
  <div class="view settings-view">
    <header class="page-head">
      <div><div class="eyebrow mono">SETTINGS & ABOUT</div><h1><Settings :size="27" /> 设置与关于</h1><p class="muted desc">WPlayer 本地优先、无遥测、开源透明。这里管理曲库目录、账号与外观。</p></div>
    </header>

    <div class="settings-layout">
      <nav class="set-nav glass">
        <button :class="{ on: activeSection === 'library' }" @click="activeSection = 'library'"><HardDrive :size="16" /> 曲库目录</button>
        <button :class="{ on: activeSection === 'accounts' }" @click="activeSection = 'accounts'"><Cloud :size="16" /> 账号与音源</button>
        <button :class="{ on: activeSection === 'appearance' }" @click="activeSection = 'appearance'"><Palette :size="16" /> 外观与主题</button>
        <button :class="{ on: activeSection === 'shortcuts' }" @click="activeSection = 'shortcuts'"><Keyboard :size="16" /> 快捷键</button>
        <button :class="{ on: activeSection === 'downloads' }" @click="activeSection = 'downloads'"><Download :size="16" /> 下载与歌词</button>
        <button :class="{ on: activeSection === 'about' }" @click="activeSection = 'about'"><Info :size="16" /> 关于 WPlayer</button>
      </nav>

      <div class="set-content">
        <!-- Library -->
        <section v-if="activeSection === 'library'" class="glass set-card fade-up">
          <h2><HardDrive :size="19" /> 曲库目录</h2>
          <p class="muted">WPlayer 会递归扫描这些文件夹中的音频与视频，读取标签与内嵌封面并存入本地 SQLite 数据库。文件只读，不会被修改或上传。</p>
          <div class="folder-list">
            <div v-for="f in library.folders" :key="f" class="folder-item"><HardDrive :size="15" /><span class="mono ellipsis grow" :title="f">{{ f }}</span><button class="icon-btn" title="移除" @click="removeFolder(f)"><X :size="15" /></button></div>
            <div v-if="!library.folders.length" class="muted no-folder">尚未添加任何目录</div>
          </div>
          <div class="row gap-8 wrap">
            <button class="btn primary" @click="addFolder"><FolderPlus :size="15" /> 选择文件夹并扫描</button>
            <button class="btn" @click="rescan"><RefreshCw :size="15" /> 重新扫描全部</button>
          </div>
          <div class="manual"><input v-model="manualPath" class="input" placeholder="或直接粘贴文件夹路径，例如 D:\Music" @keydown.enter="onManualKeydown" /><button class="btn" @click="addManual">添加路径</button></div>
          <div class="stats-row">
            <div class="stat-box"><b class="mono">{{ library.tracks.length }}</b><span>首音乐</span></div>
            <div class="stat-box"><b class="mono">{{ library.videos.length }}</b><span>个视频</span></div>
            <div class="stat-box"><b class="mono">{{ library.albums.length }}</b><span>张专辑</span></div>
            <div class="stat-box"><b class="mono">{{ library.artists.length }}</b><span>位艺术家</span></div>
          </div>
          <div class="default-player-box glass">
            <div class="dp-main">
              <div class="acct-title">默认音乐与视频播放器</div>
              <div class="muted acct-desc">{{ defaultPlayer?.message || '在 Windows 中把 WPlayer 注册为可选的默认音视频播放器。' }}</div>
              <div v-if="defaultPlayer?.supported" class="dp-meta muted">
                <div class="dp-stats">
                  <span class="dp-stat"><b class="mono">{{ defaultPlayer.defaultAudioCount }}/{{ defaultPlayer.audioTotal }}</b> 音频默认</span>
                  <span class="dp-stat"><b class="mono">{{ defaultPlayer.defaultVideoCount }}/{{ defaultPlayer.videoTotal }}</b> 视频默认</span>
                  <span class="dp-stat"><b class="mono">{{ defaultPlayerDone }}/{{ defaultPlayerTotal }}</b> 总进度</span>
                  <span class="chip" :class="defaultPlayerRemaining === 0 ? '' : 'amber'">{{ defaultPlayerRemaining === 0 ? '已全部设为默认' : '还需确认 ' + defaultPlayerRemaining + ' 项' }}</span>
                </div>
                <div class="dp-progress" role="progressbar" :aria-valuemin="0" :aria-valuemax="defaultPlayerTotal" :aria-valuenow="defaultPlayerDone" :aria-label="'默认播放器设置进度 ' + defaultPlayerPercent + '%'"><div class="dp-progress-fill" :style="{ width: defaultPlayerPercent + '%' }"></div></div>
                <span>支持 {{ defaultPlayer.audioTotal }} 种音频扩展与 {{ defaultPlayer.videoTotal }} 种视频扩展（.mp3 .flac .mp4 .mkv 等）</span>
                <span v-if="defaultPlayerPendingAudio.length" class="dp-pending">待确认音频：<code class="mono">{{ defaultPlayerPendingAudio.join(' ') }}</code></span>
                <span v-if="defaultPlayerPendingVideo.length" class="dp-pending">待确认视频：<code class="mono">{{ defaultPlayerPendingVideo.join(' ') }}</code></span>
                <span v-if="defaultPlayer.registered">当前打开命令：<code class="mono">{{ defaultPlayer.exe }}</code></span>
                <span v-else-if="defaultPlayer.pointsToCurrent === false">打开命令未指向当前程序，请点击「重新注册 / 更新命令」</span>
              </div>
              <div class="muted small dp-note">点击「一键设为默认播放器」会先自动注册并修正 WPlayer 的 ProgId、打开命令与「打开方式」条目，再尝试由系统设置默认；若 Windows 要求确认，会自动打开默认应用中的 WPlayer 专属页面，请点击「设为默认」。Windows 11 禁止应用绕过用户确认改写受保护的默认应用哈希，从系统页面返回后这里会自动刷新结果。</div>
            </div>
            <div class="dp-actions">
              <button class="btn sm primary" :disabled="defaultPlayerBusy || !defaultPlayer?.supported" @click="setDefaultPlayer"><LoaderCircle v-if="defaultPlayerBusy" :size="14" class="spin" /><Sparkles v-else :size="14" /> {{ defaultPlayerRemaining === 0 && defaultPlayer?.registered ? '已全部设为默认 · 重新校验' : (defaultPlayerRemaining < defaultPlayerTotal ? '继续设为默认播放器' : '一键设为默认播放器') }}</button>
              <button class="btn sm" :disabled="defaultPlayerBusy || !defaultPlayer?.supported" @click="registerDefaultPlayer"><LoaderCircle v-if="defaultPlayerBusy" :size="14" class="spin" /><Save v-else :size="14" /> {{ defaultPlayer?.registered ? '重新注册 / 更新命令' : '注册为可选播放器' }}</button>
              <button class="btn sm" :disabled="!defaultPlayer?.supported" @click="openDefaultAppSettings"><ExternalLink :size="14" /> 打开 Windows 默认应用设置</button>
              <button v-if="defaultPlayer?.registered" class="btn sm" :disabled="defaultPlayerBusy || (defaultPlayer.defaultAudioCount + defaultPlayer.defaultVideoCount > 0)" :title="(defaultPlayer.defaultAudioCount + defaultPlayer.defaultVideoCount > 0) ? '当前仍被 Windows 用作默认打开方式，请先在默认应用设置中改为其他播放器' : '移除 WPlayer 的可选播放器注册'" @click="unregisterDefaultPlayer"><Trash2 :size="14" /> 取消注册</button>
            </div>
          </div>
          <div class="video-bookmarks">
            <div class="vb-head">
              <div><h3>视频续播进度</h3><p class="muted">仅保存在本机浏览器存储中（键 wplayer.videoProgress.v1）。达到 10 秒且未进入末尾 30 秒或最后 2% 的视频会显示续播徽标，点击卡片从书签位置继续播放；已看完或从头播会清除对应书签。这里只列出当前已有的书签，不包含曲库音频播放记录。</p></div>
              <div class="vb-actions"><span class="chip">{{ videoBookmarkCount }} 条记录 · {{ videoBookmarkResumable }} 条可续播</span><button class="btn sm" :class="{ danger: videoBookmarkConfirm }" :disabled="!videoBookmarkCount" @click="clearVideoBookmarks">{{ videoBookmarkConfirm ? '再次点击确认清除全部' : '清除视频续播进度' }}</button></div>
            </div>
            <div v-if="videoBookmarkRows.length" class="vb-tools">
              <input v-model="videoBookmarkQuery" class="input vb-search" placeholder="筛选续播记录：按媒体 id，例如 local: 或 bili:" aria-label="筛选续播记录" spellcheck="false" />
              <div class="vb-kind"><button :class="{ on: videoBookmarkKind === 'all' }" @click="videoBookmarkKind = 'all'">全部</button><button :class="{ on: videoBookmarkKind === 'local' }" @click="videoBookmarkKind = 'local'">本地</button><button :class="{ on: videoBookmarkKind === 'bilibili' }" @click="videoBookmarkKind = 'bilibili'">B站</button></div>
              <span class="muted vb-match">{{ videoBookmarkFiltered.length }} / {{ videoBookmarkCount }} 条</span>
            </div>
            <div v-if="videoBookmarkFiltered.length" class="vb-list">
              <div v-for="r in videoBookmarkShown" :key="r.id" class="vb-row">
                <span class="mono vb-id ellipsis" :title="r.id">{{ r.id }}</span>
                <span class="mono vb-time">{{ formatVideoResumeTime(r.rawPos) }}<template v-if="r.dur > 0"> / {{ formatVideoResumeTime(r.dur) }}</template></span>
                <span class="chip" :class="{ on: r.resumable }">{{ r.resumable ? '可续播' : '不满足续播阈值' }}</span>
                <span class="muted mono vb-updated">{{ fmtBookmarkUpdated(r.updatedAt) }}</span>
              </div>
              <div v-if="videoBookmarkFiltered.length > videoBookmarkShown.length" class="vb-more-row"><span class="muted vb-more">已显示 {{ videoBookmarkShown.length }} / {{ videoBookmarkFiltered.length }} 条，按最近更新排序。</span><button class="btn sm" @click="showMoreVideoBookmarks">显示更多</button></div>
            </div>
            <div v-else-if="videoBookmarkRows.length" class="muted vb-empty">没有匹配当前筛选的续播记录。<button class="btn sm vb-clear-filter" @click="videoBookmarkQuery = ''; videoBookmarkKind = 'all'">清除筛选</button></div>
            <div v-else class="muted vb-empty">还没有保存的视频续播进度。</div>
          </div>
        </section>

        <!-- Accounts -->
        <section v-else-if="activeSection === 'accounts'" class="glass set-card fade-up">
          <h2><Cloud :size="19" /> 账号与在线音源</h2>
          <p class="muted">在线功能通过各平台公开接口提供，登录凭据仅保存在本机系统凭据库（Windows Credential Manager / macOS Keychain / Secret Service）。</p>
          <div class="acct-row">
            <div class="acct-icon rose"><Cloud :size="22" /></div>
            <div class="grow"><div class="acct-title">网易云音乐</div><div class="muted acct-desc">{{ library.neteaseAccount ? '已登录 · ' + library.neteaseAccount.nickname + ' · UID ' + library.neteaseAccount.uid : '未登录 · 游客可使用搜索、榜单、歌单、歌词与试听' }}</div></div>
            <button v-if="!library.neteaseAccount" class="btn primary sm" @click="emit('login', 'netease')">登录</button>
            <span v-else class="chip"><CheckCircle2 :size="12" /> 已连接</span>
          </div>
          <div class="acct-row">
            <div class="acct-icon cyan"><Tv :size="22" /></div>
            <div class="grow"><div class="acct-title">哔哩哔哩</div><div class="muted acct-desc">{{ library.biliNav?.loggedIn ? '已登录 · ' + library.biliNav.uname + ' · Lv.' + library.biliNav.level : '未登录 · 游客可浏览热门、排行榜与搜索，弹幕可匿名获取' }}</div></div>
            <button v-if="!library.biliNav?.loggedIn" class="btn primary sm bili" @click="emit('login', 'bilibili')">登录</button>
            <span v-else class="chip"><CheckCircle2 :size="12" /> 已连接</span>
          </div>
<div class="quality-row"><div class="grow"><div class="acct-title">网易云音质偏好</div><div class="muted acct-desc">实际可用音质取决于你的账号等级与歌曲版权</div></div><select :value="quality" class="select" @change="setQuality(($event.target as HTMLSelectElement).value)"><option v-for="q in qualities" :key="q.v" :value="q.v">{{ q.l }}</option></select></div>
          <h3 class="sub-h">视频清晰度与帧率 / 硬件加速</h3>
          <div class="quality-row"><div class="grow"><div class="acct-title">B 站清晰度上限</div><div class="muted acct-desc">限制自动选择与手动切换的最高清晰度；默认不限制，按接口实际送达的最高档位选择（含 4K/8K 等）。与播放页清晰度面板共享同一设置。</div></div><select v-model="biliCap" class="select" @change="setBiliCap(Number(($event.target as HTMLSelectElement).value))"><option v-for="c in BILI_QUALITY_CAPS" :key="c.v" :value="c.v">{{ c.l }}</option></select></div>
          <div class="quality-row"><div class="grow"><div class="acct-title">原生视频硬件解码方式</div><div class="muted acct-desc">{{ VIDEO_DECODE_MODES.find((m) => m.value === decodeMode)?.hint }}。对本地视频与 B 站视频同时生效，修改后立即作用于正在播放的视频并持久保存；支持硬解的编码优先走 GPU，不支持的编码由 mpv 自动回退 CPU 软解。</div></div><select class="select" :value="decodeMode" @change="setDecodeMode(($event.target as HTMLSelectElement).value)"><option v-for="m in VIDEO_DECODE_MODES" :key="m.value" :value="m.value">{{ m.label }}</option></select></div>
          <div class="quality-row"><div class="grow"><div class="acct-title">显示同步 / 帧率步调</div><div class="muted acct-desc">默认启用「显示同步重采样」，让 60/120 fps 高帧率视频的帧步调跟随显示器刷新率，实测可减少显示输出丢帧；若出现音画不同步或明显卡顿可切回「音频为主」。</div></div><select class="select" :value="syncMode" @change="setSyncMode(($event.target as HTMLSelectElement).value)"><option v-for="(label, val) in SYNC_LABELS" :key="val" :value="val">{{ label }}</option></select></div>
          <div class="quality-row"><div class="grow"><div class="acct-title">当前有效配置</div><div class="muted acct-desc">清晰度上限：{{ biliQualityCapLabel(biliCap) }} · 硬件解码：{{ videoDecodeLabel(decodeMode) }} · 显示同步：{{ syncLabel(syncMode) }}。实际生效的解码器以视频舞台底部状态栏为准。</div></div></div>
          <div class="diag-box glass bili-diag">
            <div class="acct-title"><Gauge :size="15" /> 最近一次 B 站取流诊断</div>
            <template v-if="biliDiag">
              <div class="diag-headline">{{ biliClarityHeadline(biliDiag) }}</div>
              <div v-for="(ln, i) in biliDiagLines" :key="i" class="muted diag-note">{{ ln }}</div>
            </template>
            <div v-else class="muted diag-note">还没有 B 站播放记录。打开任意 B 站视频后，这里会列出本次接口实际送达的档位、正在播放的分辨率，以及为何没有取到 4K/HDR/8K 等更高档位（例如上限、未登录或账号权益不足）。</div>
          </div>
          <div class="diag-box glass">
            <div class="row gap-8" style="justify-content:space-between;flex-wrap:wrap"><div class="acct-title"><Activity :size="15" /> 视频播放诊断（最近打开的文件）</div><div class="row gap-8"><button class="btn sm" :disabled="diagBusy" @click="loadMpvDiag"><LoaderCircle v-if="diagBusy" :size="13" class="spin" /><RefreshCw v-else :size="13" /> {{ diagBusy ? '读取中…' : (diag ? '刷新诊断' : '查看当前解码状态与日志') }}</button></div></div>
            <div v-if="diagError" class="muted diag-note">{{ diagError }}</div>
            <template v-else-if="diag">
              <div class="diag-headline">{{ diagHeadline(diag) }}</div>
              <div class="muted diag-note">请求 hwdec：{{ diag.hwdec || '—' }} · 实际解码：{{ diag.hwdecCurrent || '—' }} · video-sync：{{ diag.videoSync || '—' }} · 输出：{{ diag.vo || '—' }} · 解码丢帧 {{ diag.decoderDrops }} / 显示丢帧 {{ diag.voDrops }}</div>
              <div class="muted diag-note">最近 mpv 日志共 {{ diag.lines.length }} 行，筛选出与解码/VO/错误相关的最近 {{ summarizeDiagLines(diag.lines).length }} 行（用于查看硬解选用或回退软解的原因）。</div>
              <pre v-if="summarizeDiagLines(diag.lines).length" class="diag-log mono">{{ summarizeDiagLines(diag.lines).join('\n') }}</pre>
              <div v-else class="muted diag-note">最近日志中没有与解码/VO/错误相关的行。</div>
            </template>
            <div v-else class="muted diag-note">播放视频后点击上方按钮，可查看当前实际使用的解码后端（如 d3d11va、d3d11va-copy、no 软解）、是否启用显示同步、分辨率/帧率/丢帧，以及与硬解/回退相关的最近 mpv 日志。诊断数据仅在内存中保留最近约 400 行，不会上传或写入磁盘。</div>
          </div>
          <div class="note glass"><ShieldCheck :size="16" /><div><b>合规声明</b><p class="muted">WPlayer 仅播放当前账号与接口正常返回的内容，不提供付费墙绕过、版权规避或 DRM 破解。在线平台接口可能随时调整，若遇风控请稍后重试或使用本地曲库。</p></div></div>
        </section>

        <!-- Appearance -->
        <section v-else-if="activeSection === 'appearance'" class="glass set-card fade-up">
          <h2><Palette :size="19" /> 外观与主题</h2>
          <p class="muted">极光声场 Aurora Glass 以深空墨色为底，随当前封面实时提取主色，驱动背景极光、按钮与歌词光晕。</p>
          <div class="theme-cards">
            <button class="theme-card" :class="{ on: theme === 'dark' }" @click="theme === 'light' && nav.toggleTheme()"><div class="theme-preview dark"><span></span><i></i></div><div class="row gap-8"><Moon :size="15" /><b>极夜</b><span class="muted">深空墨色 · 极光霓虹</span></div></button>
            <button class="theme-card" :class="{ on: theme === 'light' }" @click="theme === 'dark' && nav.toggleTheme()"><div class="theme-preview light"><span></span><i></i></div><div class="row gap-8"><Sun :size="15" /><b>晨光</b><span class="muted">柔白雾面 · 清晨极光</span></div></button>
          </div>
          <div class="swatches"><span class="muted">当前动态色板</span><i :style="{ background: player.palette.a }" title="主极光色"></i><i :style="{ background: player.palette.b }" title="副极光色"></i><i :style="{ background: player.palette.c }" title="点缀色"></i><span class="mono muted small">{{ player.palette.a }} · {{ player.palette.b }} · {{ player.palette.c }}</span></div>
          <div class="setting-row"><Volume2 :size="17" /><div class="grow"><div class="acct-title">播放音量</div><div class="muted acct-desc">{{ Math.round(player.volume * 100) }}%</div></div><input type="range" min="0" max="1" step="0.01" :value="player.volume" @input="player.setVolume(Number(($event.target as HTMLInputElement).value))" /></div>
        </section>

        <!-- Downloads & Desktop Lyrics -->
        <section v-else-if="activeSection === 'downloads'" class="glass set-card fade-up">
          <h2><Download :size="19" /> 下载与桌面歌词</h2>
          <p class="muted">网易云歌曲（单曲与歌单批量）下载到下方目录，每个音频会同时保存同名 .lrc 歌词文件。</p>
          <h3 class="sub-h">网易云下载目录</h3>
          <div class="dir-box glass">
            <FolderOpen :size="16" />
            <input class="dir-input mono" :value="downloadDir" placeholder="默认：应用数据目录/downloads/netease" spellcheck="false" @change="applyDownloadDir(($event.target as HTMLInputElement).value)" />
            <button class="btn sm primary" :disabled="dlBusy" @click="pickDownloadDir"><FolderOpen :size="13" /> 选择文件夹</button>
            <button class="btn sm" :disabled="dlBusy" @click="applyDownloadDir(downloadDir)"><Save :size="13" /> 保存</button>
            <button class="btn sm" :disabled="dlBusy" title="恢复默认下载目录" @click="applyDownloadDir('')"><Eraser :size="13" /> 默认</button>
          </div>
          <div class="muted small" style="margin:6px 4px 14px">可以直接粘贴任意文件夹路径（例如 D:\Music\WPlayer）后按回车或点「保存」；目录不存在时会自动创建。{{ dirMsg }}</div>
          <h3 class="sub-h">音频播放缓存目录</h3>
          <div class="dir-box glass">
            <Database :size="16" />
            <input class="dir-input mono" :value="cacheDir" placeholder="默认：应用数据目录/audio-cache" spellcheck="false" @change="applyCacheDir(($event.target as HTMLInputElement).value)" />
            <button class="btn sm" :disabled="dlBusy" @click="pickCacheDir"><FolderOpen :size="13" /> 选择文件夹</button>
            <button class="btn sm" :disabled="dlBusy" @click="resetCacheDir"><Eraser :size="13" /> 默认</button>
            <button class="btn sm" :disabled="dlBusy" @click="applyCacheDir(cacheDir)"><Save :size="13" /> 保存</button>
          </div>
          <div class="muted small" style="margin:6px 4px 14px">在线歌曲首次播放时会缓存到该目录，之后拖动进度、重新播放都从本地读取。</div>
          <h3 class="sub-h">桌面歌词样式</h3>
          <div class="dl-style-box glass">
            <div class="dl-style-row"><span>背景</span><div class="seg"><button :class="{ on: dlStyle.bg === 'transparent' }" @click="dlStyle.bg = 'transparent'">完全透明（默认）</button><button :class="{ on: dlStyle.bg === 'glass' }" @click="dlStyle.bg = 'glass'">毛玻璃卡片</button><button :class="{ on: dlStyle.bg === 'solid' }" @click="dlStyle.bg = 'solid'">纯色卡片</button></div></div>
            <label v-if="dlStyle.bg === 'solid'" class="dl-style-row"><span>卡片颜色</span><input type="color" v-model="dlStyle.bgColor" /></label>
            <label class="dl-style-row"><span>文字不透明度 <b>{{ Math.round(dlStyle.opacity * 100) }}%</b></span><input type="range" min="0.25" max="1" step="0.05" v-model.number="dlStyle.opacity" /></label>
            <label class="dl-style-row"><span>字号缩放 <b>{{ Math.round(dlStyle.scale * 100) }}%</b></span><input type="range" min="0.6" max="1.8" step="0.05" v-model.number="dlStyle.scale" /></label>
            <label class="dl-style-row"><span>主色（渐变尾色）</span><input type="color" :value="dlStyle.accent" @input="setDlAccent('accent', ($event.target as HTMLInputElement).value)" /></label>
            <label class="dl-style-row"><span>辅色</span><input type="color" :value="dlStyle.accentB" @input="setDlAccent('accentB', ($event.target as HTMLInputElement).value)" /></label>
            <div class="dl-style-checks"><label><input type="checkbox" v-model="dlStyle.translation" /> 显示翻译</label><label><input type="checkbox" v-model="dlStyle.showNext" /> 显示下一句</label><label><input type="checkbox" v-model="dlStyle.stroke" /> 文字描边阴影</label><label><input type="checkbox" v-model="dlStyle.bold" /> 加粗歌词</label></div>
            <div class="row gap-8 wrap" style="margin-top:8px"><button class="btn sm primary" @click="saveLyricsStyle"><Save :size="13" /> 保存并应用到桌面歌词</button><button class="btn sm" @click="resetLyricsStyle"><Eraser :size="13" /> 恢复默认</button><button class="btn sm" @click="player.toggleDesktopLyrics()"><MonitorUp :size="13" /> {{ player.lyricsWindowOpen ? '关闭桌面歌词' : '打开桌面歌词' }}</button></div>
            <div class="muted small" style="margin-top:8px">桌面歌词窗口中也可双击歌词打开同样的设置面板；锁定后鼠标穿透，可通过托盘菜单「解锁 / 锁定桌面歌词」或快捷键 Alt+Shift+U 解锁，也可在设置页直接关闭后重新打开。</div>
          </div>
        </section>

        <!-- Shortcuts -->
        <section v-else-if="activeSection === 'shortcuts'" class="glass set-card fade-up">
          <h2><Keyboard :size="19" /> 键盘快捷键</h2>
          <p class="muted">所有核心操作都可以脱离鼠标完成，像指挥家一样控制你的声场。</p>
          <div class="shortcut-grid"><div v-for="[k, d] in shortcuts" :key="k" class="sc-item"><kbd>{{ k }}</kbd><span>{{ d }}</span></div></div>
        </section>

        <!-- About -->
        <section v-else class="glass set-card fade-up">
          <div class="about-hero">
            <div class="about-logo"><span class="logo-bars"><i></i><i></i><i></i><i></i><i></i></span></div>
            <div><h2 class="about-title">WPlayer <span class="gradient-text">极光声场</span></h2><p class="muted">用 Rust 打造的统一播放器 · 本地音乐与视频 · 在线网易云 · 在线哔哩哔哩</p></div>
          </div>
          <p class="about-text">WPlayer 将三种声源收进同一个声场：本地曲库完全离线可用，网易云音乐与哔哩哔哩作为内置音源共享同一个播放队列、搜索入口与正在播放舞台。核心播放、曲库扫描、协议加密、弹幕解码与媒体代理全部由 Rust 原生实现，界面由 Tauri 2 + Vue 3 驱动。</p>
          <div class="about-grid">
            <div class="about-cell"><b>版本</b><span class="mono">v{{ info?.version ?? '0.1.0' }}</span></div>
            <div class="about-cell"><b>运行平台</b><span class="mono">{{ info?.platform ?? '—' }} / {{ info?.arch ?? '—' }}</span></div>
            <div class="about-cell"><b>技术栈</b><span>Tauri 2 · Rust · Vue 3 · TypeScript · SQLite · rodio / Symphonia</span></div>
            <div class="about-cell"><b>数据目录</b><span class="mono ellipsis" :title="info?.dataDir">{{ info?.dataDir ?? '—' }}</span></div>
            <div class="about-cell"><b>开源许可</b><span>MIT OR Apache-2.0 双许可</span></div>
            <div class="about-cell"><b>隐私</b><span>无遥测、无广告、无账号上传</span></div>
          </div>
          <h3 class="sub-h">Rust Workspace 架构</h3>
          <div class="crates">
            <div class="crate"><b>wplayer-core</b><span>跨声源统一媒体模型、歌词结构与错误类型</span></div>
            <div class="crate"><b>wplayer-audio</b><span>纯 Rust 音频引擎：rodio / Symphonia 解码输出 + FFT 实时频谱</span></div>
            <div class="crate"><b>wplayer-library</b><span>SQLite 曲库、lofty 标签与内嵌封面读取、增量扫描</span></div>
            <div class="crate"><b>wplayer-netease</b><span>基于 ncm-api-rs 的网易云适配，并融合 kaoyan-helper-next 的加密与降级经验</span></div>
            <div class="crate"><b>wplayer-bilibili</b><span>WBI 签名、DASH 取流、手写 Protobuf 弹幕解码、字幕、本地 Range 媒体代理</span></div>
            <div class="crate"><b>wplayer (src-tauri)</b><span>命令桥、凭据库、窗口与事件流</span></div>
          </div>
          <h3 class="sub-h">致谢与参考</h3>
          <p class="muted small">感谢 <a @click.prevent="open('https://github.com/SPlayer-Dev/ncm-api-rs')" href="#">ncm-api-rs</a>（WTFPL，网易云 Rust SDK）以及参考项目 <a @click.prevent="open('https://github.com/bggRGjQaUbCoE/PiliPlus')" href="#">PiliPlus</a>、<a @click.prevent="open('https://github.com/SPlayer-Dev/SPlayer')" href="#">SPlayer</a>、<a @click.prevent="open('https://github.com/qier222/YesPlayMusic')" href="#">YesPlayMusic</a>。WPlayer 未复制任何 GPL/AGPL 项目的源码或素材，仅借鉴其公开功能思路。网易云兜底传输逻辑整理自用户自有项目 kaoyan-helper-next。</p>
          <h3 id="update-title" class="sub-h">检查更新</h3>
          <div ref="updateCardRef" class="update-card glass">
            <div class="update-head">
              <div class="grow">
                <div class="acct-title">当前版本 v{{ info?.version ?? updater.info?.current ?? '0.2.3' }}<span v-if="updater.info?.latest" class="update-latest">· 发布站最新 v{{ updater.info.latest }}</span></div>
                <div class="muted acct-desc">{{ updateStatusDetail(updater.info, updater.checking) }}</div>
                <div v-if="updater.info?.latest" class="update-meta muted small">
                  <span v-if="updater.info.publishedAt">发布时间：{{ updatePublishedText(updater.info) }}</span>
                  <span v-if="updateAssetLabel(updater.info)">安装包：{{ updateAssetLabel(updater.info) }}</span>
                  <span v-if="updateSourceLabel(updater.info)">来源：{{ updateSourceLabel(updater.info) }}</span>
                </div>
              </div>
              <div class="update-actions">
                <button class="btn sm" :disabled="updateBusy" @click="doCheckUpdate"><LoaderCircle v-if="updater.checking" :size="14" class="spin" /><RefreshCw v-else :size="14" /> {{ updater.checking ? '检查中…' : '检查更新' }}</button>
                <button v-if="updater.info?.hasUpdate && updater.info?.assetUrl && !updater.download?.active && !updater.download?.done" class="btn sm primary" @click="downloadUpdate"><DownloadCloud :size="14" /> {{ updater.info.assetName ? '下载安装包' : '获取新版' }}</button>
                <button v-if="updater.download?.active" class="btn sm" @click="cancelUpdateDownload"><X :size="14" /> 取消下载</button>
                <button v-if="updater.download?.done" class="btn sm primary" @click="openDownloadedInstaller(false)"><Play :size="14" /> 运行安装包</button>
                <button v-if="updater.download?.done" class="btn sm" @click="openDownloadedInstaller(true)"><FolderOpen :size="14" /> 打开所在文件夹</button>
                <button v-else-if="updater.info?.hasUpdate" class="btn sm ghost" @click="openReleasePage"><ExternalLink :size="14" /> 打开发布页</button>
              </div>
            </div>
            <div v-if="updater.download && (updater.download.active || updater.download.done || updater.download.error || updater.download.cancelled)" class="update-download">
              <div class="update-progress-row"><span class="small">{{ downloadLabel(updater.download) }}</span><b v-if="updater.download.active" class="mono small">{{ updater.download.percent.toFixed(1) }}%</b></div>
              <div v-if="updater.download.active || updater.download.done" class="update-progress"><i :style="{ width: Math.max(updater.download.active ? 2 : 100, updater.download.percent) + '%' }"></i></div>
              <div v-if="updater.download.error" class="update-error small">{{ updater.download.error }}</div>
            </div>
            <div v-if="updateNotesLines.length" class="update-notes">
              <div class="update-notes-title small">更新说明</div>
              <div v-for="(line, i) in updateNotesLines" :key="i" class="update-note-line muted small">{{ line }}</div>
            </div>
            <div v-if="updater.info?.latest && !updater.info.hasUpdate" class="muted small update-hint">更新包由 GitHub Releases 下载；应用不会在后台静默替换你的文件，下载完成后由你确认安装。</div>
          </div>
          <h3 class="sub-h">播放缓存</h3>
          <div class="update-box glass">
            <div class="grow"><div class="acct-title">网易云在线音频缓存</div><div class="muted acct-desc">在线歌曲首次播放前会下载到本地缓存，之后离线播放、拖动进度与切歌不再依赖网络。{{ cacheMsg }}</div></div>
            <button class="btn sm" :disabled="cacheBusy" @click="clearAudioCache"><LoaderCircle v-if="cacheBusy" :size="14" class="spin" /><Trash2 v-else :size="14" /> 清理缓存</button>
          </div>
          <h3 class="sub-h">v0.1.2 新增能力</h3>
          <div class="crates"><div class="crate"><b>桌面歌词 / 任务栏歌词</b><span>独立透明置顶歌词窗，可拖动、锁定鼠标穿透、调透明度/字号；底栏与标题栏同步当前歌词</span></div><div class="crate"><b>全局媒体键</b><span>Alt+Space 播放/暂停，Alt+Shift+←/→ 上一首/下一首，Alt+Shift+L 桌面歌词，Alt+Shift+Space 停止</span></div><div class="crate"><b>10 段均衡器</b><span>Rust 音频引擎内实时 RBJ 峰值滤波，9 套预设 + 手动调节 + 前级增益</span></div><div class="crate"><b>评论中心</b><span>网易云热门/全部评论、B 站最热/最新评论分页、点赞、楼中楼回复</span></div><div class="crate"><b>B 站功能扩展</b><span>相关推荐、标签、点赞、收藏夹、关注动态、我的关注、观看历史、稍后再看</span></div><div class="crate"><b>托盘与更新</b><span>关闭窗口最小化到系统托盘、托盘菜单控制播放；GitHub Releases 检查更新</span></div></div>
          <div class="row gap-8 wrap" style="margin-top:16px"><button class="btn" @click="open('https://github.com/CalmSun/wplayer')"><Github :size="15" /> GitHub 仓库</button><button class="btn ghost" @click="open('https://github.com/CalmSun/wplayer/issues')"><ExternalLink :size="15" /> 反馈问题</button></div>
        </section>
      </div>
    </div>
  </div>
</template>

<style scoped>
.settings-view { height: 100%; overflow-y: auto; padding: 10px 30px 40px 18px; }
.page-head { margin: 6px 4px 16px; }
.eyebrow { font-family: var(--font-mono); font-size: 10.5px; letter-spacing: 0.22em; color: var(--accent-a); margin-bottom: 6px; }
.page-head h1 { margin: 0; font-size: 32px; font-weight: 760; letter-spacing: -0.025em; display: flex; align-items: center; gap: 12px; }
.desc { margin: 8px 0 0; font-size: 13px; }
.settings-layout { display: grid; grid-template-columns: 210px minmax(0, 1fr); gap: 18px; align-items: start; }
.set-nav { padding: 8px; border-radius: 22px; display: flex; flex-direction: column; gap: 2px; position: sticky; top: 0; }
.set-nav button { display: flex; align-items: center; gap: 10px; height: 42px; padding: 0 14px; border-radius: 13px; font-size: 13.5px; font-weight: 600; color: var(--text-mid); text-align: left; transition: all var(--dur-fast); }
.set-nav button:hover { background: var(--glass-1); color: var(--text-hi); }
.set-nav button.on { color: var(--text-hi); background: linear-gradient(100deg, color-mix(in srgb, var(--accent-a) 20%, transparent), color-mix(in srgb, var(--accent-b) 13%, transparent)); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent-a) 24%, transparent); }
.set-nav button.on :deep(svg) { color: var(--accent-a); }
.set-card { padding: 26px 28px; border-radius: 26px; min-height: 380px; }
.set-card h2 { margin: 0 0 8px; font-size: 21px; font-weight: 720; display: flex; align-items: center; gap: 9px; }
.set-card > p { margin: 0 0 18px; font-size: 13px; line-height: 1.75; }
.folder-list { display: flex; flex-direction: column; gap: 6px; margin-bottom: 16px; }
.folder-item { display: flex; align-items: center; gap: 10px; padding: 9px 10px 9px 14px; border-radius: 13px; background: var(--glass-1); border: 1px solid var(--glass-stroke); font-size: 12.5px; color: var(--text-mid); }
.folder-item :deep(svg) { color: var(--accent-a); flex-shrink: 0; }
.no-folder { padding: 18px; text-align: center; border: 1px dashed var(--glass-stroke-strong); border-radius: 14px; font-size: 12.5px; }
.row.wrap { flex-wrap: wrap; }
.manual { display: flex; gap: 8px; margin-top: 14px; }
.manual .input { flex: 1; user-select: text; }
.stats-row { display: grid; grid-template-columns: repeat(4, 1fr); gap: 10px; margin-top: 22px; }
.stat-box { padding: 14px; border-radius: 16px; background: var(--glass-1); border: 1px solid var(--glass-stroke); text-align: center; }
.stat-box b { display: block; font-size: 24px; font-weight: 600; color: var(--accent-a); }
.stat-box span { font-size: 12px; color: var(--text-low); }
.acct-row, .quality-row { display: flex; align-items: center; gap: 14px; padding: 14px 16px; border-radius: 18px; background: var(--glass-1); border: 1px solid var(--glass-stroke); margin-bottom: 10px; }
.acct-icon { width: 46px; height: 46px; border-radius: 14px; display: grid; place-items: center; flex-shrink: 0; }
.acct-icon.rose { color: #fff; background: linear-gradient(140deg, #ff4d6d, #c41e4a); }
.acct-icon.cyan { color: #fff; background: linear-gradient(140deg, #00a1d6, #fb7299); }
.acct-title { font-size: 14px; font-weight: 650; }
.acct-desc { font-size: 12px; margin-top: 2px; }
.btn.bili { background: linear-gradient(110deg, #00c8ff, #fb7299); color: #06121f; }
.select { height: 36px; padding: 0 12px; border-radius: 12px; background: var(--glass-2); border: 1px solid var(--glass-stroke); color: var(--text-hi); outline: none; cursor: pointer; font-size: 13px; }
.diag-box { padding: 12px 14px; border-radius: 16px; margin-bottom: 10px; display: flex; flex-direction: column; gap: 8px; }
.diag-headline { font-size: 13px; font-weight: 650; color: var(--text-hi); }
.diag-note { font-size: 12px; line-height: 1.65; }
.diag-log { margin: 0; padding: 10px 12px; border-radius: 12px; max-height: 240px; overflow: auto; font-size: 11px; line-height: 1.6; color: #cfe3ff; background: rgba(4, 10, 22, 0.6); border: 1px solid var(--glass-stroke); white-space: pre-wrap; word-break: break-word; user-select: text; }
.select option { background: #10162e; }
.note { display: flex; gap: 10px; padding: 14px 16px; border-radius: 16px; margin-top: 16px; font-size: 12.5px; line-height: 1.7; }
.note :deep(svg) { color: var(--accent-a); flex-shrink: 0; margin-top: 2px; }
.note b { display: block; margin-bottom: 2px; }
.note p { margin: 0; }
.theme-cards { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; margin-bottom: 18px; }
.theme-card { padding: 12px; border-radius: 20px; background: var(--glass-1); border: 1.5px solid var(--glass-stroke); text-align: left; transition: all var(--dur-fast); }
.theme-card:hover { border-color: var(--glass-stroke-strong); }
.theme-card.on { border-color: var(--accent-a); box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent-a) 16%, transparent); }
.theme-preview { position: relative; height: 110px; border-radius: 14px; overflow: hidden; margin-bottom: 10px; }
.theme-preview.dark { background: radial-gradient(60% 80% at 25% 30%, rgba(62,240,200,0.45), transparent 70%), radial-gradient(60% 80% at 75% 70%, rgba(157,123,255,0.55), transparent 70%), #070a16; }
.theme-preview.light { background: radial-gradient(60% 80% at 25% 30%, rgba(15,191,154,0.3), transparent 70%), radial-gradient(60% 80% at 75% 70%, rgba(123,92,255,0.3), transparent 70%), #f2f5ff; }
.theme-preview span { position: absolute; left: 14px; top: 16px; width: 34px; height: 34px; border-radius: 10px; background: linear-gradient(135deg, var(--accent-a), var(--accent-b)); }
.theme-preview i { position: absolute; left: 58px; top: 20px; width: 100px; height: 8px; border-radius: 6px; background: rgba(255,255,255,0.45); box-shadow: 0 18px 0 rgba(255,255,255,0.22); }
.theme-preview.light i { background: rgba(20,30,80,0.35); box-shadow: 0 18px 0 rgba(20,30,80,0.15); }
.theme-card b { font-size: 13.5px; } .theme-card .muted { font-size: 12px; }
.swatches { display: flex; align-items: center; gap: 8px; margin-bottom: 16px; font-size: 12.5px; flex-wrap: wrap; }
.swatches i { width: 22px; height: 22px; border-radius: 50%; border: 2px solid rgba(255,255,255,0.25); box-shadow: 0 2px 8px rgba(0,0,0,0.3); }
.small { font-size: 11.5px; }
.setting-row { display: flex; align-items: center; gap: 12px; padding: 12px 4px; }
.setting-row input[type=range] { width: 180px; accent-color: var(--accent-a); }
.shortcut-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
.sc-item { display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 12px; background: var(--glass-1); font-size: 13px; color: var(--text-mid); }
.sc-item kbd { min-width: 104px; text-align: center; font-family: var(--font-mono); font-size: 11.5px; padding: 4px 10px; border-radius: 8px; background: var(--glass-2); border: 1px solid var(--glass-stroke-strong); color: var(--text-hi); }
.about-hero { display: flex; align-items: center; gap: 16px; margin-bottom: 16px; }
.about-logo { width: 62px; height: 62px; border-radius: 20px; display: grid; place-items: center; background: linear-gradient(140deg, color-mix(in srgb, var(--accent-a) 32%, #0a1022), color-mix(in srgb, var(--accent-b) 34%, #0a1022)); border: 1px solid var(--glass-stroke-strong); box-shadow: var(--glow-a); }
.logo-bars { display: flex; align-items: center; gap: 3px; height: 28px; }
.logo-bars i { display: block; width: 4px; border-radius: 3px; background: linear-gradient(to top, var(--accent-a), var(--accent-b)); }
.logo-bars i:nth-child(1) { height: 12px; } .logo-bars i:nth-child(2) { height: 22px; } .logo-bars i:nth-child(3) { height: 28px; } .logo-bars i:nth-child(4) { height: 19px; } .logo-bars i:nth-child(5) { height: 10px; }
.about-title { margin: 0 0 4px !important; font-size: 26px !important; }
.about-hero p { margin: 0; font-size: 13px; }
.about-text { font-size: 13.5px; line-height: 1.8; color: var(--text-mid); margin: 0 0 18px !important; }
.about-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
.about-cell { display: flex; flex-direction: column; gap: 3px; padding: 11px 14px; border-radius: 13px; background: var(--glass-1); font-size: 12.5px; min-width: 0; }
.about-cell b { font-size: 11px; letter-spacing: 0.06em; color: var(--text-low); font-weight: 600; text-transform: uppercase; }
.sub-h { margin: 22px 0 10px; font-size: 15px; font-weight: 700; }
.crates { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
.crate { padding: 11px 14px; border-radius: 13px; background: var(--glass-1); border: 1px solid var(--glass-stroke); font-size: 12px; display: flex; flex-direction: column; gap: 3px; color: var(--text-mid); }
.crate b { font-family: var(--font-mono); font-size: 12px; color: var(--accent-a); font-weight: 600; }
.about-text a, .set-card p a { color: var(--accent-a); cursor: pointer; }
@media (max-width: 1100px) { .settings-layout { grid-template-columns: 1fr; } .set-nav { flex-direction: row; flex-wrap: wrap; position: static; } .about-grid, .crates, .shortcut-grid { grid-template-columns: 1fr; } }
.update-box { display: flex; align-items: center; gap: 12px; padding: 14px 16px; border-radius: 16px; margin-bottom: 6px; flex-wrap: wrap; }
.update-card { display: flex; flex-direction: column; gap: 10px; padding: 16px; border-radius: 18px; margin-bottom: 8px; }
.update-head { display: flex; align-items: flex-start; gap: 12px; flex-wrap: wrap; justify-content: space-between; }
.update-latest { margin-left: 8px; color: var(--accent-a); font-weight: 600; }
.update-meta { display: flex; flex-wrap: wrap; gap: 6px 16px; margin-top: 6px; }
.update-actions { display: flex; gap: 8px; flex-wrap: wrap; }
.update-actions .btn { display: inline-flex; align-items: center; gap: 6px; }
.update-download { display: flex; flex-direction: column; gap: 6px; padding: 10px 12px; border-radius: 12px; background: rgba(255,255,255,0.035); }
.update-progress-row { display: flex; justify-content: space-between; align-items: center; gap: 12px; }
.update-progress { height: 8px; border-radius: 99px; background: rgba(255,255,255,0.1); overflow: hidden; }
.update-progress i { display: block; height: 100%; border-radius: 99px; background: linear-gradient(90deg, var(--accent-a), var(--accent-b)); transition: width .2s; }
.update-error { color: #ff8a9c; }
.update-notes { padding: 10px 12px; border-radius: 12px; background: rgba(255,255,255,0.03); display: flex; flex-direction: column; gap: 3px; max-height: 180px; overflow: auto; }
.update-notes-title { font-weight: 650; color: var(--text-hi); margin-bottom: 2px; }
.update-note-line { line-height: 1.6; word-break: break-word; }
.update-hint { line-height: 1.6; }
.default-player-box { display: flex; flex-direction: column; gap: 12px; padding: 14px 16px; border-radius: 16px; margin: 18px 0 12px; }
.dp-main { display: flex; flex-direction: column; gap: 5px; }
.dp-meta { display: flex; flex-direction: column; gap: 3px; font-size: 11.5px; line-height: 1.65; }
.dp-meta code { word-break: break-all; font-size: 11px; }
.dp-stats { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-bottom: 2px; }
.dp-progress { height: 8px; border-radius: 99px; background: rgba(255,255,255,0.08); border: 1px solid var(--glass-stroke); overflow: hidden; }
.dp-progress-fill { height: 100%; border-radius: 99px; background: linear-gradient(90deg, var(--accent-a), var(--accent-b)); transition: width 0.35s var(--ease-out); }
.dp-pending code { word-break: break-word; }
.dp-stat { display: inline-flex; align-items: baseline; gap: 5px; padding: 3px 10px; border-radius: 99px; color: var(--text-mid); background: var(--glass-2); border: 1px solid var(--glass-stroke); }
.dp-stat b { color: var(--text-hi); font-size: 12.5px; }
.dp-note { line-height: 1.65; }
.dp-actions { display: flex; flex-wrap: wrap; gap: 8px; }
.dp-actions .btn { display: inline-flex; align-items: center; gap: 6px; }
.dir-box { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; padding: 10px 12px; border-radius: 16px; margin-top: 8px; }
.dir-box :deep(svg) { color: var(--accent-a); flex-shrink: 0; }
.dir-input { flex: 1; min-width: 200px; height: 34px; padding: 0 12px; border-radius: 10px; background: var(--glass-1); border: 1px solid var(--glass-stroke); color: var(--text-hi); font-size: 12px; outline: none; user-select: text; }
.dir-input:focus { border-color: color-mix(in srgb, var(--accent-a) 55%, transparent); }
.dl-style-box { display: flex; flex-direction: column; gap: 8px; padding: 14px 16px; border-radius: 18px; margin-top: 8px; }
.dl-style-row { display: flex; align-items: center; justify-content: space-between; gap: 12px; font-size: 12.5px; color: var(--text-mid); }
.dl-style-row b { color: var(--accent-a); font-weight: 600; margin-left: 4px; }
.dl-style-row input[type=range] { width: 180px; accent-color: var(--accent-a); }
.dl-style-row input[type=color] { width: 40px; height: 24px; border: none; background: transparent; padding: 0; }
.seg { display: flex; gap: 4px; flex-wrap: wrap; }
.seg button { padding: 4px 10px; border-radius: 99px; font-size: 11.5px; color: var(--text-mid); background: var(--glass-1); border: 1px solid var(--glass-stroke); }
.seg button.on { color: #06121a; background: linear-gradient(110deg, var(--accent-a), var(--accent-b)); font-weight: 700; border-color: transparent; }
.dl-style-checks { display: flex; flex-wrap: wrap; gap: 8px 18px; font-size: 12.5px; color: var(--text-mid); }
.dl-style-checks label { display: inline-flex; align-items: center; gap: 5px; cursor: pointer; }
.dl-style-checks input { accent-color: var(--accent-a); }

.video-bookmarks { margin-top: 22px; padding-top: 18px; border-top: 1px solid var(--glass-stroke); }
.vb-head { display: flex; gap: 16px; justify-content: space-between; align-items: flex-start; flex-wrap: wrap; }
.vb-head h3 { margin: 0 0 6px; font-size: 15px; font-weight: 700; }
.vb-head p { margin: 0; font-size: 12px; line-height: 1.7; max-width: 650px; }
.vb-actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.vb-list { margin-top: 12px; display: flex; flex-direction: column; gap: 6px; }
.vb-row { display: grid; grid-template-columns: minmax(140px, 1.4fr) auto auto auto; align-items: center; gap: 10px; padding: 8px 10px; border-radius: 12px; background: var(--glass-1); font-size: 12px; }
.vb-id { color: var(--text-mid); }
.vb-time { color: var(--text-hi); white-space: nowrap; }
.vb-updated { font-size: 11px; white-space: nowrap; }
.vb-more { margin-top: 4px; font-size: 11.5px; }
.vb-empty { margin-top: 12px; font-size: 12px; }
.vb-actions .btn.danger { border-color: #ff7b72; color: #ffb4ad; }

.vb-tools { display: flex; align-items: center; gap: 8px; margin-top: 12px; flex-wrap: wrap; }
.vb-search { flex: 1; min-width: 180px; height: 30px; font-size: 12px; }
.vb-kind { display: inline-flex; gap: 4px; }
.vb-kind button { font-size: 11.5px; padding: 4px 10px; border-radius: 99px; border: 1px solid var(--glass-stroke); background: var(--glass-1); color: var(--text-mid); cursor: pointer; }
.vb-kind button.on { color: var(--accent-a); border-color: color-mix(in srgb, var(--accent-a) 45%, transparent); }
.vb-match { font-size: 11.5px; white-space: nowrap; }
.vb-more-row { display: flex; align-items: center; justify-content: space-between; gap: 10px; margin-top: 4px; }
.vb-clear-filter { margin-left: 8px; }
</style>
