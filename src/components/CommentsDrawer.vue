<script setup lang="ts">
// Universal comments drawer for NetEase songs and Bilibili videos.
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { X, Heart, MessageCircle, LoaderCircle, Send, Flame, Clock3, ThumbsUp, CornerDownRight, ChevronDown, RefreshCw } from 'lucide-vue-next'
import { api, isTauri } from '@/api'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'
import { useLibraryStore } from '@/stores/library'

const props = defineProps<{ provider: 'netease' | 'bilibili'; id: number; aid?: number; bvid?: string; title: string; subtitle?: string; initialMode?: 'hot' | 'time' }>()
const emit = defineEmits<{ close: [] }>()
const player = usePlayerStore()
const nav = useNavStore()
const library = useLibraryStore()
const resolvedAid = ref(0)
const loading = ref(false)
const loadingMore = ref(false)
const error = ref('')
const hot = ref<any[]>([])
const list = ref<any[]>([])
const total = ref(0)
const more = ref(false)
const cursor = ref('0')
const mode = ref<'hot' | 'time'>(props.initialMode === 'time' ? 'time' : 'hot')
const likedLocal = ref<Record<string, boolean>>({})
const pendingLikes = ref<Record<string, boolean>>({})
const repliesOpen = ref<Record<string, boolean>>({})
const replies = ref<Record<string, any[]>>({})
const repliesLoading = ref<Record<string, boolean>>({})
const replyText = ref('')
const replyTarget = ref<string>('')
const sending = ref(false)

const providerLabel = computed(() => props.provider === 'netease' ? '网易云音乐' : '哔哩哔哩')

function timeAgo(ms: number): string {
  if (!ms) return ''
  const diff = Date.now() - ms
  const m = Math.floor(diff / 60000); if (m < 1) return '刚刚'; if (m < 60) return m + ' 分钟前'
  const h = Math.floor(m / 60); if (h < 24) return h + ' 小时前'
  const d = Math.floor(h / 24); if (d < 30) return d + ' 天前'
  return new Date(ms).toLocaleDateString('zh-CN')
}
function fmtCount(n: number) { return n >= 10000 ? (n / 10000).toFixed(1) + '万' : String(n) }

async function load(reset = true) {
  if (!isTauri()) return
  if (reset) { loading.value = true; error.value = ''; list.value = []; hot.value = []; cursor.value = '0' } else loadingMore.value = true
  try {
    if (props.provider === 'netease') {
      const offset = reset ? 0 : list.value.length
      // 「热门评论」走热门列表；「最新评论」走 sortType=2 语义（合并热门与普通评论后按时间倒序），由 kaoyan-helper 同款逻辑实现。
      const p = mode.value === 'time' ? await api.neCommentsLatest(props.id, 20, offset, reset ? 0 : Date.now()) : await api.neCommentsPage(props.id, 20, offset)
      if (reset) { hot.value = mode.value === 'time' ? [] : (p.hot ?? []); total.value = p.total ?? 0 }
      list.value = reset ? [...(p.comments ?? [])] : [...list.value, ...(p.comments ?? [])]
      more.value = list.value.length < (p.total ?? 0) && (p.comments?.length ?? 0) >= 20
    } else {
      if (!resolvedAid.value) { if (props.aid && props.aid > 0) resolvedAid.value = props.aid; else if (props.bvid) { const d = await api.biliView(props.bvid); resolvedAid.value = d.aid || 0 } }
      const aid = resolvedAid.value
      if (!aid) throw new Error('无法解析视频 aid，请稍后重试')
      const next = reset ? 0 : Number(cursor.value || '0')
      const p = await api.biliComments(aid, mode.value === 'hot' ? 3 : 2, next)
      if (reset) { hot.value = p.hot ?? []; total.value = p.total ?? 0 }
      list.value = reset ? [...(p.replies ?? [])] : [...list.value, ...(p.replies ?? [])]
      cursor.value = p.cursor || '0'
      more.value = !!p.more
    }
  } catch (e) { error.value = (e as Error).message || '评论加载失败' } finally { loading.value = false; loadingMore.value = false }
}
async function switchMode(m: 'hot' | 'time') { if (mode.value === m) return; mode.value = m; await load(true) }
async function likeComment(c: any, fromHot = false) {
  if (!isTauri()) return
  const key = String(c.id)
  if (props.provider === 'netease') {
    if (!library.neteaseAccount) { player.toast('登录网易云音乐后才能给评论点赞', 'info'); return }
    if (pendingLikes.value[key]) return
    const was = likedLocal.value[key] ?? !!c.liked
    const next = !was
    const prevCount = c.likedCount ?? 0
    // 乐观更新界面，失败时严格回滚（与 kaoyan-helper 一致）
    likedLocal.value = { ...likedLocal.value, [key]: next }; c.liked = next; c.likedCount = Math.max(0, prevCount + (next ? 1 : -1))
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
    const next = !(likedLocal.value[key] ?? !!c.likedSelf)
    try { await api.biliCommentAction(next ? 'like' : 'unlike', aid, c.id); likedLocal.value = { ...likedLocal.value, [key]: next }; c.liked = Math.max(0, (c.liked ?? 0) + (next ? 1 : -1)); c.likedSelf = next } catch (e) { player.toast((e as Error).message, 'error') }
  }
}
async function toggleReplies(c: any) {
  if (props.provider !== 'bilibili') return
  const key = String(c.id)
  if (repliesOpen.value[key]) { repliesOpen.value = { ...repliesOpen.value, [key]: false }; return }
  repliesOpen.value = { ...repliesOpen.value, [key]: true }
  if (replies.value[key]?.length) return
  repliesLoading.value = { ...repliesLoading.value, [key]: true }
  try { const p = await api.biliReplies(resolvedAid.value || props.aid || 0, c.id, 1); replies.value = { ...replies.value, [key]: p.replies ?? [] } } catch (e) { player.toast((e as Error).message, 'error') } finally { repliesLoading.value = { ...repliesLoading.value, [key]: false } }
}
function startReply(c: any) { replyTarget.value = String(c.id); if (props.provider === 'bilibili') { if (!repliesOpen.value[String(c.id)]) void toggleReplies(c) } }
async function sendReply() {
  if (!replyText.value.trim() || props.provider !== 'bilibili') return
  if (!library.biliNav?.loggedIn) { player.toast('登录哔哩哔哩后才能回复评论', 'info'); return }
  sending.value = true
  try { await api.biliCommentAction('add', resolvedAid.value || props.aid || 0, Number(replyTarget.value), replyText.value.trim()); player.toast('回复已发送', 'success'); replyText.value = ''; replies.value = { ...replies.value, [replyTarget.value]: [] }; const c = [...hot.value, ...list.value].find((x) => String(x.id) === replyTarget.value); if (c) await toggleReplies(c) } catch (e) { player.toast((e as Error).message, 'error') } finally { sending.value = false }
}
function openUser(mid?: number, name?: string) { player.toast('用户：' + (name ?? ''), 'info') }
watch(() => [props.id, props.provider, props.bvid, props.initialMode], () => { resolvedAid.value = 0; mode.value = props.initialMode === 'time' ? 'time' : 'hot'; void load(true) })
onMounted(() => { nav.bumpOverlay(); void load(true) })
onBeforeUnmount(() => { nav.bumpOverlay() })
</script>

<template>
  <Teleport to="body">
    <Transition name="cm-drawer">
      <div class="cmb-backdrop" @pointerdown.self="emit('close')">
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
              <template v-if="hot.length">
                <div class="cmb-section"><Flame :size="13" /> 热门评论</div>
                <div v-for="c in hot" :key="'hot' + c.id" class="cmb-item hot">
                  <img v-if="c.avatar" class="cmb-ava" :src="c.avatar" alt="" loading="lazy" referrerpolicy="no-referrer" />
                  <div v-else class="cmb-ava fallback">{{ (c.user || '?').slice(0, 1) }}</div>
                  <div class="grow" style="min-width:0">
                    <div class="cmb-user"><b>{{ c.user }}</b><span v-if="c.location" class="cmb-loc">{{ c.location }}</span><span class="muted cmb-time">{{ timeAgo(c.timeMs) }}</span></div>
                    <div class="cmb-text">{{ c.content }}</div>
                    <div v-if="c.beReplied || c.repliedUser" class="cmb-quote">回复 {{ c.repliedUser }}：{{ c.beReplied }}</div>
                    <div class="cmb-actions">
                      <button class="cmb-act" :class="{ on: likedLocal[String(c.id)] ?? (provider === 'netease' ? c.liked : c.likedSelf) }" @click="likeComment(c, true)"><Heart :size="13" :fill="(likedLocal[String(c.id)] ?? (provider === 'netease' ? c.liked : c.likedSelf)) ? 'currentColor' : 'none'" /> {{ fmtCount(c.likedCount ?? c.liked ?? 0) }}</button>
                      <button v-if="provider === 'bilibili'" class="cmb-act" @click="startReply(c)"><CornerDownRight :size="13" /> 回复 {{ c.repliedCount ?? c.replies ?? '' }}</button>
                      <button v-if="provider === 'bilibili' && (c.repliedCount ?? c.replies ?? 0) > 0" class="cmb-act" @click="toggleReplies(c)"><MessageCircle :size="13" /> 查看回复 <ChevronDown :size="12" :style="{ transform: repliesOpen[String(c.id)] ? 'rotate(180deg)' : '' }" /></button>
                    </div>
                    <div v-if="provider === 'bilibili' && repliesOpen[String(c.id)]" class="cmb-replies">
                      <div v-if="repliesLoading[String(c.id)]" class="muted small">正在加载回复…</div>
                      <div v-for="r in (replies[String(c.id)] ?? [])" :key="r.id" class="cmb-reply"><b>{{ r.user }}</b><span class="cmb-text">{{ r.content }}</span><span class="muted small">{{ timeAgo(r.timeMs) }}</span></div>
                      <div v-if="replyTarget === String(c.id)" class="cmb-reply-input"><input v-model="replyText" placeholder="写下你的回复…" maxlength="500" @keydown.enter="sendReply" /><button class="btn sm primary" :disabled="sending || !replyText.trim()" @click="sendReply"><Send :size="13" /></button></div>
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
                  <div v-if="c.beReplied || c.repliedUser" class="cmb-quote">回复 {{ c.repliedUser }}：{{ c.beReplied }}</div>
                  <div class="cmb-actions">
                    <button class="cmb-act" :class="{ on: likedLocal[String(c.id)] ?? (provider === 'netease' ? c.liked : c.likedSelf) }" @click="likeComment(c)"><Heart :size="13" :fill="(likedLocal[String(c.id)] ?? (provider === 'netease' ? c.liked : c.likedSelf)) ? 'currentColor' : 'none'" /> {{ fmtCount(c.likedCount ?? c.liked ?? 0) }}</button>
                    <button v-if="provider === 'bilibili'" class="cmb-act" @click="startReply(c)"><CornerDownRight :size="13" /> 回复</button>
                    <button v-if="provider === 'bilibili' && (c.repliedCount ?? c.replies ?? 0) > 0" class="cmb-act" @click="toggleReplies(c)"><MessageCircle :size="13" /> {{ c.repliedCount ?? c.replies }} 条回复 <ChevronDown :size="12" :style="{ transform: repliesOpen[String(c.id)] ? 'rotate(180deg)' : '' }" /></button>
                  </div>
                  <div v-if="provider === 'bilibili' && repliesOpen[String(c.id)]" class="cmb-replies">
                    <div v-if="repliesLoading[String(c.id)]" class="muted small">正在加载回复…</div>
                    <div v-for="r in (replies[String(c.id)] ?? [])" :key="r.id" class="cmb-reply"><b>{{ r.user }}</b><span class="cmb-text">{{ r.content }}</span><span class="muted small">{{ timeAgo(r.timeMs) }}</span></div>
                    <div v-if="replyTarget === String(c.id)" class="cmb-reply-input"><input v-model="replyText" placeholder="写下你的回复…" maxlength="500" @keydown.enter="sendReply" /><button class="btn sm primary" :disabled="sending || !replyText.trim()" @click="sendReply"><Send :size="13" /></button></div>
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
  </Teleport>
</template>

<style scoped>
.cmb-backdrop { position: fixed; inset: 0; z-index: var(--z-comments, 145); background: rgba(3,5,12,0.5); backdrop-filter: blur(5px); display: flex; justify-content: flex-end; }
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
.cmb-reply-input { display: flex; gap: 6px; }
.cmb-reply-input input { flex: 1; height: 32px; padding: 0 12px; border-radius: 99px; background: var(--glass-2); border: 1px solid var(--glass-stroke); outline: none; font-size: 12.5px; color: var(--text-hi); user-select: text; }
.cmb-more { display: flex; justify-content: center; padding: 18px 0 6px; }
.cmb-end { text-align: center; font-size: 11.5px; padding: 18px 0 6px; }
.cm-drawer-enter-active, .cm-drawer-leave-active { transition: opacity 0.26s; }
.cm-drawer-enter-active .cmb, .cm-drawer-leave-active .cmb { transition: transform 0.32s var(--ease-out); }
.cm-drawer-enter-from, .cm-drawer-leave-to { opacity: 0; }
.cm-drawer-enter-from .cmb, .cm-drawer-leave-to .cmb { transform: translateX(60px); }
</style>
