<script setup lang="ts">
// Universal comments drawer for NetEase songs and Bilibili videos.
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { X, Heart, MessageCircle, LoaderCircle, Send, Flame, Clock3, ThumbsUp, CornerDownRight, ChevronDown, RefreshCw } from 'lucide-vue-next'
import { api, isTauri } from '@/api'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'
import { canLoadPicture, clampPictureIndex, containPictureViewerBackground, pictureSourceLabel, pictureViewerKeyAction, stepPictureIndex } from '@/lib/commentPictureViewer'
import { isValidProxiedImageData } from '@/lib/commentPictureProxy'
import { formatCount, formatTimeAgo } from '@/lib/commentFormat'
import { toggleOptimisticLike } from '@/lib/commentLikeState'
import { concatUniqueCommentPage } from '@/lib/commentPaging'
import { useLibraryStore } from '@/stores/library'
import { advanceCommentOffset, mergeCommentPage } from '@/lib/commentPaging'
import { commentPictures, fmtPictureDimensions } from '@/lib/commentPictures'
import { backdropDismissAllowed, isOpeningRepeatedClick } from '@/lib/pickerBackdrop'
import { isReplySubmitKey, replySendDecision } from '@/lib/replySubmit'

const props = defineProps<{ provider: 'netease' | 'bilibili'; id: number; aid?: number; bvid?: string; title: string; subtitle?: string; initialMode?: 'hot' | 'time' }>()
// The drawer was teleported to <body>, which is outside a fullscreen VideoStage element, so the browser's
// top layer hid it whenever the user watched video in fullscreen. Teleport into the fullscreen element when
// present and keep the target reactive across enter/leave. Modals/backdrop still cover the whole stage.
const overlayTarget = ref<string | HTMLElement>('body')
const fsActive = ref(false)
function syncOverlayTarget() { const el = document.fullscreenElement as HTMLElement | null; fsActive.value = !!el; overlayTarget.value = el || 'body' }
syncOverlayTarget()
const onFsChange = () => { syncOverlayTarget(); nav.bumpOverlay() }
const emit = defineEmits<{ close: [] }>()
const player = usePlayerStore()
const nav = useNavStore()
const library = useLibraryStore()
// This drawer mounts under the pointer on the first click of a comment button. Guard only that opening gesture.
const openedAt = performance.now()
function onDrawerBackdropDown() { if (backdropDismissAllowed(openedAt, performance.now())) emit('close') }
function onOpeningRepeat(e: MouseEvent) { if (isOpeningRepeatedClick(e.detail, openedAt, performance.now())) { e.preventDefault(); e.stopPropagation() } }
const resolvedAid = ref(0)
const loading = ref(false)
const loadingMore = ref(false)
const error = ref('')
const hot = ref<any[]>([])
const list = ref<any[]>([])
const total = ref(0)
const more = ref(false)
const cursor = ref('0')
// Raw regular rows consumed from NetEase, independent of pinned hot rows and visible dedupe.
const commentOffset = ref(0)
const mode = ref<'hot' | 'time'>(props.initialMode === 'time' ? 'time' : 'hot')
const likedLocal = ref<Record<string, boolean>>({})
const pendingLikes = ref<Record<string, boolean>>({})
const repliesOpen = ref<Record<string, boolean>>({})
const replies = ref<Record<string, any[]>>({})
const repliesLoading = ref<Record<string, boolean>>({})
const repliesLoadingMore = ref<Record<string, boolean>>({})
const repliesMore = ref<Record<string, boolean>>({})
const repliesCursor = ref<Record<string, number>>({})
const repliesTotal = ref<Record<string, number>>({})
const repliesLoaded = ref<Record<string, boolean>>({})
const repliesError = ref<Record<string, string>>({})
const replyText = ref('')
const replyTarget = ref<string>('')
const sending = ref(false)
// Guards against out-of-order responses when switching between hot/latest or closing and reopening quickly.
let loadGeneration = 0
// Bumped only when the comment list itself is replaced (refresh, mode switch, source change, close).
// Nested reply pages from a previous session must never be merged into the new thread.
let replyEpoch = 0
let alive = true
// Comment picture viewer: images are loaded lazily through the backend image proxy only when requested.
const imageCache = ref<Record<string, string>>({})
const imageBusy = ref<Record<string, boolean>>({})
const imageError = ref<Record<string, string>>({})
const viewer = ref<{ urls: string[]; index: number; user: string } | null>(null)
// The drawer may stay open for minutes before a thumbnail opens this nested lightbox, so it needs its own timestamp.
let viewerOpenedAt = 0
const viewerRoot = ref<HTMLElement | null>(null)
let releaseViewerBackground: (() => void) | null = null
let viewerReturnFocus: HTMLElement | null = null
let drawerEpoch = 0
const viewerUrl = computed(() => viewer.value ? (imageCache.value[viewer.value.urls[viewer.value.index]] ?? '') : '')
const viewerBusy = computed(() => viewer.value ? !!imageBusy.value[viewer.value.urls[viewer.value.index]] : false)
const viewerError = computed(() => viewer.value ? (imageError.value[viewer.value.urls[viewer.value.index]] ?? '') : '')
const viewerSources = computed(() => pictureSourceLabel(viewer.value))
async function ensurePicture(url: string) {
  if (!canLoadPicture(url, imageCache.value, imageBusy.value)) return
  const epoch = drawerEpoch
  imageBusy.value = { ...imageBusy.value, [url]: true }
  const err = { ...imageError.value }; delete err[url]; imageError.value = err
  try {
    const data = await api.fetchCover(url, 'https://www.bilibili.com/')
    if (epoch !== drawerEpoch || !alive) return
    if (isValidProxiedImageData(data)) imageCache.value = { ...imageCache.value, [url]: data }
    else imageError.value = { ...imageError.value, [url]: '图片内容无效' }
  } catch (e) { if (epoch === drawerEpoch && alive) imageError.value = { ...imageError.value, [url]: (e as Error).message || '图片加载失败' } } finally { if (epoch === drawerEpoch) { const b = { ...imageBusy.value }; delete b[url]; imageBusy.value = b } }
}
function picturesOf(c: any): string[] { return commentPictures(c) }
function picLoaded(url: string): string { return imageCache.value[url] || '' }
function picBusy(url: string): boolean { return !!imageBusy.value[url] }
function picError(url: string): string { return imageError.value[url] || '' }
function openPicture(c: any, index: number, trigger?: Event) { const urls = picturesOf(c); if (!urls[index]) return; const focused = typeof document !== 'undefined' ? document.activeElement : null; viewerReturnFocus = focused instanceof HTMLElement && focused !== document.body ? focused : trigger?.currentTarget instanceof HTMLElement ? trigger.currentTarget : null; viewer.value = { urls, index, user: c.user || '' }; void ensurePicture(urls[index]) }
function focusableViewerControls(): HTMLElement[] { return Array.from(viewerRoot.value?.querySelectorAll<HTMLElement>('button:not([disabled]), [href], input:not([disabled]), [tabindex]:not([tabindex="-1"])') ?? []).filter(el => el.getClientRects().length > 0) }
function focusViewerEntry() { nextTick(() => { if (!viewer.value) return; const controls = focusableViewerControls(); if (viewerRoot.value && !viewerRoot.value.contains(document.activeElement)) { const target = controls[0] ?? viewerRoot.value; target.focus({ preventScroll: true }) } }) }
function trapViewerTab(e: KeyboardEvent) {
  if (e.key !== 'Tab' || e.isComposing || e.keyCode === 229 || !viewer.value) return
  const root = viewerRoot.value; if (!root) return
  e.preventDefault(); e.stopImmediatePropagation()
  const controls = focusableViewerControls(); if (!controls.length) { root.focus({ preventScroll: true }); return }
  const at = controls.indexOf(document.activeElement as HTMLElement); if (at < 0) { controls[e.shiftKey ? controls.length - 1 : 0].focus({ preventScroll: true }); return }
  controls[(at + (e.shiftKey ? -1 : 1) + controls.length) % controls.length].focus({ preventScroll: true })
}
function onViewerFocusOut(e: FocusEvent) { const next = e.relatedTarget as HTMLElement | null; if (!viewer.value || next?.closest('.cmb-viewer-backdrop')) return; if (viewerRoot.value && (next === viewerRoot.value || viewerRoot.value.contains(next))) return; queueMicrotask(() => { if (viewer.value && viewerRoot.value && !viewerRoot.value.contains(document.activeElement)) focusViewerEntry() }) }
function releaseViewerContainment() { viewerRoot.value?.removeEventListener('focusout', onViewerFocusOut); releaseViewerBackground?.(); releaseViewerBackground = null; window.removeEventListener('keydown', trapViewerTab, true) }
function closeViewer(restoreFocus = true) { const returnTo = viewerReturnFocus; viewerReturnFocus = null; viewer.value = null; releaseViewerContainment(); if (restoreFocus && returnTo?.isConnected) nextTick(() => { if (!viewer.value && returnTo?.isConnected) returnTo.focus({ preventScroll: false }) }) }
function onViewerBackdropDown(e: PointerEvent) { if (backdropDismissAllowed(viewerOpenedAt, performance.now())) closeViewer(); else e.preventDefault() }
function onViewerOpeningRepeat(e: MouseEvent) { if (viewer.value && isOpeningRepeatedClick(e.detail, viewerOpenedAt, performance.now())) { e.preventDefault(); e.stopPropagation() } }
function selectPicture(index: number) { const v = viewer.value; if (!v) return; const next = clampPictureIndex(v.urls, index); if (next < 0) return; v.index = next; void ensurePicture(v.urls[next]) }
function stepViewer(delta: number) { const v = viewer.value; if (!v || !v.urls.length) return; const next = stepPictureIndex(v.urls, v.index, delta); if (next < 0) return; v.index = next; void ensurePicture(v.urls[next]) }
function onViewerKey(e: KeyboardEvent) {
  // Composing navigation/Escape belongs to the focused control; never consume it in the capture phase.
  const action = pictureViewerKeyAction(e)
  if (!viewer.value || !action) return
  e.preventDefault(); e.stopImmediatePropagation()
  if (action === 'close') closeViewer()
  else stepViewer(action === 'next' ? 1 : -1)
}
watch(viewer, (v) => { if (v) { viewerOpenedAt = performance.now(); window.addEventListener('keydown', onViewerKey, true); window.addEventListener('keydown', trapViewerTab, true); focusViewerEntry(); nextTick(() => { if (viewer.value && viewerRoot.value) { releaseViewerContainment(); window.addEventListener('keydown', onViewerKey, true); window.addEventListener('keydown', trapViewerTab, true); releaseViewerBackground = containPictureViewerBackground(viewerRoot.value); viewerRoot.value.addEventListener('focusout', onViewerFocusOut) } }) } else releaseViewerContainment() })
watch(() => props.id, () => { closeViewer() })

function resetReplies() {
  replyEpoch += 1
  repliesOpen.value = {}
  replies.value = {}
  repliesLoading.value = {}
  repliesLoadingMore.value = {}
  repliesMore.value = {}
  repliesCursor.value = {}
  repliesTotal.value = {}
  repliesLoaded.value = {}
  repliesError.value = {}
}

const providerLabel = computed(() => props.provider === 'netease' ? '网易云音乐' : '哔哩哔哩')

function timeAgo(ms: number): string { return formatTimeAgo(ms) }
function fmtCount(n: number) { return formatCount(n) }

async function load(reset = true) {
  if (!isTauri()) return
  // Only pagination waits for an in-flight page. A reset (mode switch, refresh, retry or source change) always
  // supersedes it: the old generation is ignored on return and the fresh mode must not inherit stale rows or busy state.
  if (!reset && (loading.value || loadingMore.value)) return
  const gen = ++loadGeneration
  if (reset) { loadingMore.value = false; loading.value = true; error.value = ''; list.value = []; hot.value = []; cursor.value = '0'; commentOffset.value = 0; more.value = false; resetReplies() } else loadingMore.value = true
  try {
    if (props.provider === 'netease') {
      const offset = reset ? 0 : commentOffset.value
      // 「热门评论」走热门列表；「最新评论」走官方 sortType=2 的时间倒序普通评论流，置顶热评单独展示。
      const p = mode.value === 'time' ? await api.neCommentsLatest(props.id, 20, offset) : await api.neCommentsPage(props.id, 20, offset)
      if (!alive || gen !== loadGeneration) return
      // Server-pinned hot rows come back only on page 1 of the latest stream and are not part of
      // the offset-paged ordinary rows. Keep them in their own section; append regular comments
      // by id and advance by raw returned rows so a repeated/deleted row cannot skip a later page.
      if (reset) { hot.value = p.hot ?? []; total.value = p.total ?? 0 }
      let raw = p.comments ?? []
      // The public NetEase resource endpoint currently ignores sortType=2 and may still return its default
      // pinned/hot-first order. In the explicit 最新 mode keep only ordinary rows and sort them newest-first
      // so the tab always shows genuinely recent comments instead of duplicating the hot view.
      if (mode.value === 'time') raw = raw.filter((x: any) => !x.hot).slice().sort((a: any, b: any) => Number(b.timeMs || 0) - Number(a.timeMs || 0))
      else if (props.provider === 'netease') raw = raw
      const merged = mergeCommentPage(reset ? [] : list.value, raw)
      list.value = merged.rows
      commentOffset.value = advanceCommentOffset(offset, raw.length)
      more.value = !!p.more && raw.length > 0
    } else {
      if (!resolvedAid.value) { if (props.aid && props.aid > 0) resolvedAid.value = props.aid; else if (props.bvid) { const d = await api.biliView(props.bvid); if (!alive || gen !== loadGeneration) return; resolvedAid.value = d.aid || 0 } }
      if (!alive || gen !== loadGeneration) return
      const aid = resolvedAid.value
      if (!aid) throw new Error('无法解析视频 aid，请稍后重试')
      const next = reset ? 0 : Number(cursor.value || '0')
      const p = await api.biliComments(aid, mode.value === 'hot' ? 3 : 2, next)
      if (!alive || gen !== loadGeneration) return
      if (reset) { hot.value = p.hot ?? []; total.value = p.total ?? 0 }
      list.value = reset ? [...(p.replies ?? [])] : [...list.value, ...(p.replies ?? [])]
      cursor.value = p.cursor || '0'
      more.value = !!p.more
    }
  } catch (e) { if (alive && gen === loadGeneration) error.value = (e as Error).message || '评论加载失败' } finally { if (alive && gen === loadGeneration) { loading.value = false; loadingMore.value = false } }
}
const showHotSection = computed(() => mode.value === 'hot' || props.provider === 'bilibili')
async function switchMode(m: 'hot' | 'time') { if (mode.value === m) return; mode.value = m; await load(true) }
async function likeComment(c: any, fromHot = false) {
  if (!isTauri()) return
  const key = String(c.id)
  if (props.provider === 'netease') {
    if (!library.neteaseAccount) { player.toast('登录网易云音乐后才能给评论点赞', 'info'); return }
    if (pendingLikes.value[key]) return
    const was = likedLocal.value[key] ?? !!c.liked
    const prevCount = c.likedCount ?? 0
    // 乐观更新界面，失败时严格回滚（与 kaoyan-helper 一致）
    const updated = toggleOptimisticLike({ liked: was, count: prevCount })
    const next = updated.liked
    likedLocal.value = { ...likedLocal.value, [key]: next }; c.liked = next; c.likedCount = updated.count
    pendingLikes.value = { ...pendingLikes.value, [key]: true }
    try {
      await api.neCommentLike(props.id, key, next)
      player.toast(next ? '已点赞这条评论' : '已取消点赞', 'success')
    } catch (e) {
      likedLocal.value = { ...likedLocal.value, [key]: was }; c.liked = was; c.likedCount = prevCount
      player.toast((e as Error).message || '评论点赞失败，请稍后重试', 'error')
    } finally { const p = { ...pendingLikes.value }; delete p[key]; pendingLikes.value = p }
  } else {
    if (!library.biliNav?.loggedIn) { player.toast('登录哔哩哔哩后才能给评论点赞', 'info'); return }
    const aid = resolvedAid.value || props.aid || 0
    const was = likedLocal.value[key] ?? !!c.likedSelf
    const updated = toggleOptimisticLike({ liked: was, count: c.liked ?? 0 })
    const next = updated.liked
    try { await api.biliCommentAction(next ? 'like' : 'unlike', aid, c.id); likedLocal.value = { ...likedLocal.value, [key]: next }; c.liked = updated.count; c.likedSelf = next } catch (e) { player.toast((e as Error).message, 'error') }
  }
}
function isCurrentReply(epoch: number, gen: number) {
  // A reply request belongs to the comment list generation, not to the disclosure triangle.
  // If the user collapses and reopens while a page is in flight, keep that page in its thread cache.
  return alive && epoch === replyEpoch && gen === loadGeneration
}
async function loadReplies(c: any, append = false) {
  if (props.provider !== 'bilibili' || !isTauri()) return
  const key = String(c.id)
  if (append ? repliesLoadingMore.value[key] || repliesLoading.value[key] : repliesLoaded.value[key] || repliesLoading.value[key] || repliesLoadingMore.value[key]) return
  const epoch = replyEpoch, gen = loadGeneration
  const page = append ? (repliesCursor.value[key] ?? 1) : 1
  if (append) repliesLoadingMore.value = { ...repliesLoadingMore.value, [key]: true }
  else repliesLoading.value = { ...repliesLoading.value, [key]: true }
  repliesError.value = { ...repliesError.value, [key]: '' }
  try {
    const p = await api.biliReplies(resolvedAid.value || props.aid || 0, c.id, page)
    if (!isCurrentReply(epoch, gen)) return
    const previous = append ? (replies.value[key] ?? []) : []
    const next = concatUniqueCommentPage(previous, p.replies ?? [])
    replies.value = { ...replies.value, [key]: next }
    repliesLoaded.value = { ...repliesLoaded.value, [key]: true }
    repliesTotal.value = { ...repliesTotal.value, [key]: p.total ?? 0 }
    repliesMore.value = { ...repliesMore.value, [key]: !!p.more }
    repliesCursor.value = { ...repliesCursor.value, [key]: Number(p.cursor || '0') || (page + 1) }
  } catch (e) {
    if (isCurrentReply(epoch, gen)) repliesError.value = { ...repliesError.value, [key]: (e as Error).message || '回复加载失败，请稍后重试' }
  } finally {
    if (epoch === replyEpoch && gen === loadGeneration) {
      if (append) repliesLoadingMore.value = { ...repliesLoadingMore.value, [key]: false }
      else repliesLoading.value = { ...repliesLoading.value, [key]: false }
    }
  }
}
async function toggleReplies(c: any) {
  if (props.provider !== 'bilibili') return
  const key = String(c.id)
  if (repliesOpen.value[key]) { repliesOpen.value = { ...repliesOpen.value, [key]: false }; return }
  repliesOpen.value = { ...repliesOpen.value, [key]: true }
  if (repliesLoaded.value[key]) return
  await loadReplies(c, false)
}
function startReply(c: any) { replyTarget.value = String(c.id); if (props.provider === 'bilibili') { if (!repliesOpen.value[String(c.id)]) void toggleReplies(c) } }
async function sendReply() {
  const decision = replySendDecision({ sending: sending.value, draft: replyText.value, loggedIn: !!library.biliNav?.loggedIn, provider: props.provider })
  if (decision === 'ignore') return
  if (decision === 'login') { player.toast('登录哔哩哔哩后才能回复评论', 'info'); return }
  sending.value = true
  try {
    await api.biliCommentAction('add', resolvedAid.value || props.aid || 0, Number(replyTarget.value), replyText.value.trim())
    player.toast('回复已发送', 'success'); replyText.value = ''
    const key = replyTarget.value
    // The action returns only confirmation; refresh from page 1 instead of inventing a reply row or losing loaded pages.
    resetReplies()
    repliesOpen.value = { [key]: true }
    const c = [...hot.value, ...list.value].find((x) => String(x.id) === key)
    if (c) await loadReplies(c, false)
  } catch (e) { player.toast((e as Error).message, 'error') } finally { sending.value = false }
}
function onReplyKeydown(e: KeyboardEvent) {
  // Enter that confirms an IME candidate belongs to composition, not to reply submission.
  if (!isReplySubmitKey(e)) return
  e.preventDefault()
  void sendReply()
}
function openUser(mid?: number, name?: string) { player.toast('用户：' + (name ?? ''), 'info') }
watch(() => [props.id, props.provider, props.bvid, props.initialMode], () => { resolvedAid.value = 0; mode.value = props.initialMode === 'time' ? 'time' : 'hot'; void load(true) })
onMounted(() => { alive = true; document.addEventListener('fullscreenchange', onFsChange); document.addEventListener('webkitfullscreenchange', onFsChange as EventListener); nav.bumpOverlay(); void load(true) })
onBeforeUnmount(() => { document.removeEventListener('fullscreenchange', onFsChange); document.removeEventListener('webkitfullscreenchange', onFsChange as EventListener); viewerReturnFocus = null; releaseViewerContainment(); alive = false; drawerEpoch += 1; window.removeEventListener('keydown', onViewerKey, true); viewer.value = null; loadGeneration += 1; replyEpoch += 1; nav.bumpOverlay() })
</script>

<template>
  <Teleport :to="overlayTarget">
    <Transition name="cm-drawer">
      <div class="cmb-backdrop" :class="{ 'fullscreen-rail': fsActive }" @pointerdown.self="onDrawerBackdropDown" @mousedown.capture="onOpeningRepeat" @mouseup.capture="onOpeningRepeat" @click.capture="onOpeningRepeat" @dblclick.capture="onOpeningRepeat">
        <aside class="cmb glass-strong">
          <header class="cmb-head">
            <div class="grow" style="min-width:0">
              <div class="eyebrow mono">COMMENTS · {{ providerLabel }}</div>
              <h3 class="ellipsis">{{ title }}</h3>
              <div class="cmb-sub muted ellipsis">{{ subtitle }} <span v-if="total">· 共 {{ fmtCount(total) }} 条评论</span></div>
            </div>
            <button class="icon-btn" title="刷新" @click="load(true)"><RefreshCw :size="16" :class="{ spin: loading }" /></button>
            <button class="icon-btn" title="关闭" @click="emit('close')"><X :size="18" /></button>
          </header>
          <div class="cmb-tabs">
            <button class="cmb-tab" :class="{ on: mode === 'hot' }" @click="switchMode('hot')"><Flame :size="14" /> {{ provider === 'netease' ? '热门评论' : '最热' }}</button>
            <button class="cmb-tab" :class="{ on: mode === 'time' }" @click="switchMode('time')"><Clock3 :size="14" /> {{ provider === 'netease' ? '最新评论' : '最新' }}</button>
            <div class="grow"></div>
            <span class="muted small">{{ provider === 'netease' ? '数据来自网易云音乐公开评论接口' : '数据来自哔哩哔哩评论区' }}</span>
          </div>
          <div class="cmb-body">
            <div v-if="loading" class="cmb-state"><LoaderCircle :size="22" class="spin" /><span>正在加载评论…</span></div>
            <div v-else-if="error" class="cmb-state error"><span>{{ error }}</span><button class="btn sm" @click="load(true)">重试</button></div>
            <template v-else>
              <template v-if="hot.length && showHotSection">
                <div class="cmb-section"><Flame :size="13" /> 热门评论</div>
                <div v-for="c in hot" :key="'hot' + c.id" class="cmb-item hot">
                  <img v-if="c.avatar" class="cmb-ava" :src="c.avatar" alt="" loading="lazy" referrerpolicy="no-referrer" />
                  <div v-else class="cmb-ava fallback">{{ (c.user || '?').slice(0, 1) }}</div>
                  <div class="grow" style="min-width:0">
                    <div class="cmb-user"><b>{{ c.user }}</b><span v-if="c.location" class="cmb-loc">{{ c.location }}</span><span class="muted cmb-time">{{ timeAgo(c.timeMs) }}</span></div>
                    <div class="cmb-text">{{ c.content }}</div>
                    <div v-if="picturesOf(c).length" class="cmb-pics" :class="{ single: picturesOf(c).length === 1 }">
                      <button v-for="(pic, pi) in picturesOf(c)" :key="pic" class="cmb-pic-btn" @mouseenter="ensurePicture(pic)" :title="'查看大图' + (picturesOf(c).length > 1 ? ' ' + (pi + 1) + '/' + picturesOf(c).length : '')" @click="openPicture(c, pi, $event)"><img v-if="picLoaded(pic)" class="cmb-pic" :src="picLoaded(pic)" :alt="'评论图片 ' + (pi + 1)" loading="lazy" /><span v-else class="cmb-pic-ph"><LoaderCircle v-if="picBusy(pic)" :size="18" class="spin" /><span v-else>{{ picError(pic) || '点击加载图片' }}</span></span></button>
                    </div>
                    <div v-if="c.beReplied || c.repliedUser" class="cmb-quote">回复 {{ c.repliedUser }}：{{ c.beReplied }}</div>
                    <div class="cmb-actions">
                      <button class="cmb-act" :class="{ on: likedLocal[String(c.id)] ?? (provider === 'netease' ? c.liked : c.likedSelf) }" @click="likeComment(c, true)"><Heart :size="13" :fill="(likedLocal[String(c.id)] ?? (provider === 'netease' ? c.liked : c.likedSelf)) ? 'currentColor' : 'none'" /> {{ fmtCount(c.likedCount ?? c.liked ?? 0) }}</button>
                      <button v-if="provider === 'bilibili'" class="cmb-act" @click="startReply(c)"><CornerDownRight :size="13" /> 回复 {{ c.repliedCount ?? c.replies ?? '' }}</button>
                      <button v-if="provider === 'bilibili' && (c.repliedCount ?? c.replies ?? 0) > 0" class="cmb-act" @click="toggleReplies(c)"><MessageCircle :size="13" /> 查看回复 <ChevronDown :size="12" :style="{ transform: repliesOpen[String(c.id)] ? 'rotate(180deg)' : '' }" /></button>
                    </div>
                    <div v-if="provider === 'bilibili' && repliesOpen[String(c.id)]" class="cmb-replies">
                    <div v-if="repliesLoading[String(c.id)]" class="muted small">正在加载回复…</div>
                    <div v-for="r in (replies[String(c.id)] ?? [])" :key="r.id" class="cmb-reply"><b>{{ r.user }}</b><span class="cmb-text">{{ r.content }}</span><span class="muted small">{{ timeAgo(r.timeMs) }}</span><div v-if="picturesOf(r).length" class="cmb-pics reply-pics" :class="{ single: picturesOf(r).length === 1 }"><button v-for="(pic, pi) in picturesOf(r)" :key="pic" class="cmb-pic-btn" @click="openPicture(r, pi, $event)"><img v-if="picLoaded(pic)" class="cmb-pic" :src="picLoaded(pic)" :alt="'回复图片 ' + (pi + 1)" loading="lazy" /><span v-else class="cmb-pic-ph"><LoaderCircle v-if="picBusy(pic)" :size="15" class="spin" /><span v-else>{{ picError(pic) || '点击加载图片' }}</span></span></button></div></div>
                    <div v-if="repliesError[String(c.id)] && !replies[String(c.id)]?.length" class="cmb-reply-note error"><span>{{ repliesError[String(c.id)] }}</span><button class="btn sm" @click="loadReplies(c, false)"><RefreshCw :size="12" /> 重试</button></div>
                    <div v-else-if="repliesLoaded[String(c.id)] && !(replies[String(c.id)]?.length ?? 0)" class="cmb-reply-note muted">暂时没有可显示的回复</div>
                    <div v-if="repliesMore[String(c.id)] && !repliesError[String(c.id)]" class="cmb-reply-more"><span v-if="repliesTotal[String(c.id)]" class="muted small">已显示 {{ replies[String(c.id)]?.length ?? 0 }} / {{ repliesTotal[String(c.id)] }} 条</span><button class="btn sm" :disabled="repliesLoadingMore[String(c.id)] || repliesLoading[String(c.id)]" @click="loadReplies(c, true)"><LoaderCircle v-if="repliesLoadingMore[String(c.id)]" :size="13" class="spin" /><ChevronDown v-else :size="13" /> {{ repliesLoadingMore[String(c.id)] ? '正在加载回复…' : '加载更多回复' }}</button></div>
                    <div v-if="repliesError[String(c.id)] && replies[String(c.id)]?.length" class="cmb-reply-note error"><span>{{ repliesError[String(c.id)] }}</span><button class="btn sm" @click="loadReplies(c, true)"><RefreshCw :size="12" /> 重试</button></div>
                    <div v-if="replyTarget === String(c.id)" class="cmb-reply-input"><input v-model="replyText" placeholder="写下你的回复…" maxlength="500" @keydown.enter="onReplyKeydown" /><button class="btn sm primary" :disabled="sending || !replyText.trim()" @click="sendReply"><Send :size="13" /></button></div>
                  </div>
                  </div>
                </div>
                <div class="cmb-section"><MessageCircle :size="13" /> 全部评论</div>
              </template>
              <div v-for="c in list" :key="c.id" class="cmb-item">
                <img v-if="c.avatar" class="cmb-ava" :src="c.avatar" alt="" loading="lazy" referrerpolicy="no-referrer" />
                <div v-else class="cmb-ava fallback">{{ (c.user || '?').slice(0, 1) }}</div>
                <div class="grow" style="min-width:0">
                  <div class="cmb-user"><b>{{ c.user }}</b><span v-if="c.location" class="cmb-loc">{{ c.location }}</span><span class="muted cmb-time">{{ timeAgo(c.timeMs) }}</span></div>
                  <div class="cmb-text">{{ c.content }}</div>
                  <div v-if="picturesOf(c).length" class="cmb-pics" :class="{ single: picturesOf(c).length === 1 }">
                    <button v-for="(pic, pi) in picturesOf(c)" :key="pic" class="cmb-pic-btn" @mouseenter="ensurePicture(pic)" :title="'查看大图' + (picturesOf(c).length > 1 ? ' ' + (pi + 1) + '/' + picturesOf(c).length : '')" @click="openPicture(c, pi, $event)"><img v-if="picLoaded(pic)" class="cmb-pic" :src="picLoaded(pic)" :alt="'评论图片 ' + (pi + 1)" loading="lazy" /><span v-else class="cmb-pic-ph"><LoaderCircle v-if="picBusy(pic)" :size="18" class="spin" /><span v-else>{{ picError(pic) || '点击加载图片' }}</span></span></button>
                  </div>
                  <div v-if="c.beReplied || c.repliedUser" class="cmb-quote">回复 {{ c.repliedUser }}：{{ c.beReplied }}</div>
                  <div class="cmb-actions">
                    <button class="cmb-act" :class="{ on: likedLocal[String(c.id)] ?? (provider === 'netease' ? c.liked : c.likedSelf) }" @click="likeComment(c)"><Heart :size="13" :fill="(likedLocal[String(c.id)] ?? (provider === 'netease' ? c.liked : c.likedSelf)) ? 'currentColor' : 'none'" /> {{ fmtCount(c.likedCount ?? c.liked ?? 0) }}</button>
                    <button v-if="provider === 'bilibili'" class="cmb-act" @click="startReply(c)"><CornerDownRight :size="13" /> 回复</button>
                    <button v-if="provider === 'bilibili' && (c.repliedCount ?? c.replies ?? 0) > 0" class="cmb-act" @click="toggleReplies(c)"><MessageCircle :size="13" /> {{ c.repliedCount ?? c.replies }} 条回复 <ChevronDown :size="12" :style="{ transform: repliesOpen[String(c.id)] ? 'rotate(180deg)' : '' }" /></button>
                  </div>
                  <div v-if="provider === 'bilibili' && repliesOpen[String(c.id)]" class="cmb-replies">
                    <div v-if="repliesLoading[String(c.id)]" class="muted small">正在加载回复…</div>
                    <div v-for="r in (replies[String(c.id)] ?? [])" :key="r.id" class="cmb-reply"><b>{{ r.user }}</b><span class="cmb-text">{{ r.content }}</span><span class="muted small">{{ timeAgo(r.timeMs) }}</span><div v-if="picturesOf(r).length" class="cmb-pics reply-pics" :class="{ single: picturesOf(r).length === 1 }"><button v-for="(pic, pi) in picturesOf(r)" :key="pic" class="cmb-pic-btn" @click="openPicture(r, pi, $event)"><img v-if="picLoaded(pic)" class="cmb-pic" :src="picLoaded(pic)" :alt="'回复图片 ' + (pi + 1)" loading="lazy" /><span v-else class="cmb-pic-ph"><LoaderCircle v-if="picBusy(pic)" :size="15" class="spin" /><span v-else>{{ picError(pic) || '点击加载图片' }}</span></span></button></div></div>
                    <div v-if="repliesError[String(c.id)] && !replies[String(c.id)]?.length" class="cmb-reply-note error"><span>{{ repliesError[String(c.id)] }}</span><button class="btn sm" @click="loadReplies(c, false)"><RefreshCw :size="12" /> 重试</button></div>
                    <div v-else-if="repliesLoaded[String(c.id)] && !(replies[String(c.id)]?.length ?? 0)" class="cmb-reply-note muted">暂时没有可显示的回复</div>
                    <div v-if="repliesMore[String(c.id)] && !repliesError[String(c.id)]" class="cmb-reply-more"><span v-if="repliesTotal[String(c.id)]" class="muted small">已显示 {{ replies[String(c.id)]?.length ?? 0 }} / {{ repliesTotal[String(c.id)] }} 条</span><button class="btn sm" :disabled="repliesLoadingMore[String(c.id)] || repliesLoading[String(c.id)]" @click="loadReplies(c, true)"><LoaderCircle v-if="repliesLoadingMore[String(c.id)]" :size="13" class="spin" /><ChevronDown v-else :size="13" /> {{ repliesLoadingMore[String(c.id)] ? '正在加载回复…' : '加载更多回复' }}</button></div>
                    <div v-if="repliesError[String(c.id)] && replies[String(c.id)]?.length" class="cmb-reply-note error"><span>{{ repliesError[String(c.id)] }}</span><button class="btn sm" @click="loadReplies(c, true)"><RefreshCw :size="12" /> 重试</button></div>
                    <div v-if="replyTarget === String(c.id)" class="cmb-reply-input"><input v-model="replyText" placeholder="写下你的回复…" maxlength="500" @keydown.enter="onReplyKeydown" /><button class="btn sm primary" :disabled="sending || !replyText.trim()" @click="sendReply"><Send :size="13" /></button></div>
                  </div>
                </div>
              </div>
              <div v-if="list.length === 0 && hot.length === 0" class="cmb-state"><MessageCircle :size="30" /><span>还没有评论，来抢沙发吧</span></div>
              <div v-if="more" class="cmb-more"><button class="btn sm" :disabled="loadingMore" @click="load(false)"><LoaderCircle v-if="loadingMore" :size="14" class="spin" /><ChevronDown v-else :size="14" /> 加载更多评论</button></div>
              <div v-else-if="list.length > 0" class="cmb-end muted">— 已经到底了 —</div>
            </template>
          </div>
        </aside>
      </div>
    </Transition>
      <!-- Picture lightbox lives in this same body-level Teleport, so containing the role=application background never hides the dialog itself. -->
      <div v-if="viewer" ref="viewerRoot" class="cmb-viewer-backdrop" role="dialog" aria-modal="true" aria-label="评论图片查看器" tabindex="-1" @pointerdown.self="onViewerBackdropDown" @mousedown.capture="onViewerOpeningRepeat" @mouseup.capture="onViewerOpeningRepeat" @click.capture="onViewerOpeningRepeat" @dblclick.capture="onViewerOpeningRepeat">
        <div class="cmb-viewer glass-strong">
          <div class="cmb-viewer-head"><span class="ellipsis">{{ viewer.user ? viewer.user + ' 的图片' : '评论图片' }} <small class="muted">{{ viewerSources?.current }} / {{ viewerSources?.total }}</small></span><button class="icon-btn" title="关闭查看器 (Esc)" @click="closeViewer(true)"><X :size="17" /></button></div>
          <div class="cmb-viewer-stage">
            <button v-if="viewer.urls.length > 1" class="icon-btn cmb-viewer-nav prev" title="上一张 (←)" aria-label="上一张" @click="stepViewer(-1)">‹</button>
            <LoaderCircle v-if="viewerBusy && !viewerUrl" :size="28" class="spin" />
            <div v-if="viewerError && !viewerUrl" class="cmb-viewer-err"><span>{{ viewerError }}</span><button class="btn sm" @click="ensurePicture(viewer.urls[viewer.index])">重试</button></div>
            <img v-if="viewerUrl" :src="viewerUrl" class="cmb-viewer-img" :alt="'评论图片 ' + viewerSources?.current" />
            <button v-if="viewer.urls.length > 1" class="icon-btn cmb-viewer-nav next" title="下一张 (→)" aria-label="下一张" @click="stepViewer(1)">›</button>
          </div>
          <div v-if="viewer.urls.length > 1" class="cmb-viewer-dots"><button v-for="(u, i) in viewer.urls" :key="u" class="cmb-viewer-dot" :class="{ on: i === viewer.index }" :title="'第 ' + (i + 1) + ' 张'" :aria-label="'第 ' + (i + 1) + ' 张'" :aria-current="i === viewer.index ? 'true' : undefined" @click="selectPicture(i)" /></div>
          <div class="muted cmb-viewer-note">图片由原评论提供并经本机后端加载；支持 ← / → 切换、Esc 关闭。</div>
        </div>
      </div>
  </Teleport>

</template>

<style scoped>
.cmb-backdrop { position: fixed; inset: 0; z-index: var(--z-comments, 145); background: rgba(3,5,12,0.5); backdrop-filter: blur(5px); display: flex; justify-content: flex-end; }
/* In stage fullscreen the drawer becomes a live right rail: no full-screen backdrop, and the native video keeps playing in the left region. */
.cmb-backdrop.fullscreen-rail { position: absolute; background: transparent; backdrop-filter: none; pointer-events: none; align-items: stretch; }
.cmb-backdrop.fullscreen-rail .cmb { width: min(440px, 30vw); max-width: 440px; min-width: 320px; pointer-events: auto; border-radius: 22px 0 0 22px; background: rgba(9,13,24,0.92); backdrop-filter: blur(18px); }
.cmb { width: min(500px, 94vw); height: 100%; display: flex; flex-direction: column; border-radius: 28px 0 0 28px; border-left: 1px solid var(--glass-stroke); box-shadow: var(--shadow-deep); overflow: hidden; }
.cmb-head { display: flex; align-items: flex-start; gap: 8px; padding: 20px 14px 12px 24px; border-bottom: 1px solid var(--glass-stroke); }
.eyebrow { font-family: var(--font-mono); font-size: 10px; letter-spacing: 0.22em; color: var(--accent-a); margin-bottom: 4px; }
.cmb-head h3 { margin: 0 0 4px; font-size: 19px; font-weight: 730; letter-spacing: -0.01em; }
.cmb-sub { font-size: 12px; }
.cmb-tabs { display: flex; align-items: center; gap: 6px; padding: 10px 18px; border-bottom: 1px solid var(--glass-stroke); }
.cmb-tab { display: inline-flex; align-items: center; gap: 5px; height: 30px; padding: 0 12px; border-radius: 99px; font-size: 12.5px; font-weight: 600; color: var(--text-low); transition: all var(--dur-fast); }
.cmb-tab:hover { color: var(--text-hi); background: var(--glass-1); }
.cmb-tab.on { color: var(--text-hi); background: linear-gradient(110deg, color-mix(in srgb, var(--accent-a) 22%, transparent), color-mix(in srgb, var(--accent-b) 15%, transparent)); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent-a) 28%, transparent); }
.small { font-size: 11px; }
.cmb-body { flex: 1; overflow-y: auto; padding: 8px 12px 28px; }
.cmb-state { display: flex; flex-direction: column; align-items: center; gap: 10px; padding: 46px 12px; color: var(--text-low); font-size: 13px; }
.cmb-state.error { color: #ff9aac; }
.cmb-section { display: flex; align-items: center; gap: 6px; font-family: var(--font-mono); font-size: 10.5px; letter-spacing: 0.16em; color: var(--accent-a); padding: 14px 10px 6px; }
.cmb-item { display: flex; gap: 12px; padding: 11px 10px; border-radius: 16px; transition: background var(--dur-fast); }
.cmb-item:hover { background: var(--glass-1); }
.cmb-item.hot { background: color-mix(in srgb, var(--accent-a) 6%, transparent); }
.cmb-ava { width: 38px; height: 38px; border-radius: 50%; object-fit: cover; flex-shrink: 0; background: var(--glass-2); }
.cmb-ava.fallback { display: grid; place-items: center; font-weight: 700; color: #fff; background: linear-gradient(135deg, var(--accent-a), var(--accent-b)); }
.cmb-user { display: flex; align-items: baseline; gap: 7px; flex-wrap: wrap; font-size: 12.5px; color: var(--text-mid); }
.cmb-user b { color: var(--accent-a); font-weight: 650; font-size: 13px; }
.cmb-loc { font-size: 10.5px; padding: 1px 6px; border-radius: 5px; background: var(--glass-2); color: var(--text-low); }
.cmb-time { font-size: 11px; }
.cmb-text { margin-top: 5px; font-size: 14px; line-height: 1.68; color: var(--text-hi); white-space: pre-wrap; word-break: break-word; user-select: text; }
.cmb-quote { margin-top: 6px; padding: 7px 10px; border-radius: 10px; background: var(--glass-1); border-left: 2px solid var(--glass-stroke-strong); font-size: 12.5px; color: var(--text-mid); line-height: 1.6; }
.cmb-actions { display: flex; align-items: center; gap: 6px; margin-top: 8px; flex-wrap: wrap; }
.cmb-act { display: inline-flex; align-items: center; gap: 4px; height: 26px; padding: 0 9px; border-radius: 99px; font-size: 12px; color: var(--text-low); transition: all var(--dur-fast); }
.cmb-act:hover { background: var(--glass-2); color: var(--text-hi); }
.cmb-act.on { color: #ff6b8b; }
.cmb-replies { margin-top: 10px; padding: 8px 10px; border-radius: 12px; background: var(--glass-1); display: flex; flex-direction: column; gap: 8px; }
.cmb-reply { display: flex; flex-wrap: wrap; align-items: baseline; gap: 6px; font-size: 12.5px; }
.cmb-reply b { color: var(--accent-a); font-weight: 600; }
.cmb-reply .cmb-text { margin: 0; font-size: 12.5px; display: inline; }
.cmb-reply-note { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; font-size: 12px; }
.cmb-reply-note.error { color: #ff9aac; }
.cmb-reply-more { display: flex; align-items: center; justify-content: space-between; gap: 8px; flex-wrap: wrap; padding-top: 2px; }
.cmb-reply-input { display: flex; gap: 6px; }
.cmb-reply-input input { flex: 1; height: 32px; padding: 0 12px; border-radius: 99px; background: var(--glass-2); border: 1px solid var(--glass-stroke); outline: none; font-size: 12.5px; color: var(--text-hi); user-select: text; }
.cmb-more { display: flex; justify-content: center; padding: 18px 0 6px; }
.cmb-end { text-align: center; font-size: 11.5px; padding: 18px 0 6px; }
.cm-drawer-enter-active, .cm-drawer-leave-active { transition: opacity 0.26s; }
.cm-drawer-enter-active .cmb, .cm-drawer-leave-active .cmb { transition: transform 0.32s var(--ease-out); }
.cm-drawer-enter-from, .cm-drawer-leave-to { opacity: 0; }
.cm-drawer-enter-from .cmb, .cm-drawer-leave-to .cmb { transform: translateX(60px); }
/* Comment picture thumbnails and lightbox */
.cmb-pics { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 6px; max-width: 100%; }
.cmb-pic-btn { width: 92px; height: 68px; padding: 0; border-radius: 10px; overflow: hidden; border: 1px solid var(--glass-stroke); background: var(--glass-2); color: var(--text-low); cursor: zoom-in; display: block; transition: border-color var(--dur-fast), transform var(--dur-fast); }
.cmb-pic-btn:hover { border-color: var(--accent-a); transform: translateY(-1px); }
.cmb-pics.single .cmb-pic-btn { width: 156px; height: 104px; }
.cmb-pic { width: 100%; height: 100%; object-fit: cover; display: block; }
.cmb-pic-ph { width: 100%; height: 100%; display: flex; align-items: center; justify-content: center; padding: 4px; font-size: 10.5px; line-height: 1.35; text-align: center; color: var(--text-low); }
.reply-pics .cmb-pic-btn { width: 74px; height: 54px; }
.cmb-reply { flex-wrap: wrap; }
.cmb-viewer-backdrop { position: fixed; inset: 0; z-index: calc(var(--z-comments, 145) + 8); background: rgba(2, 4, 10, 0.78); backdrop-filter: blur(12px); display: flex; align-items: center; justify-content: center; padding: 24px; }
.cmb-viewer { width: min(860px, 92vw); max-height: 90vh; border-radius: 20px; padding: 12px 14px 12px; display: flex; flex-direction: column; gap: 9px; }
.cmb-viewer-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; font-size: 13px; font-weight: 650; }
.cmb-viewer-stage { flex: 1; min-height: 0; display: flex; align-items: center; justify-content: center; gap: 8px; background: rgba(0,0,0,0.45); border-radius: 14px; overflow: hidden; padding: 8px; max-height: 72vh; }
.cmb-viewer-img { max-width: 100%; max-height: 70vh; object-fit: contain; border-radius: 8px; display: block; }
.cmb-viewer-nav { width: 32px; height: 32px; flex-shrink: 0; font-size: 22px; line-height: 1; border-radius: 50%; color: #fff; background: rgba(255,255,255,0.12); }
.cmb-viewer-nav:hover { background: rgba(255,255,255,0.24); }
.cmb-viewer-err { display: flex; flex-direction: column; align-items: center; gap: 10px; padding: 30px; font-size: 12px; color: var(--text-mid); }
.cmb-viewer-dots { display: flex; justify-content: center; gap: 5px; }
.cmb-viewer-dot { width: 8px; height: 8px; border-radius: 50%; background: rgba(255,255,255,0.25); padding: 0; }
.cmb-viewer-dot.on { background: var(--accent-a); }
.cmb-viewer-note { font-size: 10.5px; text-align: center; }
</style>
