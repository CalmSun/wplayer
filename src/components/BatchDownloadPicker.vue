<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { X, Download, Search, CheckSquare, Square, LoaderCircle, Music2 } from 'lucide-vue-next'
import type { MediaItem } from '@/api'
import { dlKey, dlPick, dlSelectable } from '@/stores/downloadSelection'
import { backdropDismissAllowed, isOpeningRepeatedClick } from '@/lib/pickerBackdrop'

const props = defineProps<{ items: MediaItem[]; label: string; busy?: boolean; preselect?: boolean }>()
const emit = defineEmits<{ close: []; confirm: [items: MediaItem[]] }>()
const filter = ref('')
// This dialog mounts under the pointer when its launcher is clicked. Its own repeated click events arrive here too.
const openedAt = performance.now()
function onBackdropPointer() { if (backdropDismissAllowed(openedAt, performance.now())) emit('close') }
function onOpeningRepeat(e: MouseEvent) { if (isOpeningRepeatedClick(e.detail, openedAt, performance.now())) { e.preventDefault(); e.stopPropagation() } }
const picked = ref<Set<string>>(new Set())
const candidates = computed(() => Array.from(new Map(props.items.filter(dlSelectable).map((it) => [dlKey(it), it])).values()))
const shown = computed(() => { const q = filter.value.trim().toLowerCase(); return q ? candidates.value.filter((it) => (it.title + ' ' + it.subtitle).toLowerCase().includes(q)) : candidates.value })
const allShown = computed(() => shown.value.length > 0 && shown.value.every((it) => picked.value.has(dlKey(it))))
const chosen = computed(() => candidates.value.filter((it) => picked.value.has(dlKey(it))))
function setPicked(ids: Iterable<string>) { picked.value = new Set(ids) }
function toggle(it: MediaItem) { const k = dlKey(it); const next = new Set(picked.value); if (next.has(k)) next.delete(k); else next.add(k); picked.value = next }
function toggleAll() { const next = new Set(picked.value); for (const it of shown.value) { const k = dlKey(it); if (allShown.value) next.delete(k); else next.add(k) } picked.value = next }
function fmt(ms: number) { const s = Math.floor(Math.max(0, ms || 0) / 1000); return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0') }
function confirm() { if (!chosen.value.length || props.busy) return; emit('confirm', chosen.value) }
function onKey(e: KeyboardEvent) {
  if (e.key !== 'Escape' || e.isComposing) return
  // This dialog is teleported above the queue/player. Own Escape before App's bubble handler can dismiss lower layers.
  e.preventDefault()
  e.stopImmediatePropagation()
  emit('close')
}
onMounted(() => {
  // An explicit list click starts empty (the user is choosing now). Only the global
  // "download selected" action opens the dialog with the checked rows preselected.
  const preselect = props.preselect ? new Set(dlPick.value) : new Set<string>()
  setPicked(candidates.value.filter((it) => preselect.has(dlKey(it))).map(dlKey))
  window.addEventListener('keydown', onKey, true)
})
onBeforeUnmount(() => window.removeEventListener('keydown', onKey, true))
</script>

<template>
  <Teleport to="body">
    <div class="bd-backdrop" @pointerdown.self="onBackdropPointer" @mousedown.capture="onOpeningRepeat" @mouseup.capture="onOpeningRepeat" @click.capture="onOpeningRepeat" @dblclick.capture="onOpeningRepeat">
      <section class="bd-panel glass-strong" role="dialog" aria-modal="true" aria-label="选择要下载的歌曲">
        <header class="bd-head">
          <div class="grow" style="min-width:0"><div class="eyebrow mono">SELECT TRACKS TO DOWNLOAD</div><h3>批量下载 · 选择歌曲</h3><div class="muted sub ellipsis">{{ label }} · 共 {{ candidates.length }} 首可选</div></div>
          <button class="icon-btn" title="关闭" @click="emit('close')"><X :size="18" /></button>
        </header>
        <div class="bd-tools">
          <div class="bd-search"><Search :size="15" /><input v-model="filter" placeholder="筛选歌曲或歌手…" spellcheck="false" /></div>
          <button class="btn sm" @click="toggleAll"><CheckSquare v-if="allShown" :size="14" /><Square v-else :size="14" /> {{ allShown ? '取消当前列表' : '全选当前列表' }}</button>
          <button class="btn sm ghost" :disabled="!picked.size" @click="setPicked([])">清空选择</button>
        </div>
        <div class="bd-list">
          <button v-for="(it, i) in shown" :key="dlKey(it)" class="bd-row" :class="{ on: picked.has(dlKey(it)) }" :aria-pressed="picked.has(dlKey(it))" @click="toggle(it)">
            <CheckSquare v-if="picked.has(dlKey(it))" :size="18" /><Square v-else :size="18" class="unchecked" />
            <span class="bd-idx mono">{{ String(i + 1).padStart(2, '0') }}</span>
            <span class="bd-cover"><img v-if="it.coverUrl" :src="it.coverUrl" alt="" loading="lazy" referrerpolicy="no-referrer" /><Music2 v-else :size="15" /></span>
            <span class="grow" style="min-width:0;text-align:left"><span class="bd-title ellipsis">{{ it.title }}</span><span class="bd-sub muted ellipsis">{{ it.subtitle }}</span></span>
            <span class="bd-dur mono muted">{{ fmt(it.durationMs) }}</span>
          </button>
          <div v-if="!shown.length" class="bd-empty muted">{{ candidates.length ? '没有匹配的歌曲' : '当前列表没有可下载的网易云歌曲' }}</div>
        </div>
        <footer class="bd-foot">
          <div class="grow"><b>已选择 {{ chosen.length }} / {{ candidates.length }} 首</b><div class="muted small">仅下载勾选的歌曲；每首同时保存同名歌词，可随时停止剩余任务。</div></div>
          <button class="btn primary" :disabled="!chosen.length || busy" @click="confirm"><LoaderCircle v-if="busy" :size="15" class="spin" /><Download v-else :size="15" /> {{ busy ? '下载任务进行中' : '下载所选 ' + chosen.length + ' 首' }}</button>
        </footer>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.bd-backdrop { position: fixed; inset: 0; z-index: var(--z-login, 160); background: rgba(3, 6, 15, 0.62); display: grid; place-items: center; padding: 24px; }
.bd-panel { width: min(680px, 94vw); max-height: min(760px, calc(100vh - 60px)); border-radius: 26px; overflow: hidden; display: flex; flex-direction: column; box-shadow: var(--shadow-deep); }
.bd-head { display: flex; align-items: flex-start; gap: 12px; padding: 20px 22px 12px; border-bottom: 1px solid var(--glass-stroke); }
.eyebrow { font-family: var(--font-mono); font-size: 10px; letter-spacing: 0.2em; color: var(--accent-a); margin-bottom: 4px; }
.bd-head h3 { margin: 0; font-size: 20px; font-weight: 740; }
.sub { font-size: 12px; margin-top: 4px; }
.bd-tools { display: flex; align-items: center; gap: 8px; padding: 12px 16px 10px; flex-wrap: wrap; }
.bd-search { display: flex; align-items: center; gap: 8px; flex: 1; min-width: 180px; height: 34px; padding: 0 12px; border-radius: 99px; background: var(--glass-1); border: 1px solid var(--glass-stroke); color: var(--text-low); }
.bd-search input { background: transparent; border: none; outline: none; flex: 1; min-width: 0; color: var(--text-hi); font-size: 13px; user-select: text; }
.bd-list { overflow-y: auto; padding: 2px 12px 10px; flex: 1; min-height: 120px; }
.bd-row { display: flex; align-items: center; gap: 9px; width: 100%; padding: 7px 8px; border-radius: 12px; color: var(--text-low); transition: background var(--dur-fast), color var(--dur-fast); }
.bd-row:hover { background: var(--glass-1); }
.bd-row.on { color: var(--accent-a); background: color-mix(in srgb, var(--accent-a) 9%, transparent); }
.bd-idx { width: 22px; text-align: center; font-size: 11px; opacity: 0.65; }
.bd-cover { width: 34px; height: 34px; border-radius: 8px; overflow: hidden; display: grid; place-items: center; flex-shrink: 0; background: var(--glass-2); }
.bd-cover img { width: 100%; height: 100%; object-fit: cover; }
.bd-title { display: block; font-size: 13px; color: var(--text-hi); font-weight: 600; }
.bd-sub { display: block; font-size: 11.5px; margin-top: 1px; }
.bd-dur { font-size: 11px; flex-shrink: 0; }
.bd-empty { padding: 30px 12px; text-align: center; font-size: 13px; }
.bd-foot { display: flex; align-items: center; gap: 12px; padding: 12px 20px; border-top: 1px solid var(--glass-stroke); background: rgba(8, 12, 25, 0.38); }
.bd-foot b { font-size: 13px; color: var(--text-hi); }
.small { font-size: 11px; margin-top: 2px; }
</style>
