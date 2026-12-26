<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Plus, ListMusic, Trash2, ArrowRight, LoaderCircle } from 'lucide-vue-next'
import { api, isTauri } from '@/api'
import { useLibraryStore } from '@/stores/library'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'
import { createEditQueue } from '@/lib/editQueue'
import { isPlainEnterSubmit } from '@/lib/replySubmit'
import { modalEscapeAction } from '@/lib/modalKeys'

const library = useLibraryStore()
const player = usePlayerStore()
const nav = useNavStore()
const creating = ref(false)
const name = ref('')
const edits = createEditQueue()
const pending = ref(0)
const busy = computed(() => pending.value > 0)
async function runEdit<T>(work: () => Promise<T>): Promise<T> {
  pending.value += 1
  try { return await edits.run(work) } finally { pending.value -= 1 }
}
onMounted(() => { if (isTauri()) void library.refreshPlaylists() })
async function create() {
  const n = name.value.trim(); if (!n || busy.value) return
  try {
    await runEdit(async () => {
      await api.playlistCreate(n)
      await library.refreshPlaylists()
    })
    name.value = ''; creating.value = false; player.toast('歌单已创建', 'success')
  } catch (e) { player.toast((e as Error).message || '创建歌单失败', 'error') }
}
function onCreateKeydown(e: KeyboardEvent) {
  // Enter that confirms an IME candidate belongs to the text composition, not to playlist creation.
  if (!isPlainEnterSubmit(e)) return
  e.preventDefault()
  void create()
}
function onCreateEscape(e: KeyboardEvent) {
  // Escape while choosing an IME candidate cancels that candidate, not the unsaved creation form.
  if (modalEscapeAction(e) !== 'close') return
  if (!busy.value) creating.value = false
}
async function remove(id: string, n: string) {
  if (busy.value || !window.confirm(`删除歌单「${n}」？此操作不会删除本地音乐文件。`)) return
  try {
    await runEdit(async () => {
      await api.playlistDelete(id)
      await library.refreshPlaylists()
    })
    player.toast('歌单已删除', 'success')
  } catch (e) { player.toast((e as Error).message || '删除歌单失败', 'error') }
}
function open(p: any) { nav.go('playlist-detail', { playlistId: p.id, title: p.name }) }
</script>

<template>
  <div class="view playlists-view">
    <header class="page-head">
      <div><div class="eyebrow mono">YOUR COLLECTIONS</div><h1><ListMusic :size="28" /> 我的歌单</h1><p class="muted desc">把本地音乐、网易云歌曲与 B 站视频混排进同一张歌单，随心收藏你的声场时刻。</p></div>
      <button class="btn primary" @click="creating = true"><Plus :size="16" /> 新建歌单</button>
    </header>

    <div v-if="creating" class="create-bar glass fade-up">
      <input v-model="name" class="input" placeholder="给歌单起个名字，例如「深夜极光」" maxlength="40" @keydown.enter="onCreateKeydown" @keydown.esc="onCreateEscape" />
      <button class="btn primary" :disabled="busy || !name.trim()" @click="create"><LoaderCircle v-if="busy" :size="14" class="spin" /><Plus v-else :size="15" /> 创建</button>
      <button class="btn ghost" :disabled="busy" @click="creating = false">取消</button>
    </div>

    <div v-if="library.playlists.length" class="pl-grid">
      <div v-for="p in library.playlists" :key="p.id" class="pl-tile glass" @click="open(p)">
        <div class="pl-art">
          <img v-if="p.cover" :src="p.cover" alt="" />
          <div v-else class="pl-fallback"><ListMusic :size="34" /><span class="pl-count mono">{{ p.trackCount }}</span></div>
          <span class="pl-arrow"><ArrowRight :size="18" /></span>
        </div>
        <div class="pl-foot">
          <div class="grow" style="min-width:0"><div class="pl-name ellipsis">{{ p.name }}</div><div class="muted pl-meta">{{ p.trackCount }} 首 · {{ new Date(p.updatedAt).toLocaleDateString('zh-CN') }}</div></div>
          <button class="icon-btn del" title="删除歌单" :disabled="busy" @click.stop="remove(p.id, p.name)"><Trash2 :size="15" /></button>
        </div>
      </div>
    </div>
    <div v-else class="empty big-empty">
      <div class="empty-icon"><ListMusic :size="32" /></div>
      <h3>还没有自己的歌单</h3>
      <p>新建一张歌单，再在本地曲库或网易云歌曲行的操作区点击「加入歌单」，把喜欢的本地曲目和在线歌曲收进来。</p>
      <button class="btn primary" @click="creating = true"><Plus :size="16" /> 新建歌单</button>
    </div>
  </div>
</template>

<style scoped>
.playlists-view { height: 100%; overflow-y: auto; padding: 10px 30px 40px 18px; }
.page-head { display: flex; align-items: flex-end; justify-content: space-between; gap: 16px; margin: 6px 4px 18px; flex-wrap: wrap; }
.eyebrow { font-family: var(--font-mono); font-size: 10.5px; letter-spacing: 0.22em; color: var(--accent-a); margin-bottom: 6px; }
.page-head h1 { margin: 0; font-size: 32px; font-weight: 760; letter-spacing: -0.025em; display: flex; align-items: center; gap: 12px; }
.desc { margin: 8px 0 0; font-size: 13px; max-width: 560px; }
.create-bar { display: flex; gap: 10px; padding: 12px; border-radius: 20px; margin-bottom: 18px; align-items: center; }
.create-bar .input { flex: 1; user-select: text; }
.pl-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 18px; }
.pl-tile { padding: 10px; border-radius: 22px; cursor: pointer; transition: transform var(--dur-med) var(--ease-out), background var(--dur-fast); }
.pl-tile:hover { transform: translateY(-4px); background: var(--glass-2); }
.pl-art { position: relative; aspect-ratio: 1; border-radius: 16px; overflow: hidden; background: radial-gradient(circle at 30% 25%, color-mix(in srgb, var(--accent-a) 40%, #0c1124), color-mix(in srgb, var(--accent-b) 46%, #0c1124) 70%, #0a0e1e); }
.pl-art img { width: 100%; height: 100%; object-fit: cover; }
.pl-fallback { width: 100%; height: 100%; display: grid; place-items: center; color: rgba(255,255,255,0.82); position: relative; }
.pl-count { position: absolute; left: 12px; top: 10px; font-size: 13px; font-weight: 700; padding: 2px 9px; border-radius: 99px; background: rgba(5,8,18,0.5); color: #fff; }
.pl-arrow { position: absolute; right: 12px; bottom: 12px; width: 38px; height: 38px; border-radius: 50%; display: grid; place-items: center; color: #050a14; background: linear-gradient(135deg, var(--accent-a), var(--accent-b)); opacity: 0; transform: translateY(6px); transition: all 0.3s var(--ease-spring); }
.pl-tile:hover .pl-arrow { opacity: 1; transform: none; }
.pl-foot { display: flex; align-items: center; gap: 6px; padding: 11px 4px 3px; }
.pl-name { font-size: 14.5px; font-weight: 650; }
.pl-meta { font-size: 12px; margin-top: 2px; }
.del:hover { color: #ff8a9c; }
.big-empty { margin-top: 36px; }
.big-empty .empty-icon { width: 88px; height: 88px; border-radius: 28px; }
</style>
