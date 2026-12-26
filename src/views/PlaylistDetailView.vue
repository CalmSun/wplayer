<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ArrowLeft, Play, Shuffle, ListMusic, Trash2, LoaderCircle, Plus, GripVertical, ArrowUp, ArrowDown, Pencil, Check, X } from 'lucide-vue-next'
import { useRoute } from 'vue-router'
import { api, isTauri, type MediaItem, type PlayEntry } from '@/api'
import { useNavStore } from '@/stores/nav'
import { usePlayerStore } from '@/stores/player'
import { useLibraryStore } from '@/stores/library'
import { createSortable } from '@/lib/sortable'
import { createEditQueue } from '@/lib/editQueue'
import { modalEscapeAction } from '@/lib/modalKeys'
import TrackRow from '@/components/TrackRow.vue'

const route = useRoute()
const nav = useNavStore()
const player = usePlayerStore()
const library = useLibraryStore()
const entries = ref<PlayEntry[]>([])
const loading = ref(false)
const playlistId = computed(() => String(route.params.id ?? ''))
const playlist = computed(() => library.playlists.find((p) => p.id === playlistId.value))
const title = computed(() => playlist.value?.name ?? '歌单')
const items = computed<MediaItem[]>(() => entries.value.map((e) => { try { return JSON.parse(e.itemJson) as MediaItem } catch { return null } }).filter(Boolean) as MediaItem[])
const edits = createEditQueue()
const pendingEdits = ref(0)
const moving = computed(() => pendingEdits.value > 0)
const renameBusy = computed(() => moving.value)
let loadSeq = 0
let alive = true
async function runEdit<T>(work: () => Promise<T>): Promise<T> {
  pendingEdits.value += 1
  try { return await edits.run(work) } finally { pendingEdits.value -= 1 }
}
async function load() {
  if (!isTauri() || !playlistId.value) return
  const id = playlistId.value; const seq = ++loadSeq
  loading.value = true
  try {
    const fresh = await api.playlistItems(id)
    if (alive && seq === loadSeq && playlistId.value === id) entries.value = fresh
  } catch (e) { if (alive && seq === loadSeq && playlistId.value === id) player.toast((e as Error).message || '读取歌单失败', 'error') }
  finally { if (alive && seq === loadSeq && playlistId.value === id) loading.value = false }
}
async function reorder(from: number, to: number) {
  const id = playlistId.value
  if (moving.value || from === to || !id) return
  const old = entries.value
  const rows = [...old]; const moved = rows.splice(from, 1)[0]; if (!moved) return; rows.splice(to, 0, moved)
  order.finish(); entries.value = rows
  try {
    await runEdit(async () => {
      await api.playlistReorder(id, old[from].position, old[to].position)
      const fresh = await api.playlistItems(id)
      if (playlistId.value === id) entries.value = fresh
      await library.refreshPlaylists()
    })
  } catch (err) {
    if (playlistId.value === id) { entries.value = old; player.toast((err as Error).message || '保存歌单顺序失败', 'error'); void load() }
  }
}
const order = createSortable<MediaItem>({ count: () => items.value.length, move: (from, to) => { void reorder(from, to) }, itemKey: (it) => it.id })
// Bind the sortable controller to the rendered rows so drag targets can be measured.
const sortList = order.list
function nudge(i: number, delta: number) { const to = i + delta; if (!moving.value && to >= 0 && to < entries.value.length) void reorder(i, to) }
async function remove(i: number) {
  const id = playlistId.value
  const e = entries.value[i]
  if (!e || moving.value || !id) return
  try {
    await runEdit(async () => {
      await api.playlistRemove(id, e.position)
      const fresh = await api.playlistItems(id)
      if (playlistId.value === id) entries.value = fresh
      await library.refreshPlaylists()
    })
  } catch (err) {
    player.toast((err as Error).message || '移除曲目失败', 'error')
    // A stale position means the displayed rows are outdated; reload authoritative data after failure.
    if (playlistId.value === id) void load()
  }
}
const renaming = ref(false), renameText = ref('')
function onRenameEscape(e: KeyboardEvent) {
  // Escape that cancels an IME candidate must keep the rename draft instead of leaving inline edit mode.
  if (modalEscapeAction(e) !== 'close') return
  renaming.value = false
}
function beginRename() { if (moving.value) return; renameText.value = title.value; renaming.value = true }
async function saveRename() {
  const id = playlistId.value
  const name = renameText.value.trim()
  if (!name || renameBusy.value || !id) return
  if (name === title.value) { renaming.value = false; return }
  try {
    await runEdit(async () => {
      await api.playlistRename(id, name)
      await library.refreshPlaylists()
    })
    if (playlistId.value === id) { renaming.value = false; player.toast('歌单已重命名', 'success') }
  } catch (err) { player.toast((err as Error).message || '重命名失败', 'error') }
}
function play(i: number) { void player.playQueue(items.value, i) }
function playAll() { if (items.value.length) void player.playQueue(items.value, 0) }
function shuffle() { if (!items.value.length) return; void player.playQueue(items.value, Math.floor(Math.random() * items.value.length)); player.shuffle = true }
watch(() => route.params.id, () => { renaming.value = false; void load() })
onMounted(() => { alive = true; if (!library.playlists.length) void library.refresh(); void load() })
onBeforeUnmount(() => { alive = false; loadSeq += 1 })
</script>

<template>
  <div class="view detail-view">
    <div class="d-head">
      <button class="icon-btn" title="返回我的歌单" @click="nav.go('playlists')"><ArrowLeft :size="18" /></button>
      <div class="d-cover"><ListMusic :size="40" /></div>
      <div class="grow" style="min-width:0">
        <div class="eyebrow mono">CUSTOM PLAYLIST</div>
        <form v-if="renaming" class="d-rename" @submit.prevent="saveRename"><input v-model="renameText" maxlength="40" aria-label="歌单名称" @keydown.esc="onRenameEscape" autofocus /><button class="btn sm primary" :disabled="renameBusy || !renameText.trim()" type="submit"><Check :size="14" /> 保存</button><button class="btn sm" type="button" @click="renaming = false"><X :size="14" /></button></form>
        <h1 v-else class="ellipsis">{{ title }} <button class="icon-btn d-rename-btn" title="重命名歌单" :disabled="moving" @click="beginRename"><Pencil :size="15" /></button></h1>
        <div class="muted d-sub">{{ entries.length }} 首曲目 · 本地 / 网易云 / B 站混排</div>
        <div class="row gap-8" style="margin-top:12px">
          <button class="btn primary" :disabled="!entries.length" @click="playAll"><Play :size="15" fill="currentColor" /> 播放全部</button>
          <button class="btn" :disabled="!entries.length" @click="shuffle"><Shuffle :size="15" /> 随机播放</button>
        </div>
      </div>
    </div>
    <div v-if="loading" class="loading-row"><LoaderCircle :size="22" class="spin" /><span>载入歌单…</span></div>
    <div v-else-if="items.length === 0" class="empty"><div class="empty-icon"><ListMusic :size="28" /></div><h3>这张歌单还是空的</h3><p>从本地曲库、网易云或 B 站曲目的「加入歌单」中添加音乐。</p></div>
    <div v-else ref="sortList" class="glass list-card sort-list" :class="{ 'sort-locked': moving }">
      <div class="sort-hint"><GripVertical :size="13" /> 按住左侧手柄拖动，支持向上/向下跨越；也可用上移、下移按钮。顺序自动保存，当前播放不中断。</div>
      <div v-for="(it, i) in items" :key="it.id + ':' + entries[i].position" data-sort-row class="sort-row" :class="{ 'drag-source': order.dragging.value === i, 'drop-before': order.over.value === i && !order.overAfter.value && order.dragging.value !== i && order.dragging.value >= 0, 'drop-after': order.over.value === i && order.overAfter.value && order.dragging.value !== i && order.dragging.value >= 0 }">
        <TrackRow :item="it" :index="i" show-index show-cover show-album sortable @dragstart="order.start(i, $event)" @play="() => play(i)" @add="player.enqueue([$event], true)" @remove="remove(i)" :editing="moving" />
        <div class="sort-actions"><button class="icon-btn sm" :disabled="i === 0 || moving" title="上移" @click="nudge(i, -1)"><ArrowUp :size="14" /></button><button class="icon-btn sm" :disabled="i === items.length - 1 || moving" title="下移" @click="nudge(i, 1)"><ArrowDown :size="14" /></button></div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.detail-view { height: 100%; overflow-y: auto; padding: 10px 30px 40px 18px; }
.d-head { display: flex; align-items: center; gap: 18px; margin: 8px 4px 20px; }
.d-cover { width: 140px; height: 140px; border-radius: 24px; display: grid; place-items: center; flex-shrink: 0; color: rgba(255,255,255,0.85); background: radial-gradient(circle at 30% 25%, color-mix(in srgb, var(--accent-a) 36%, #0c1124), #101a2e 75%); box-shadow: var(--shadow-soft); border: 1px solid var(--glass-stroke); }
.eyebrow { font-family: var(--font-mono); font-size: 10.5px; letter-spacing: 0.22em; color: var(--accent-a); margin-bottom: 4px; }
.d-head h1 { margin: 0; font-size: 32px; font-weight: 760; letter-spacing: -0.025em; display: flex; align-items: center; gap: 8px; }
.d-rename-btn { color: var(--text-low); width: 30px; height: 30px; flex-shrink: 0; }
.d-rename { display: flex; gap: 6px; align-items: center; max-width: 520px; }
.d-rename input { height: 38px; border-radius: 12px; padding: 0 12px; min-width: 0; flex: 1; background: var(--glass-1); border: 1px solid var(--glass-stroke-strong); color: var(--text-hi); font-size: 20px; font-weight: 700; outline: none; user-select: text; }
.d-sub { font-size: 13px; margin-top: 4px; }
.list-card { border-radius: 24px; padding: 8px 6px 10px; }
.sort-hint { display: flex; align-items: center; gap: 6px; color: var(--text-low); font-size: 12px; padding: 9px 14px 8px; flex-wrap: wrap; }
.sort-list { overflow: visible; }
.sort-row { position: relative; display: flex; align-items: center; border-radius: 14px; transition: background var(--dur-fast); }
.sort-row > :deep(.trow) { flex: 1; min-width: 0; padding-right: 0; }
.sort-actions { display: flex; align-items: center; gap: 1px; padding: 0 6px 0 2px; flex-shrink: 0; }
.sort-actions .icon-btn { width: 28px; height: 28px; color: var(--text-low); }
.sort-actions .icon-btn:hover:not(:disabled) { color: var(--accent-a); }
.sort-row.drag-source { opacity: 0.42; background: color-mix(in srgb, var(--accent-a) 8%, transparent); }
.sort-row.drop-before { box-shadow: inset 0 2px 0 0 var(--accent-a); }
.sort-row.drop-after { box-shadow: inset 0 -2px 0 0 var(--accent-a); }
.loading-row { display: flex; align-items: center; justify-content: center; gap: 10px; padding: 44px; color: var(--text-low); font-size: 13px; }
</style>
