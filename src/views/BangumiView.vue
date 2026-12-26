<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { Tv, CalendarDays, Flame, Clock3, RefreshCw, LoaderCircle, ChevronDown, ChevronLeft, Star, Play, ArrowLeft, Info } from 'lucide-vue-next'
import { api, isTauri, type BangumiDay, type BangumiIndexItem, type BangumiDetail, type MediaItem } from '@/api'
import { usePlayerStore } from '@/stores/player'
import { readBiliQualityCap } from '@/lib/biliQualityCap'
import { backdropDismissAllowed, isOpeningRepeatedClick } from '@/lib/pickerBackdrop'

const player = usePlayerStore()
type Tab = 'timeline' | 'index'
const tab = ref<Tab>('timeline')
const WEEK = ['周日', '周一', '周二', '周三', '周四', '周五', '周六']
const INDEX_TYPES = [
  { key: 1, label: '番剧' },
  { key: 2, label: '国创' },
  { key: 4, label: '纪录片' },
  { key: 5, label: '电视剧' },
] as const
const INDEX_ORDERS = [
  { key: 2, label: '播放最多' },
  { key: 3, label: '追番最多' },
  { key: 4, label: '评分最高' },
  { key: 5, label: '最新上映' },
] as const

// ── Weekly timeline ─────────────────────────────────────────────────────
const timeline = ref<BangumiDay[]>([])
const timelineLoading = ref(false)
const timelineError = ref('')
const dayIndex = ref(0)
let timelineSeq = 0
const activeDay = computed(() => timeline.value[dayIndex.value] ?? null)
function dayLabel(d: BangumiDay, i: number) { return d.isToday ? '今天' : (WEEK[d.dayOfWeek] ?? '周' + d.dayOfWeek) }
async function loadTimeline() {
  if (!isTauri()) return
  const seq = ++timelineSeq
  timelineLoading.value = true; timelineError.value = ''
  try {
    const days = await api.biliBangumiTimeline()
    if (seq !== timelineSeq) return
    timeline.value = days
    const today = days.findIndex((d) => d.isToday)
    dayIndex.value = today >= 0 ? today : Math.min(dayIndex.value, Math.max(0, days.length - 1))
    if (!days.length) timelineError.value = '暂时没有获取到新番时间表，请稍后刷新重试'
  } catch (e) { if (seq === timelineSeq) { timeline.value = []; timelineError.value = (e as Error).message || '加载新番时间表失败' } } finally { if (seq === timelineSeq) timelineLoading.value = false }
}

// ── Index browser ───────────────────────────────────────────────────────
const seasonType = ref<number>(1)
const order = ref<number>(2)
const indexItems = ref<BangumiIndexItem[]>([])
const indexPage = ref(0)
const indexTotal = ref(0)
const indexHasNext = ref(false)
const indexLoading = ref(false)
const indexLoadingMore = ref(false)
const indexError = ref('')
const indexMoreError = ref('')
let indexSeq = 0
const currentTypeLabel = computed(() => INDEX_TYPES.find((t) => t.key === seasonType.value)?.label ?? '番剧')
function toItem(it: BangumiIndexItem): MediaItem { return { id: 'bili-bangumi-ss:' + it.seasonId, source: 'bilibili', kind: 'video', title: it.title, subtitle: it.subtitle || currentTypeLabel.value, coverUrl: it.cover || null, durationMs: 0, badges: ['B站', currentTypeLabel.value, ...(it.badge ? [it.badge] : []), ...(it.score ? ['评分 ' + it.score] : [])], nativeId: null, cid: null, aid: null, webUrl: 'https://www.bilibili.com/bangumi/play/ss' + it.seasonId, bangumiSeasonId: it.seasonId } }
async function loadIndex(reset = true) {
  if (!isTauri()) return
  if (!reset && (indexLoadingMore.value || indexLoading.value || !indexHasNext.value)) return
  const seq = reset ? ++indexSeq : indexSeq
  const nextPage = reset ? 1 : indexPage.value + 1
  if (reset) { indexLoading.value = true; indexError.value = ''; indexItems.value = []; indexPage.value = 0; indexTotal.value = 0; indexHasNext.value = false; indexMoreError.value = '' } else { indexLoadingMore.value = true; indexMoreError.value = '' }
  try {
    const page = await api.biliBangumiIndex(seasonType.value, nextPage, 20, order.value)
    if (seq !== indexSeq) return
    indexItems.value = reset ? page.items : [...indexItems.value, ...page.items.filter((it) => !indexItems.value.some((x) => x.seasonId === it.seasonId))]
    indexPage.value = page.page; indexTotal.value = page.total; indexHasNext.value = page.hasNext && page.items.length > 0
    if (reset && !page.items.length) indexError.value = '该分类暂时没有可展示的番剧数据'
  } catch (e) { if (seq === indexSeq) { if (reset) { indexItems.value = []; indexError.value = (e as Error).message || '加载番剧索引失败' } else indexMoreError.value = (e as Error).message || '加载下一页失败，请稍后重试' } } finally { if (seq === indexSeq) { indexLoading.value = false; indexLoadingMore.value = false } }
}
function selectType(k: number) { if (seasonType.value === k) return; seasonType.value = k; if (tab.value === 'index') void loadIndex(true) }
function selectOrder(k: number) { if (order.value === k) return; order.value = k; if (tab.value === 'index') void loadIndex(true) }

// ── Season detail & episode playback ────────────────────────────────────
const detail = ref<BangumiDetail | null>(null)
const detailOpen = ref(false)
const detailLoading = ref(false)
const detailError = ref('')
const playingEpId = ref(0)
let detailSeq = 0
// The card opens on the first click; the rest of that double-click must not dismiss the freshly mounted mask.
let detailOpenedAt = 0
async function openSeason(seasonId: number) {
  if (!isTauri() || seasonId <= 0) return
  const seq = ++detailSeq
  detailOpenedAt = performance.now()
  detailOpen.value = true; detailLoading.value = true; detailError.value = ''; detail.value = null
  try {
    const d = await api.biliBangumiDetail(seasonId)
    if (seq !== detailSeq) return
    detail.value = d
    if (!d.episodes.length) detailError.value = '该番剧暂未返回可播放的剧集列表（可能尚未开播或地区受限）'
  } catch (e) { if (seq === detailSeq) detailError.value = (e as Error).message || '加载番剧详情失败' } finally { if (seq === detailSeq) detailLoading.value = false }
}
function closeDetail() { detailSeq += 1; detailOpen.value = false; detailLoading.value = false; detailError.value = ''; detail.value = null }
function onDetailBackdropDown(e: PointerEvent) { if (backdropDismissAllowed(detailOpenedAt, performance.now())) closeDetail(); else e.preventDefault() }
function onDetailOpeningRepeat(e: MouseEvent) { if (detailOpen.value && isOpeningRepeatedClick(e.detail, detailOpenedAt, performance.now())) { e.preventDefault(); e.stopPropagation() } }
function episodeItem(season: BangumiDetail, ep: BangumiDetail['episodes'][number]): MediaItem { return { id: 'bili-bangumi-ep:' + ep.id, source: 'bilibili', kind: 'video', title: ep.showTitle || (season.title + ' ' + ep.title), subtitle: season.title, coverUrl: ep.cover || season.cover || null, durationMs: ep.durationMs, badges: ['B站', '番剧', ...(ep.badge ? [ep.badge] : [])], nativeId: ep.bvid || null, cid: ep.cid, aid: ep.aid || null, webUrl: 'https://www.bilibili.com/bangumi/play/ep' + ep.id, bangumiEpId: ep.id, bangumiSeasonId: season.seasonId } }
async function playEpisode(ep: BangumiDetail['episodes'][number]) {
  const season = detail.value; if (!season || !isTauri()) return
  playingEpId.value = ep.id
  try {
    // Preflight PGC playback before touching the player: a paid/DRM episode must not stop the
    // currently playing video or switch the stage to a failed episode.
    const cap = readBiliQualityCap()
    await api.biliBangumiPlayurl(ep.id, 127, cap)
    await player.playItem(episodeItem(season, ep))
  } catch (e) {
    const msg = ((e as Error).message || '该剧集暂时无法播放').replace(/^content unavailable:\s*/i, '').replace(/^authentication required:\s*/i, '需要登录：')
    player.toast(msg, 'error')
  } finally { if (playingEpId.value === ep.id) playingEpId.value = 0 }
}
function playSeasonFromCard(it: BangumiIndexItem) { void openSeason(it.seasonId) }

function onTab(t: Tab) { tab.value = t; if (t === 'timeline' && !timeline.value.length && !timelineLoading.value) void loadTimeline(); if (t === 'index' && !indexItems.value.length && !indexLoading.value && !indexError.value) void loadIndex(true) }
onMounted(() => { void loadTimeline() })
onBeforeUnmount(() => { timelineSeq += 1; indexSeq += 1; detailSeq += 1 })
</script>

<template>
  <div class="view bangumi-view">
    <header class="page-head">
      <div>
        <div class="eyebrow mono">BILIBILI BANGUMI</div>
        <h1><span class="bg-logo"><Tv :size="24" /></span> 哔哩哔哩番剧</h1>
        <p class="muted desc">新番放送时间表与番剧索引 · 打开详情查看剧集 · 免费剧集可直接硬解播放，付费/大会员内容会明确提示</p>
      </div>
      <div class="row gap-8">
        <button class="btn sm" :disabled="timelineLoading" @click="loadTimeline"><LoaderCircle v-if="timelineLoading" :size="13" class="spin" /><RefreshCw v-else :size="13" /> 刷新时间表</button>
      </div>
    </header>

    <div class="subtabs" role="tablist">
      <button class="subtab" :class="{ on: tab === 'timeline' }" @click="onTab('timeline')"><CalendarDays :size="15" /> 新番时间表</button>
      <button class="subtab" :class="{ on: tab === 'index' }" @click="onTab('index')"><Flame :size="15" /> 番剧索引</button>
    </div>

    <!-- Weekly timeline -->
    <template v-if="tab === 'timeline'">
      <div v-if="timelineLoading" class="loading-row"><LoaderCircle :size="22" class="spin" /> 正在获取本周新番时间表…</div>
      <div v-else-if="timelineError" class="empty"><div class="empty-icon"><CalendarDays :size="28" /></div><p>{{ timelineError }}</p><button class="btn primary sm" @click="loadTimeline"><RefreshCw :size="13" /> 重试</button></div>
      <template v-else-if="timeline.length">
        <div class="day-tabs" role="tablist" aria-label="放送日期">
          <button v-for="(d, i) in timeline" :key="d.date" class="day-tab" :class="{ on: i === dayIndex, today: d.isToday }" @click="dayIndex = i"><span class="day-week">{{ dayLabel(d, i) }}</span><span class="day-date mono">{{ d.date }}</span></button>
        </div>
        <div v-if="activeDay" class="section-head"><div><div class="eyebrow">AIRING SCHEDULE</div><h2><Clock3 :size="19" class="orange" /> {{ activeDay.isToday ? '今天' : activeDay.date }} 的放送 · <span class="muted rank-count">{{ activeDay.episodes.length }} 部</span></h2></div></div>
        <div v-if="activeDay && activeDay.episodes.length" class="bangumi-grid">
          <button v-for="ep in activeDay.episodes" :key="ep.seasonId + '-' + ep.episodeId" class="bg-card glass" @click="openSeason(ep.seasonId)">
            <div class="bg-cover"><img v-if="ep.cover" :src="ep.cover" alt="" loading="lazy" referrerpolicy="no-referrer" /><span v-if="ep.pubIndex" class="bg-badge">{{ ep.pubIndex }}</span><span v-if="ep.delay > 0" class="bg-badge delay">延期</span></div>
            <div class="bg-meta"><div class="bg-title ellipsis">{{ ep.title }}</div><div class="bg-sub muted"><Clock3 :size="12" /> {{ ep.pubTime || '待定' }}<span v-if="ep.delayReason" class="delay-text"> · {{ ep.delayReason }}</span></div><div v-if="ep.plays && ep.plays !== '-'" class="bg-sub muted"><Play :size="12" /> {{ ep.plays }} 播放</div></div>
          </button>
        </div>
        <div v-else class="empty"><div class="empty-icon"><CalendarDays :size="28" /></div><h3>这一天暂无放送</h3><p>可以切换到其他日期查看新番安排。</p></div>
      </template>
      <div v-else class="empty"><div class="empty-icon"><CalendarDays :size="28" /></div><h3>暂无新番时间表</h3><p>点击右上角刷新重新获取本周放送安排。</p></div>
    </template>

    <!-- Index browser -->
    <template v-else>
      <div class="index-filters">
        <div class="filter-group"><span class="muted filter-label">分类</span><div class="rank-cats"><button v-for="t in INDEX_TYPES" :key="t.key" class="rank-cat" :class="{ on: seasonType === t.key }" :disabled="indexLoading" @click="selectType(t.key)">{{ t.label }}</button></div></div>
        <div class="filter-group"><span class="muted filter-label">排序</span><div class="rank-cats"><button v-for="o in INDEX_ORDERS" :key="o.key" class="rank-cat" :class="{ on: order === o.key }" :disabled="indexLoading" @click="selectOrder(o.key)">{{ o.label }}</button></div></div>
      </div>
      <div class="section-head"><div><div class="eyebrow">BANGUMI INDEX</div><h2><Flame :size="19" class="orange" /> {{ currentTypeLabel }}索引 <span v-if="indexTotal" class="muted rank-count">已加载 {{ indexItems.length }} / 共 {{ indexTotal }} 部</span></h2></div></div>
      <div v-if="indexLoading" class="loading-row"><LoaderCircle :size="22" class="spin" /> 正在加载{{ currentTypeLabel }}索引…</div>
      <div v-else-if="indexError" class="empty"><div class="empty-icon"><Flame :size="28" /></div><p>{{ indexError }}</p><button class="btn primary sm" @click="loadIndex(true)"><RefreshCw :size="13" /> 重试</button></div>
      <template v-else>
        <div class="bangumi-grid">
          <button v-for="it in indexItems" :key="it.seasonId" class="bg-card glass" @click="playSeasonFromCard(it)">
            <div class="bg-cover"><img v-if="it.cover" :src="it.cover" alt="" loading="lazy" referrerpolicy="no-referrer" /><span v-if="it.badge" class="bg-badge">{{ it.badge }}</span></div>
            <div class="bg-meta"><div class="bg-title ellipsis">{{ it.title }}</div><div v-if="it.subtitle" class="bg-sub muted ellipsis">{{ it.subtitle }}</div><div class="bg-sub muted"><Star v-if="it.score" :size="12" /> {{ it.score || '暂无评分' }}<span v-if="it.indexShow"> · {{ it.indexShow }}</span></div><div v-if="it.order" class="bg-sub muted ellipsis">{{ it.order }}</div></div>
          </button>
        </div>
        <div v-if="indexMoreError" class="search-more-error glass"><span>{{ indexMoreError }}</span><button class="btn sm" @click="loadIndex(false)"><RefreshCw :size="13" /> 重试加载更多</button></div>
        <div v-if="indexHasNext && !indexMoreError" class="search-more"><button class="btn sm" :disabled="indexLoadingMore" @click="loadIndex(false)"><LoaderCircle v-if="indexLoadingMore" :size="14" class="spin" /><ChevronDown v-else :size="14" /> {{ indexLoadingMore ? '正在加载更多番剧…' : '加载更多番剧' }}</button></div>
        <div v-else-if="!indexHasNext && indexItems.length && !indexMoreError" class="muted search-more-end">— 已加载全部 {{ indexItems.length }} 部{{ currentTypeLabel }} —</div>
      </template>
    </template>

    <!-- Season detail overlay -->
    <div v-if="detailOpen" class="detail-mask" @pointerdown.self="onDetailBackdropDown" @mousedown.capture="onDetailOpeningRepeat" @mouseup.capture="onDetailOpeningRepeat" @click.capture="onDetailOpeningRepeat" @dblclick.capture="onDetailOpeningRepeat">
      <aside class="detail-panel glass-strong" role="dialog" aria-label="番剧详情">
        <div class="detail-head"><button class="btn sm" @click="closeDetail"><ArrowLeft :size="14" /> 返回列表</button><button class="btn sm" @click="closeDetail">关闭</button></div>
        <div v-if="detailLoading" class="loading-row"><LoaderCircle :size="22" class="spin" /> 正在读取番剧详情与剧集…</div>
        <div v-else-if="detailError && !detail" class="empty"><p>{{ detailError }}</p></div>
        <template v-else-if="detail">
          <div class="detail-top"><img v-if="detail.cover" :src="detail.cover" alt="" referrerpolicy="no-referrer" /><div class="grow" style="min-width:0"><h2>{{ detail.title }}</h2><div class="detail-tags"><span v-if="detail.ratingScore" class="chip cyan">评分 {{ detail.ratingScore }}</span><span v-for="a in detail.areas" :key="a" class="chip">{{ a }}</span><span v-for="s in detail.styles.slice(0, 4)" :key="s" class="chip">{{ s }}</span></div><p v-if="detail.newEp" class="muted detail-new">{{ detail.newEp }}</p><p v-if="detail.evaluate" class="detail-eval">{{ detail.evaluate }}</p></div></div>
          <div class="section-head"><div><div class="eyebrow">EPISODES</div><h2><Play :size="18" class="orange" /> 剧集 <span class="muted rank-count">{{ detail.episodes.length }} 集</span></h2></div><span class="muted detail-hint"><Info :size="12" /> 点击免费剧集开始播放</span></div>
          <div v-if="detailError" class="detail-ep-note"><span>{{ detailError }}</span></div>
          <div v-if="detail.episodes.length" class="ep-grid">
            <button v-for="(ep, i) in detail.episodes" :key="ep.id" class="ep-btn" :class="{ active: player.current?.bangumiEpId === ep.id }" :title="ep.showTitle" :disabled="playingEpId === ep.id" @click="playEpisode(ep)"><LoaderCircle v-if="playingEpId === ep.id" :size="13" class="spin" /><span class="ep-num mono">{{ i + 1 }}</span><span class="ep-name ellipsis">{{ ep.longTitle || ep.title || ep.showTitle }}</span><span v-if="ep.badge" class="ep-badge">{{ ep.badge }}</span></button>
          </div>
        </template>
      </aside>
    </div>
  </div>
</template>

<style scoped>
.bangumi-view { height: 100%; overflow-y: auto; padding: 10px 30px 40px 18px; }
.eyebrow { font-family: var(--font-mono); font-size: 10.5px; letter-spacing: 0.22em; color: #fb7299; margin-bottom: 4px; }
.bg-logo { display: inline-grid; place-items: center; width: 38px; height: 38px; border-radius: 12px; color: #fff; background: linear-gradient(135deg, #fb7299, #ff8c42); margin-right: 6px; }
.page-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; margin-bottom: 14px; }
.page-head h1 { display: flex; align-items: center; gap: 6px; margin: 0 0 4px; font-size: 25px; font-weight: 700; }
.desc { font-size: 12.5px; line-height: 1.7; margin: 0; }
.subtabs { display: flex; align-items: center; gap: 6px; margin-bottom: 12px; }
.subtab { display: inline-flex; align-items: center; gap: 6px; height: 36px; padding: 0 15px; border-radius: 99px; font-size: 13px; font-weight: 600; color: var(--text-low); transition: all var(--dur-fast); }
.subtab:hover { color: var(--text-hi); background: var(--glass-1); }
.subtab.on { color: #fff; background: linear-gradient(110deg, #fb7299, #ff8c42); box-shadow: 0 8px 22px -8px rgba(251,114,153,0.55); }
.day-tabs { display: flex; gap: 6px; overflow-x: auto; padding: 2px 2px 12px; }
.day-tab { display: flex; flex-direction: column; align-items: center; gap: 2px; min-width: 66px; padding: 8px 10px; border-radius: 14px; color: var(--text-low); background: var(--glass-1); border: 1px solid transparent; flex-shrink: 0; transition: all var(--dur-fast); }
.day-tab:hover { color: var(--text-hi); background: var(--glass-2); }
.day-tab.on { color: #fff; background: linear-gradient(160deg, rgba(251,114,153,0.85), rgba(255,140,66,0.7)); border-color: rgba(255,255,255,0.22); }
.day-tab.today:not(.on) { border-color: rgba(251,114,153,0.45); color: var(--text-hi); }
.day-week { font-size: 12.5px; font-weight: 650; }
.day-date { font-size: 11px; opacity: 0.8; }
.section-head { display: flex; align-items: flex-end; justify-content: space-between; gap: 12px; margin: 10px 4px 12px; }
.section-head h2 { display: flex; align-items: center; gap: 8px; margin: 0; font-size: 19px; font-weight: 700; }
.orange { color: #ff8c42; }
.rank-count { font-size: 12px; font-weight: 400; margin-left: 6px; }
.bangumi-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(178px, 1fr)); gap: 16px 14px; }
.bg-card { display: flex; flex-direction: column; padding: 0; overflow: hidden; border-radius: 16px; text-align: left; color: inherit; cursor: pointer; transition: transform var(--dur-fast), background var(--dur-fast); }
.bg-card:hover { transform: translateY(-3px); background: var(--glass-2); }
.bg-cover { position: relative; aspect-ratio: 3/4; overflow: hidden; background: radial-gradient(circle at 30% 25%, #27466f, #0d1426 78%); }
.bg-cover img { width: 100%; height: 100%; object-fit: cover; display: block; }
.bg-badge { position: absolute; left: 8px; top: 8px; padding: 2px 8px; border-radius: 99px; font-size: 11px; font-weight: 650; color: #fff; background: rgba(8,12,26,0.72); border: 1px solid rgba(255,255,255,0.16); }
.bg-badge.delay { left: auto; right: 8px; background: rgba(220,60,90,0.82); }
.bg-meta { padding: 9px 10px 11px; display: flex; flex-direction: column; gap: 4px; min-width: 0; }
.bg-title { font-size: 13.5px; font-weight: 650; }
.bg-sub { display: flex; align-items: center; gap: 4px; font-size: 11.5px; }
.delay-text { color: #ff9aa9; }
.loading-row { display: flex; align-items: center; justify-content: center; gap: 10px; padding: 48px; color: var(--text-low); font-size: 13px; }
.empty { display: flex; flex-direction: column; align-items: center; gap: 10px; padding: 48px 16px; text-align: center; color: var(--text-low); }
.empty-icon { width: 56px; height: 56px; display: grid; place-items: center; border-radius: 18px; color: #fb7299; background: rgba(251,114,153,0.1); }
.empty h3 { margin: 4px 0 0; color: var(--text-hi); font-size: 17px; font-weight: 650; }
.empty p { margin: 0; max-width: 440px; font-size: 13px; line-height: 1.65; }
.index-filters { display: flex; flex-direction: column; gap: 4px; margin-bottom: 8px; }
.filter-group { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.filter-label { font-size: 12px; min-width: 34px; }
.rank-cats { display: flex; flex-wrap: wrap; gap: 6px; margin: 2px 0 4px; }
.rank-cat { height: 30px; padding: 0 13px; border-radius: 99px; font-size: 12.5px; font-weight: 600; color: var(--text-low); background: var(--glass-1); border: 1px solid transparent; transition: all var(--dur-fast); }
.rank-cat:hover:not(:disabled) { color: var(--text-hi); background: var(--glass-2); }
.rank-cat.on { color: var(--text-hi); background: rgba(251,114,153,0.18); border-color: rgba(251,114,153,0.45); }
.rank-cat:disabled { opacity: 0.55; cursor: default; }
.search-more { display: flex; justify-content: center; padding: 22px 0 4px; }
.search-more-end { text-align: center; font-size: 12px; padding: 22px 0 4px; }
.search-more-error { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 10px; max-width: 680px; margin: 18px auto 4px; padding: 10px 14px; border-radius: 14px; font-size: 12.5px; color: #ffb3c0; }
.detail-mask { position: fixed; inset: 0; z-index: 60; display: flex; justify-content: flex-end; background: rgba(2,4,10,0.55); backdrop-filter: blur(3px); }
.detail-panel { width: min(560px, 96vw); height: 100%; overflow-y: auto; padding: 16px 20px 30px; border-radius: 22px 0 0 22px; }
.detail-head { display: flex; justify-content: space-between; gap: 10px; margin-bottom: 14px; }
.detail-top { display: flex; gap: 16px; align-items: flex-start; }
.detail-top img { width: 132px; aspect-ratio: 3/4; object-fit: cover; border-radius: 14px; flex-shrink: 0; background: #0d1426; }
.detail-top h2 { margin: 0 0 8px; font-size: 20px; font-weight: 700; line-height: 1.35; }
.detail-tags { display: flex; flex-wrap: wrap; gap: 6px; }
.chip { padding: 2px 8px; border-radius: 99px; font-size: 11.5px; background: var(--glass-1); border: 1px solid var(--glass-stroke); }
.chip.cyan { color: #6fd6ff; background: rgba(80,200,255,0.1); border-color: rgba(80,200,255,0.22); }
.detail-new { font-size: 12px; margin: 8px 0 0; }
.detail-eval { font-size: 12.5px; line-height: 1.75; color: var(--text-mid); margin: 8px 0 0; display: -webkit-box; -webkit-line-clamp: 5; -webkit-box-orient: vertical; overflow: hidden; }
.detail-hint { display: inline-flex; align-items: center; gap: 4px; font-size: 11.5px; }
.detail-ep-note { font-size: 12px; color: var(--text-low); margin: 0 4px 8px; }
.ep-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 8px; }
.ep-btn { display: flex; align-items: center; gap: 7px; height: 38px; padding: 0 10px; border-radius: 11px; font-size: 12.5px; color: var(--text-hi); background: var(--glass-1); border: 1px solid transparent; text-align: left; transition: all var(--dur-fast); }
.ep-btn:hover:not(:disabled) { background: var(--glass-2); border-color: var(--glass-stroke); }
.ep-btn.active { color: #fff; background: linear-gradient(110deg, rgba(251,114,153,0.55), rgba(255,140,66,0.45)); border-color: rgba(251,114,153,0.6); }
.ep-btn:disabled { opacity: 0.6; }
.ep-num { font-size: 11px; min-width: 20px; color: var(--text-low); flex-shrink: 0; }
.ep-name { flex: 1; min-width: 0; }
.ep-badge { font-size: 10px; padding: 1px 5px; border-radius: 6px; color: #ffd479; background: rgba(255,212,121,0.12); flex-shrink: 0; }
</style>
