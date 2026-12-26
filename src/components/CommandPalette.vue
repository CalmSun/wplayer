<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { Search, X, CornerDownLeft, HardDrive, Cloud, Tv, Clapperboard, ListMusic, Settings, Home, ArrowRight, Command } from 'lucide-vue-next'
import { useNavStore } from '@/stores/nav'
import { useLibraryStore } from '@/stores/library'
import { usePlayerStore } from '@/stores/player'
import { api, isTauri } from '@/api'
import { LatestSearchGate, remoteSearchNotice } from '@/lib/searchSession'
import { backdropDismissAllowed, isOpeningRepeatedClick } from '@/lib/pickerBackdrop'
import { isPlainEnterSubmit } from '@/lib/replySubmit'
import { modalEscapeAction } from '@/lib/modalKeys'

const nav = useNavStore()
const library = useLibraryStore()
const player = usePlayerStore()
const input = ref<HTMLInputElement | null>(null)
const query = ref('')
const selected = ref(0)
const searching = ref(false)
const remoteSongs = ref<any[]>([])
const remoteVideos = ref<any[]>([])
const searchError = ref('')
let debounce = 0
const onlineSearch = new LatestSearchGate()
// The palette stays mounted while closed, so record each real open and guard only that pointer gesture.
let openedAt = 0

const q = computed(() => query.value.trim().toLowerCase())
const localTracks = computed(() => !q.value ? library.tracks.slice(0, 4) : library.tracks.filter((t) => t.title.toLowerCase().includes(q.value) || t.artist.toLowerCase().includes(q.value) || t.album.toLowerCase().includes(q.value)).slice(0, 6))
const localVideos = computed(() => !q.value ? [] : library.videos.filter((v) => v.title.toLowerCase().includes(q.value)).slice(0, 3))
const commands = computed(() => {
  const all = [
    { id: 'nav-home', label: '前往 声场首页', icon: Home, run: () => nav.go('home') },
    { id: 'nav-local', label: '前往 本地曲库', icon: HardDrive, run: () => nav.go('local') },
    { id: 'nav-netease', label: '前往 网易云音乐', icon: Cloud, run: () => nav.go('netease') },
    { id: 'nav-bili', label: '前往 哔哩哔哩', icon: Tv, run: () => nav.go('bilibili') },
    { id: 'nav-bangumi', label: '前往 番剧时间表', icon: Clapperboard, run: () => nav.go('bangumi') },
    { id: 'nav-playlists', label: '前往 我的歌单', icon: ListMusic, run: () => nav.go('playlists') },
    { id: 'nav-settings', label: '前往 设置', icon: Settings, run: () => nav.go('settings') },
    { id: 'act-theme', label: '切换 极夜 / 晨光 主题', icon: Command, run: () => nav.toggleTheme() },
  ]
  if (!q.value) return all.slice(0, 4)
  return all.filter((c) => c.label.toLowerCase().includes(q.value)).slice(0, 4)
})

interface Row { key: string; group: string; icon: any; title: string; sub: string; badge?: string; run: () => void }
const rows = computed<Row[]>(() => {
  const out: Row[] = []
  for (const c of commands.value) out.push({ key: c.id, group: '命令', icon: c.icon, title: c.label, sub: 'Enter', run: c.run })
  for (const t of localTracks.value) out.push({ key: t.id, group: '本地音乐', icon: HardDrive, title: t.title, sub: t.artist + (t.album ? ' · ' + t.album : ''), badge: t.format, run: () => { void player.playItem(library.trackToItem(t)); nav.paletteOpen = false; nav.bumpOverlay() } })
  for (const v of localVideos.value) out.push({ key: v.id, group: '本地视频', icon: HardDrive, title: v.title, sub: v.format, badge: '视频', run: () => { void player.playItem(library.videoToItem(v)); nav.paletteOpen = false; nav.bumpOverlay() } })
  for (const s of remoteSongs.value) out.push({ key: s.id, group: '网易云音乐', icon: Cloud, title: s.title, sub: s.subtitle, badge: s.badges?.[0], run: () => { void player.playItem(s); nav.paletteOpen = false; nav.bumpOverlay() } })
  for (const v of remoteVideos.value) out.push({ key: v.id, group: '哔哩哔哩', icon: Tv, title: v.title, sub: v.subtitle, badge: '视频', run: () => { void player.playItem(v); nav.paletteOpen = false; nav.bumpOverlay() } })
  return out
})
const grouped = computed(() => {
  const g: Record<string, { row: Row; index: number }[]> = {}
  rows.value.forEach((row, index) => { (g[row.group] ||= []).push({ row, index }) })
  return g
})

function resetOnlineSearch() {
  window.clearTimeout(debounce); debounce = 0
  onlineSearch.invalidate()
  searching.value = false; searchError.value = ''
  remoteSongs.value = []; remoteVideos.value = []
}
watch(() => nav.paletteOpen, async (open) => {
  resetOnlineSearch()
  if (open) { openedAt = performance.now(); query.value = ''; selected.value = 0; await nextTick(); input.value?.focus() }
})
watch(query, () => {
  selected.value = 0
  window.clearTimeout(debounce); debounce = 0
  // Every edit (including clearing the input) supersedes older pending/remote requests immediately.
  onlineSearch.invalidate()
  searching.value = false; searchError.value = ''
  remoteSongs.value = []; remoteVideos.value = []
  const kw = query.value.trim()
  if (!kw || !isTauri()) return
  debounce = window.setTimeout(async () => {
    const token = onlineSearch.begin(kw)
    searching.value = true; searchError.value = ''
    try {
      const [ne, bi] = await Promise.allSettled([api.neSearch(kw, 6, 0), api.biliSearch(kw, 5, 1)])
      if (!onlineSearch.isCurrent(token)) return
      remoteSongs.value = ne.status === 'fulfilled' ? ne.value : []
      remoteVideos.value = bi.status === 'fulfilled' ? bi.value : []
      searchError.value = remoteSearchNotice(ne.status === 'rejected', bi.status === 'rejected')
    } catch {
      if (onlineSearch.isCurrent(token)) searchError.value = remoteSearchNotice(true, true)
    } finally {
      // Closing the palette, clearing input or typing a newer word leaves the newer state untouched.
      if (onlineSearch.isCurrent(token)) searching.value = false
    }
  }, 320)
})
onBeforeUnmount(resetOnlineSearch)
function move(d: number) { if (!rows.value.length) return; selected.value = (selected.value + d + rows.value.length) % rows.value.length; nextTick(() => document.querySelector('.cmd-row.selected')?.scrollIntoView({ block: 'nearest' })) }
function closePalette() { nav.paletteOpen = false; nav.bumpOverlay() }
function onBackdropDown(e: PointerEvent) {
  if (backdropDismissAllowed(openedAt, performance.now())) closePalette()
  else e.preventDefault() // Still part of the opening gesture: keep the auto-focused input from blurring.
}
function onOpeningRepeat(e: MouseEvent) { if (isOpeningRepeatedClick(e.detail, openedAt, performance.now())) { e.preventDefault(); e.stopPropagation() } }
function onEscapeKeydown(e: KeyboardEvent) {
  // Escape cancels the IME candidate while typing a query; only a finished Escape closes the palette.
  if (modalEscapeAction(e) !== 'close') return
  closePalette()
}
function onUpKeydown(e: KeyboardEvent) {
  // Arrow keys while choosing an IME candidate belong to candidate navigation, not to our result list.
  if (e.isComposing || e.keyCode === 229) return
  e.preventDefault()
  move(-1)
}
function onDownKeydown(e: KeyboardEvent) {
  // Only a finished ArrowDown may move the highlighted command/search row.
  if (e.isComposing || e.keyCode === 229) return
  e.preventDefault()
  move(1)
}
function onEnterKeydown(e: KeyboardEvent) {
  // Enter that confirms an IME candidate belongs to the text composition, not to opening the highlighted row.
  if (!isPlainEnterSubmit(e)) return
  e.preventDefault()
  choose()
}
function choose(row?: Row) {
  const r = row ?? rows.value[selected.value]
  if (!r) return
  r.run()
  // Media rows close themselves inside run(); navigation and theme commands only perform their action.
  // Every chosen row must dismiss the palette so it never lingers over the view it just opened.
  if (nav.paletteOpen) closePalette()
}
function searchEverything() { const kw = query.value.trim(); if (!kw) return; nav.searchQuery = kw; nav.globalSearchSeed++; nav.paletteOpen = false; nav.bumpOverlay(); nav.go('search') }
</script>

<template>
  <Teleport to="body">
    <Transition name="cmd">
      <div v-if="nav.paletteOpen" class="cmd-backdrop" @pointerdown.self="onBackdropDown" @mousedown.capture="onOpeningRepeat" @mouseup.capture="onOpeningRepeat" @click.capture="onOpeningRepeat" @dblclick.capture="onOpeningRepeat">
        <div class="cmd glass-strong">
          <div class="cmd-input">
            <Search :size="19" />
            <input ref="input" v-model="query" placeholder="搜索本地曲库、网易云音乐、哔哩哔哩，或输入命令…" spellcheck="false" @keydown.esc="onEscapeKeydown" @keydown.up="onUpKeydown" @keydown.down="onDownKeydown" @keydown.enter="onEnterKeydown" />
            <span v-if="searching" class="mono searching">搜索中…</span>
            <button v-else class="icon-btn" @click="nav.paletteOpen = false; nav.bumpOverlay()"><X :size="17" /></button>
          </div>
          <div class="cmd-results">
            <template v-for="(items, group) in grouped" :key="group">
              <div class="cmd-group">{{ group }}<span v-if="group === '网易云音乐'" class="g-more" @click="searchEverything()">查看全部网易云结果 →</span><span v-else-if="group === '哔哩哔哩'" class="g-more" @click="searchEverything()">查看全部 B 站结果 →</span></div>
              <button v-for="{ row, index } in items" :key="row.key" class="cmd-row" :class="{ selected: index === selected }" @pointerenter="selected = index" @click="choose(row)">
                <div class="row-icon"><component :is="row.icon" :size="16" /></div>
                <div class="grow" style="min-width:0">
                  <div class="row-title ellipsis">{{ row.title }}</div>
                  <div class="row-sub ellipsis">{{ row.sub }}</div>
                </div>
                <span v-if="row.badge" class="chip">{{ row.badge }}</span>
                <CornerDownLeft v-if="index === selected" :size="14" class="enter" />
              </button>
            </template>
            <div v-if="rows.length === 0 && !searching" class="cmd-empty">
              <p class="muted">没有找到匹配的结果。</p>
              <button class="btn sm primary" @click="searchEverything()"><ArrowRight :size="14" /> 在全局搜索中查找「{{ query }}」</button>
            </div>
            <div v-if="rows.length > 0 && query.trim()" class="cmd-foot-search" @click="searchEverything()"><Search :size="13" /> 在完整搜索页查看更多「{{ query.trim() }}」的结果 <ArrowRight :size="13" /></div>
            <div v-if="searchError" class="cmd-err">{{ searchError }}</div>
          </div>
          <div class="cmd-foot">
            <span><kbd>↑</kbd><kbd>↓</kbd> 选择</span><span><kbd>Enter</kbd> 打开 / 播放</span><span><kbd>Esc</kbd> 关闭</span><span class="grow"></span><span class="gradient-text brand-mini">WPlayer 指令中心</span>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.cmd-backdrop { position: fixed; inset: 0; z-index: 150; background: rgba(3,5,12,0.55); backdrop-filter: blur(8px); display: flex; justify-content: center; align-items: flex-start; padding-top: 12vh; }
.cmd { width: min(680px, 92vw); border-radius: 26px; overflow: hidden; box-shadow: var(--shadow-deep), 0 0 0 1px var(--glass-stroke-strong); display: flex; flex-direction: column; max-height: 72vh; }
.cmd-input { display: flex; align-items: center; gap: 12px; padding: 18px 20px; border-bottom: 1px solid var(--glass-stroke); color: var(--text-low); }
.cmd-input input { flex: 1; background: transparent; border: none; outline: none; font-size: 17px; font-weight: 500; color: var(--text-hi); user-select: text; }
.cmd-input input::placeholder { color: var(--text-low); }
.searching { font-size: 11px; color: var(--accent-a); }
.cmd-results { overflow-y: auto; padding: 8px 10px 10px; }
.cmd-group { display: flex; align-items: center; justify-content: space-between; font-family: var(--font-mono); font-size: 10.5px; letter-spacing: 0.16em; text-transform: uppercase; color: var(--text-low); padding: 12px 12px 6px; }
.g-more { font-family: var(--font-display); letter-spacing: 0; text-transform: none; font-size: 12px; color: var(--accent-a); cursor: pointer; }
.g-more:hover { text-decoration: underline; }
.cmd-row { display: flex; align-items: center; gap: 12px; width: 100%; padding: 9px 12px; border-radius: 14px; text-align: left; color: var(--text-mid); transition: background var(--dur-fast), color var(--dur-fast); }
.cmd-row.selected { background: linear-gradient(100deg, color-mix(in srgb, var(--accent-a) 16%, transparent), color-mix(in srgb, var(--accent-b) 12%, transparent)); color: var(--text-hi); }
.row-icon { width: 34px; height: 34px; border-radius: 10px; display: grid; place-items: center; background: var(--glass-2); color: var(--accent-a); flex-shrink: 0; }
.row-title { font-size: 14px; font-weight: 600; }
.row-sub { font-size: 12px; color: var(--text-low); margin-top: 1px; }
.enter { color: var(--accent-a); flex-shrink: 0; }
.cmd-empty { padding: 26px 16px; text-align: center; display: flex; flex-direction: column; align-items: center; gap: 12px; }
.cmd-foot-search { display: flex; align-items: center; justify-content: center; gap: 6px; margin: 12px 6px 2px; padding: 10px; border-radius: 14px; background: var(--glass-1); border: 1px solid var(--glass-stroke); font-size: 12.5px; color: var(--accent-a); cursor: pointer; }
.cmd-foot-search:hover { background: var(--glass-2); }
.cmd-err { text-align: center; color: var(--aurora-amber); font-size: 12px; padding: 8px; }
.cmd-foot { display: flex; align-items: center; gap: 14px; padding: 10px 18px; border-top: 1px solid var(--glass-stroke); font-size: 11.5px; color: var(--text-low); }
.cmd-foot kbd { font-family: var(--font-mono); font-size: 10px; padding: 1px 6px; border-radius: 5px; background: var(--glass-2); border: 1px solid var(--glass-stroke); margin-right: 3px; }
.brand-mini { font-weight: 700; font-size: 12px; letter-spacing: 0.04em; }
.cmd-enter-active, .cmd-leave-active { transition: opacity 0.22s, transform 0.28s var(--ease-out); }
.cmd-enter-from, .cmd-leave-to { opacity: 0; transform: translateY(-10px) scale(0.97); }
</style>
