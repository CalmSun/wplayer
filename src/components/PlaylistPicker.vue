<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { X, ListMusic, Plus, Check, LoaderCircle } from 'lucide-vue-next'
import { api, isTauri } from '@/api'
import { useLibraryStore } from '@/stores/library'
import { usePlayerStore } from '@/stores/player'
import { playlistPickItem, closePlaylistPicker } from '@/stores/playlistPicker'
import { saveBelongsToSession } from '@/lib/editQueue'
import { backdropDismissAllowed, isOpeningRepeatedClick } from '@/lib/pickerBackdrop'
import { isPlainEnterSubmit } from '@/lib/replySubmit'

const library = useLibraryStore()
const player = usePlayerStore()
const newName = ref('')
const creating = ref(false)
const chosen = ref('')
const filter = ref('')
const savingToPlaylist = ref(false)
// Every real open is a separate UI session. A late completion from an earlier open must never
// close a reopened picker, clear its busy state or toast about the wrong song.
let pickerSession = 0
// Monotonic timestamp of the opening gesture, used only for outside-pointer dismissal.
let openedAt = 0
const item = computed(() => playlistPickItem.value)
const shown = computed(() => { const q = filter.value.trim().toLowerCase(); return q ? library.playlists.filter((p) => p.name.toLowerCase().includes(q)) : library.playlists })
watch(item, (value, oldValue) => {
  // Any switch to a different song is a new UI session, even without an intermediate close.
  if (value && value !== oldValue) {
    pickerSession += 1
    openedAt = performance.now()
    chosen.value = 'idle'; creating.value = false; filter.value = ''; newName.value = ''; savingToPlaylist.value = false
    void library.refreshPlaylists()
  }
})
function close() { closePlaylistPicker() }
// Buttons sit under the pointer when the picker mounts, so the second press of a double-click lands on the backdrop.
// Keep explicit close/Escape immediate; ignore a backdrop press that belongs to the opening gesture.
function onBackdropDown() { if (backdropDismissAllowed(openedAt, performance.now())) close() }
// An existing playlist row can sit under that same pointer position. Swallow only the repeated mouse events of
// the opening gesture so the second click cannot pick a playlist, while ordinary single clicks still select one.
function onOpeningRepeat(e: MouseEvent) { if (isOpeningRepeatedClick(e.detail, openedAt, performance.now())) { e.preventDefault(); e.stopPropagation() } }
function isSameOpen(session: number) { return saveBelongsToSession(session, pickerSession, !!item.value) }
async function createAndAdd() {
  const name = newName.value.trim()
  if (!name || !item.value || savingToPlaylist.value || creating.value) return
  const session = pickerSession
  const source = item.value
  creating.value = true
  let created: { id: string; name: string } | null = null
  try {
    const p = await api.playlistCreate(name)
    created = { id: p.id, name: p.name || name }
    if (isSameOpen(session)) newName.value = ''
    await library.refreshPlaylists()
  } catch (e) { player.toast((e as Error).message || '创建歌单失败', 'error') } finally { if (isSameOpen(session)) creating.value = false }
  // The collection exists in SQLite even if this picker was closed/reopened during creation.
  // Keep the item captured when the user asked to create-and-add; only UI feedback is session-scoped.
  if (created) await add(created.id, source, session, created.name)
}
function onCreateKeydown(e: KeyboardEvent) {
  // Enter that confirms an IME candidate belongs to composition; do not create/add a playlist until it ends.
  if (!isPlainEnterSubmit(e)) return
  e.preventDefault()
  void createAndAdd()
}
async function add(id: string, source = item.value, session = pickerSession, knownName?: string) {
  if (!source) return
  const ownsUi = () => isSameOpen(session)
  // Only a click in the currently open session can be rejected as a duplicate busy action.
  // A completed create from an earlier open still commits its captured song in the background.
  if (ownsUi() && (savingToPlaylist.value || creating.value)) return
  if (ownsUi()) { savingToPlaylist.value = true; chosen.value = id }
  try {
    await api.playlistAdd(id, source)
    await library.refreshPlaylists()
    if (!ownsUi()) return
    const name = knownName || library.playlists.find((p) => p.id === id)?.name || '歌单'
    player.toast('已加入歌单「' + name + '」', 'success')
    close()
  } catch (e) {
    if (ownsUi()) chosen.value = ''
    player.toast((e as Error).message || '加入歌单失败', 'error')
  } finally {
    // Never let an old completion clear or leave behind the busy state of a newer open.
    if (ownsUi()) savingToPlaylist.value = false
  }
}
function onKey(e: KeyboardEvent) {
  // The component stays mounted while closed, so only an actually open picker may own Escape.
  if (!item.value || e.key !== 'Escape' || e.isComposing) return
  // The picker is the topmost dialog: capture Escape before App's bubble-phase handler can dismiss a queue/stage beneath it.
  // preventDefault also keeps WebView/browser Escape defaults from acting while the dialog is open.
  e.preventDefault()
  e.stopImmediatePropagation()
  close()
}
onMounted(() => window.addEventListener('keydown', onKey, true))
onBeforeUnmount(() => window.removeEventListener('keydown', onKey, true))
</script>

<template>
  <Teleport to="body">
    <div v-if="item" class="pp-backdrop" @pointerdown.self="onBackdropDown" @mousedown.capture="onOpeningRepeat" @mouseup.capture="onOpeningRepeat" @click.capture="onOpeningRepeat" @dblclick.capture="onOpeningRepeat">
      <section class="pp-panel glass-strong" role="dialog" aria-modal="true" aria-label="加入歌单">
        <header class="pp-head"><div class="grow" style="min-width:0"><div class="eyebrow mono">ADD TO PLAYLIST</div><h3>加入歌单</h3><div class="muted sub ellipsis">{{ item.title }} · {{ item.subtitle }}</div></div><button class="icon-btn" title="关闭" @click="close"><X :size="18" /></button></header>
        <div class="pp-create"><input v-model="newName" maxlength="40" placeholder="新建歌单，例如「深夜循环」" class="input" @keydown.enter="onCreateKeydown" /><button class="btn primary sm" :disabled="!newName.trim() || savingToPlaylist || creating" @click="createAndAdd"><LoaderCircle v-if="creating" :size="14" class="spin" /><Plus v-else :size="14" /> 新建并加入</button></div>
        <div v-if="library.playlists.length > 4" class="pp-filter"><input v-model="filter" class="input" placeholder="筛选我的歌单…" /></div>
        <div class="pp-list">
          <button v-for="p in shown" :key="p.id" class="pp-row" :class="{ chosen: chosen === p.id }" :disabled="savingToPlaylist || creating" @click="add(p.id, item ?? undefined)"><span class="pp-cover"><img v-if="p.cover" :src="p.cover" alt="" loading="lazy" /><ListMusic v-else :size="18" /></span><span class="grow" style="min-width:0;text-align:left"><span class="pp-name ellipsis">{{ p.name }}</span><span class="muted pp-meta">{{ p.trackCount }} 首</span></span><span class="pp-go"><LoaderCircle v-if="savingToPlaylist && chosen === p.id" :size="16" class="spin" /><Check v-else-if="chosen === p.id" :size="16" /><Plus v-else :size="16" /></span></button>
          <div v-if="!shown.length" class="pp-empty muted">{{ library.playlists.length ? '没有匹配的歌单' : '还没有自定义歌单，新建一张吧。' }}</div>
        </div>
        <footer class="pp-foot muted">歌单保存在本机 SQLite；播放队列不会受影响。</footer>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.pp-backdrop { position: fixed; inset: 0; z-index: var(--z-login,160); display: grid; place-items: center; background: rgba(3,6,15,.6); padding: 22px; }
.pp-panel { width: min(470px,94vw); max-height: min(650px,calc(100vh - 48px)); display: flex; flex-direction: column; border-radius: 24px; overflow: hidden; box-shadow: var(--shadow-deep); }
.pp-head { display:flex; align-items:flex-start; gap:10px; padding: 20px 20px 12px; }
.eyebrow { font-family: var(--font-mono); font-size: 10px; letter-spacing: .2em; color: var(--accent-a); margin-bottom: 3px; }
.pp-head h3 { margin: 0; font-size: 20px; font-weight: 740; }
.sub { font-size: 12px; margin-top: 3px; }
.pp-create { padding: 2px 18px 12px; display: flex; gap: 8px; align-items: center; }
.pp-create .input { flex: 1; min-width: 0; height: 36px; font-size: 12.5px; }
.pp-filter { padding: 0 18px 8px; }
.pp-filter .input { height: 32px; font-size: 12px; }
.pp-list { flex: 1; overflow-y: auto; padding: 2px 12px 10px; min-height: 86px; }
.pp-row { display: flex; align-items: center; gap: 11px; width: 100%; padding: 8px 10px; border-radius: 14px; color: var(--text-mid); transition: background var(--dur-fast), color var(--dur-fast); }
.pp-row:hover:not(:disabled), .pp-row.chosen { background: color-mix(in srgb, var(--accent-a) 9%, transparent); color: var(--text-hi); }
.pp-cover { width: 38px; height: 38px; border-radius: 10px; overflow: hidden; display: grid; place-items: center; background: var(--glass-2); color: var(--accent-a); flex-shrink: 0; }
.pp-cover img { width: 100%; height: 100%; object-fit: cover; }
.pp-name { display:block; font-size: 13px; font-weight: 650; text-align: left; }
.pp-meta { display:block; font-size:11px; text-align:left; margin-top:2px; }
.pp-go { color: var(--accent-a); display:grid; place-items:center; width: 28px; height:28px; flex-shrink:0; }
.pp-empty { padding: 24px 12px; text-align:center; font-size: 12.5px; }
.pp-foot { padding: 10px 18px 14px; border-top: 1px solid var(--glass-stroke); font-size: 11px; }
</style>
