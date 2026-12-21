<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch, nextTick } from 'vue'
import { ChevronDown, ListMusic, MicVocal, Languages, RotateCcw, Maximize2, Minimize2, AudioLines, PictureInPicture2, MonitorPlay, Heart, Disc3, X, MessageSquareText, MonitorUp } from 'lucide-vue-next'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'
import { useLibraryStore } from '@/stores/library'
import { api } from '@/api'

const player = usePlayerStore()
const nav = useNavStore()
const library = useLibraryStore()
const lyricBox = ref<HTMLDivElement | null>(null)
const showTranslation = ref(localStorage.getItem('wplayer.showTranslation') !== '0')
const showRoman = ref(localStorage.getItem('wplayer.showRoman') === '1')
const artTilt = ref({ x: 0, y: 0 })
const active = computed(() => player.activeLine)
const lines = computed(() => player.lyrics?.lines ?? [])
const hasSynced = computed(() => !!player.lyrics?.synced && lines.value.length > 0)
const cover = computed(() => player.current?.coverUrl || '')
const isVideoItem = computed(() => player.isVideo)

watch(active, async (idx) => {
  if (idx < 0) return
  await nextTick()
  const box = lyricBox.value
  if (!box) return
  const el = box.querySelector<HTMLElement>('.lyric-line.active')
  if (el) {
    const top = el.offsetTop - box.clientHeight / 2 + el.clientHeight / 2
    box.scrollTo({ top: Math.max(0, top), behavior: 'smooth' })
  }
})

function wordFill(w: { startMs: number; endMs: number }): string {
  const t = player.positionMs + player.lyricOffsetMs
  if (t <= w.startMs) return '0%'
  if (t >= w.endMs) return '100%'
  return (((t - w.startMs) / Math.max(1, w.endMs - w.startMs)) * 100).toFixed(1) + '%'
}
function lineWords(l: { words: { startMs: number; endMs: number; text: string }[] }) {
  // Return words with plain whitespace kept; leading tags like "[ti:...]" already stripped upstream.
  return l.words
}
function onArtMove(e: PointerEvent) {
  const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
  artTilt.value = { x: ((e.clientX - r.left) / r.width - 0.5) * 14, y: ((e.clientY - r.top) / r.height - 0.5) * -14 }
}
function resetTilt() { artTilt.value = { x: 0, y: 0 } }
function toggleTranslation() { showTranslation.value = !showTranslation.value; localStorage.setItem('wplayer.showTranslation', showTranslation.value ? '1' : '0') }
function toggleRoman() { showRoman.value = !showRoman.value; localStorage.setItem('wplayer.showRoman', showRoman.value ? '1' : '0') }
function shiftOffset(ms: number) { player.setLyricOffset(player.lyricOffsetMs + ms) }
async function close() { if (nav.isFullscreen) await nav.toggleFullPlayer(); player.backToPages() }
async function goFullscreen() { await nav.toggleFullPlayer() }
function openComments() { const c = player.current; if (!c) return; if (c.source === 'netease') window.dispatchEvent(new CustomEvent('wplayer:comments', { detail: { target: 'open', provider: 'netease', id: Number(c.nativeId ?? c.id.replace('ne:', '')), title: c.title, subtitle: c.subtitle } })); else if (c.source === 'bilibili') window.dispatchEvent(new CustomEvent('wplayer:comments', { detail: { target: 'open', provider: 'bilibili', id: 0, aid: 0, bvid: c.nativeId ?? c.id.replace('bili:', ''), title: c.title, subtitle: c.subtitle } })); else player.toast('本地音乐暂无在线评论', 'info') }
function jumpLyric(i: number) { const l = lines.value[i]; if (l) void player.seek(Math.max(0, l.startMs - player.lyricOffsetMs)) }
function fmt(ms: number) { const s = Math.floor(Math.max(0, ms) / 1000); return Math.floor(s / 60) + ':' + String(s % 60).padStart(2, '0') }
const likedNow = computed(() => { const c = player.current; if (!c || c.source !== 'netease') return false; return library.likedIds.includes(Number(c.nativeId ?? c.id.replace('ne:', ''))) })
async function toggleLike() { const c = player.current; if (!c || c.source !== 'netease') return; if (!library.neteaseAccount) { player.toast('登录网易云音乐后即可喜欢歌曲', 'info'); return } try { const id = Number(c.nativeId ?? c.id.replace('ne:', '')); await api.neLike(id, !likedNow.value); await library.refreshLikes() } catch (e) { player.toast((e as Error).message, 'error') } }
onBeforeUnmount(() => { /* nothing */ })
</script>

<template>
  <section v-if="player.current" class="now-playing fade-up">
    <!-- Ambient backdrop from palette -->
    <div class="np-ambient"></div>

    <header class="np-head">
      <div class="np-crumb">
        <span class="eyebrow mono">NOW PLAYING</span>
        <span class="crumb-sep">/</span>
        <span class="crumb-src">{{ player.current.source === 'local' ? '本地声场' : player.current.source === 'netease' ? '网易云音乐' : '哔哩哔哩' }}</span>
      </div>
      <div class="np-tools">
        <button class="pill-btn" :class="{ on: showTranslation }" title="显示翻译" @click="toggleTranslation"><Languages :size="14" /> 翻译</button>
        <button class="pill-btn" :class="{ on: showRoman }" title="显示罗马音" @click="toggleRoman"><MicVocal :size="14" /> 罗马音</button>
        <div class="offset-ctl" title="歌词时间偏移（毫秒）">
          <button @click="shiftOffset(-250)">−</button>
          <span class="mono">{{ player.lyricOffsetMs >= 0 ? '+' : '' }}{{ player.lyricOffsetMs }}ms</span>
          <button @click="shiftOffset(250)">+</button>
          <button title="重置偏移" @click="player.setLyricOffset(0)"><RotateCcw :size="12" /></button>
        </div>
        <button v-if="player.current && (player.current.source === 'netease' || player.current.source === 'bilibili')" class="pill-btn" title="查看评论" @click="openComments"><MessageSquareText :size="14" /> 评论</button>
        <button v-if="player.current && !player.isVideo" class="pill-btn" :class="{ on: player.lyricsWindowOpen }" title="桌面歌词" @click="player.toggleDesktopLyrics()"><MonitorUp :size="14" /> 桌面歌词</button>
        <button class="icon-btn" title="均衡器" :class="{ active: player.eqOpen }" @click="player.eqOpen = !player.eqOpen"><AudioLines :size="17" /></button>
        <button class="icon-btn" title="沉浸全屏" @click="goFullscreen"><Minimize2 v-if="nav.isFullscreen" :size="17" /><Maximize2 v-else :size="17" /></button>
        <button class="icon-btn" title="收起播放页 (Esc)" @click="close"><ChevronDown :size="20" /></button>
      </div>
    </header>

    <div class="np-body">
      <!-- Left: cover / vinyl stage -->
      <div class="np-stage">
        <div class="stage-wrap" :style="{ transform: 'perspective(1100px) rotateX(' + artTilt.y + 'deg) rotateY(' + artTilt.x + 'deg)' }" @pointermove="onArtMove" @pointerleave="resetTilt">
          <div class="halo halo-a"></div>
          <div class="halo halo-b"></div>
          <div class="disc" :class="{ playing: player.playing }">
            <div class="disc-groove"></div>
            <div class="disc-label"><img v-if="cover" :src="cover" alt="" referrerpolicy="no-referrer" /><Disc3 v-else :size="40" /></div>
          </div>
          <div class="cover-card" :class="{ lifted: player.playing }">
            <Transition name="cover-swap" mode="out-in">
              <img v-if="cover" :key="cover" :src="cover" alt="" referrerpolicy="no-referrer" draggable="false" />
              <div v-else class="cover-empty"><Disc3 :size="72" :class="{ spin: player.playing }" /></div>
            </Transition>
            <div class="cover-sheen"></div>
            <span class="cover-corner mono">{{ player.current.source === 'local' ? 'LOCAL' : player.current.source === 'netease' ? 'NETEASE' : 'BILIBILI' }}</span>
          </div>
        </div>

        <div class="track-info">
          <h1 class="track-title">{{ player.current.title }}</h1>
          <div class="track-artists">
            <span v-for="(a, i) in (player.current.artists?.length ? player.current.artists : [{ name: player.current.subtitle }])" :key="i">
              {{ a.name }}<span v-if="i < (player.current.artists?.length || 1) - 1" class="sep"> · </span>
            </span>
          </div>
          <div class="track-album muted" v-if="player.current.album">{{ player.current.album }}</div>
          <div class="track-badges">
            <span v-for="b in player.current.badges" :key="b" class="chip" :class="{ violet: b === 'VIP' || b === 'SQ' || b === 'Hi-Res', rose: b === 'MV', amber: b === '云盘' }">{{ b }}</span>
            <span v-if="player.current.source === 'netease'" class="chip rose">网易云音乐</span>
            <span v-if="player.current.source === 'bilibili'" class="chip violet">哔哩哔哩</span>
          </div>
          <div class="track-actions">
            <button v-if="player.current.source === 'netease'" class="btn sm" :class="{ primary: !likedNow }" @click="toggleLike"><Heart :size="14" :fill="likedNow ? 'currentColor' : 'none'" /> {{ likedNow ? '已喜欢' : '喜欢' }}</button>
            <button class="btn sm" @click="nav.toggleQueue()"><ListMusic :size="14" /> 队列 {{ player.queue.length }}</button>
            <button v-if="player.current.webUrl" class="btn sm ghost" @click="api.openExternal(player.current.webUrl!).catch(() => {})">查看原页 ↗</button>
          </div>
        </div>
      </div>

      <!-- Right: lyric stage -->
      <div class="np-lyrics">
        <div class="lyric-frame">
          <div v-if="player.lyricsLoading" class="lyric-state"><AudioLines :size="22" class="spin" /><span>正在召唤歌词…</span></div>
          <div v-else-if="hasSynced" ref="lyricBox" class="lyric-scroll">
            <div class="lyric-pad"></div>
            <div v-for="(l, i) in lines" :key="i" class="lyric-line" :class="{ active: i === active, past: i < active, near: Math.abs(i - active) <= 2 }" :style="{ '--dist': Math.min(Math.abs(i - active), 6) }" @click="jumpLyric(i)">
              <template v-if="l.words.length > 0">
                <span class="karaoke-line">
                  <template v-for="(w, wi) in lineWords(l)" :key="wi">
                    <span class="kw" :style="{ '--fill': i === active ? wordFill(w) : (i < active ? '100%' : '0%') }">{{ w.text }}</span>
                  </template>
                </span>
              </template>
              <template v-else>{{ l.text }}</template>
              <div v-if="showTranslation && l.translation" class="translation">{{ l.translation }}</div>
              <div v-if="showRoman && l.romanization" class="romanization">{{ l.romanization }}</div>
            </div>
            <div class="lyric-pad"></div>
          </div>
          <div v-else-if="player.lyrics && player.lyrics.lines.length > 0" ref="lyricBox" class="lyric-scroll plain">
            <div class="lyric-pad"></div>
            <div v-for="(l, i) in lines" :key="i" class="lyric-line static">{{ l.text }}</div>
            <div class="lyric-pad"></div>
          </div>
          <div v-else class="lyric-state empty-lyric">
            <div class="lyric-orb"><AudioLines :size="30" /></div>
            <h3>让旋律自己说话</h3>
            <p class="muted">这首歌暂时没有逐字歌词，闭上眼睛，感受极光在声场里流动。</p>
          </div>
        </div>
      </div>
    </div>

    <!-- Spectrum ribbon -->
    <div class="np-bottom">
      <div class="spec-bars" aria-hidden="true">
        <i v-for="(v, i) in player.spectrum" :key="i" :style="{ height: Math.max(4, Math.pow(v, 0.72) * 100) + '%', opacity: 0.4 + Math.min(0.6, v * 1.1) }"></i>
      </div>
      <div class="np-progress">
        <span class="mono time">{{ fmt(player.positionMs) }}</span>
        <div class="prog-track"><div class="prog-fill" :style="{ width: (player.progress * 100) + '%' }"></div></div>
        <span class="mono time muted">{{ fmt(player.durationMs) }}</span>
      </div>
    </div>
  </section>
</template>

<style scoped>
.now-playing { position: absolute; inset: 0; display: flex; flex-direction: column; padding: 6px 34px 14px; overflow: hidden; }
.np-ambient { position: absolute; inset: -10%; z-index: -1; background: radial-gradient(50% 60% at 30% 40%, color-mix(in srgb, var(--accent-a) 22%, transparent), transparent 70%), radial-gradient(50% 60% at 75% 55%, color-mix(in srgb, var(--accent-b) 20%, transparent), transparent 70%); filter: blur(20px); opacity: 0.9; pointer-events: none; }
.np-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-shrink: 0; padding: 6px 0 4px; }
.np-crumb { display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--text-low); }
.eyebrow { letter-spacing: 0.22em; font-size: 10.5px; color: var(--accent-a); font-weight: 600; }
.crumb-sep { opacity: 0.4; }
.np-tools { display: flex; align-items: center; gap: 6px; }
.pill-btn { display: inline-flex; align-items: center; gap: 5px; height: 30px; padding: 0 12px; border-radius: 99px; font-size: 12px; color: var(--text-low); border: 1px solid transparent; transition: all var(--dur-fast); }
.pill-btn:hover { background: var(--glass-2); color: var(--text-hi); }
.pill-btn.on { color: var(--accent-a); background: color-mix(in srgb, var(--accent-a) 12%, transparent); border-color: color-mix(in srgb, var(--accent-a) 26%, transparent); }
.offset-ctl { display: inline-flex; align-items: center; gap: 2px; height: 30px; padding: 0 6px; border-radius: 99px; background: var(--glass-1); border: 1px solid var(--glass-stroke); font-size: 11px; color: var(--text-low); }
.offset-ctl button { width: 22px; height: 22px; border-radius: 50%; display: grid; place-items: center; color: var(--text-mid); font-size: 14px; line-height: 1; }
.offset-ctl button:hover { background: var(--glass-2); color: var(--text-hi); }
.offset-ctl span { min-width: 46px; text-align: center; font-size: 10.5px; }
.np-body { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(300px, 0.92fr) minmax(320px, 1.08fr); gap: 30px; align-items: center; padding-top: 4px; }
.np-stage { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 26px; min-width: 0; }
.stage-wrap { position: relative; width: min(300px, 30vh); aspect-ratio: 1; transition: transform 0.25s var(--ease-out); }
.halo { position: absolute; border-radius: 50%; filter: blur(42px); opacity: 0.65; z-index: 0; pointer-events: none; }
.halo-a { inset: -12%; background: radial-gradient(circle at 35% 35%, var(--accent-a), transparent 65%); animation: breathe 6s ease-in-out infinite; }
.halo-b { inset: -4%; background: radial-gradient(circle at 70% 70%, var(--accent-b), transparent 62%); animation: breathe 7.5s ease-in-out infinite reverse; }
.halo-c { background: var(--accent-c); }
@keyframes breathe { 50% { transform: scale(1.12) rotate(8deg); opacity: 0.85; } }
.disc { position: absolute; left: 52%; top: 50%; width: 92%; aspect-ratio: 1; border-radius: 50%; transform: translate(-28%, -50%); background: radial-gradient(circle at 50% 50%, #1a1f36 0 18%, #0c0f1d 18.5% 26%, #151a30 26.5% 27%, #0b0e1b 27.5% 40%, #141a2e 40.5% 41%, #0a0d19 41.5% 58%, #12182b 58.5% 59%, #090c17 59.5% 100%); box-shadow: 0 20px 50px -12px rgba(0,0,0,0.7), inset 0 0 0 1px rgba(255,255,255,0.06); z-index: 1; display: grid; place-items: center; }
.disc.playing { animation: spin 16s linear infinite; }
.disc-groove { position: absolute; inset: 0; border-radius: 50%; background: conic-gradient(from 0deg, transparent 0 12%, rgba(255,255,255,0.1) 16%, transparent 22% 50%, rgba(255,255,255,0.07) 56%, transparent 63% 100%); }
.disc-label { width: 30%; aspect-ratio: 1; border-radius: 50%; overflow: hidden; background: #111; border: 2px solid rgba(255,255,255,0.1); display: grid; place-items: center; color: #fff; }
.disc-label img { width: 100%; height: 100%; object-fit: cover; }
.cover-card { position: relative; width: 100%; aspect-ratio: 1; border-radius: 28px; overflow: hidden; z-index: 2; background: linear-gradient(145deg, color-mix(in srgb, var(--accent-a) 30%, #101428), color-mix(in srgb, var(--accent-b) 32%, #101428)); border: 1px solid rgba(255,255,255,0.16); box-shadow: 0 34px 70px -22px rgba(0,0,0,0.75), 0 0 0 1px rgba(255,255,255,0.05) inset; transition: transform 0.6s var(--ease-spring), box-shadow 0.5s; }
.cover-card.lifted { transform: translateY(-4px) scale(1.012); box-shadow: 0 44px 90px -24px rgba(0,0,0,0.8), 0 0 60px -18px color-mix(in srgb, var(--accent-b) 55%, transparent); }
.cover-card img { width: 100%; height: 100%; object-fit: cover; }
.cover-empty { width: 100%; height: 100%; display: grid; place-items: center; color: rgba(255,255,255,0.8); }
.cover-sheen { position: absolute; inset: 0; background: linear-gradient(125deg, rgba(255,255,255,0.22) 0%, rgba(255,255,255,0.04) 26%, transparent 42%, transparent 100%); pointer-events: none; mix-blend-mode: screen; }
.cover-corner { position: absolute; left: 14px; bottom: 12px; font-size: 9.5px; letter-spacing: 0.24em; padding: 4px 8px; border-radius: 6px; background: rgba(5,8,18,0.5); color: rgba(255,255,255,0.85); backdrop-filter: blur(8px); }
.cover-swap-enter-active, .cover-swap-leave-active { transition: opacity 0.4s, transform 0.5s var(--ease-out); }
.cover-swap-enter-from { opacity: 0; transform: scale(1.06) rotate(2deg); }
.cover-swap-leave-to { opacity: 0; transform: scale(0.96); }
.track-info { text-align: center; max-width: 520px; }
.track-title { margin: 0; font-size: clamp(22px, 2.6vw, 34px); font-weight: 750; letter-spacing: -0.02em; line-height: 1.15; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
.track-artists { margin-top: 8px; font-size: 15px; color: var(--text-mid); font-weight: 500; }
.track-artists .sep { opacity: 0.45; }
.track-album { margin-top: 3px; font-size: 12.5px; }
.track-badges { display: flex; flex-wrap: wrap; justify-content: center; gap: 6px; margin-top: 12px; }
.track-actions { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; margin-top: 16px; }
.np-lyrics { min-width: 0; height: 100%; min-height: 0; display: flex; align-items: center; }
.lyric-frame { position: relative; width: 100%; height: min(100%, 540px); border-radius: 28px; background: linear-gradient(165deg, rgba(10, 13, 28, 0.62), rgba(8, 10, 22, 0.42)); border: 1px solid var(--glass-stroke); overflow: hidden; backdrop-filter: blur(26px) saturate(130%); -webkit-backdrop-filter: blur(26px) saturate(130%); box-shadow: inset 0 1px 0 rgba(255,255,255,0.06), 0 24px 60px -30px rgba(0,0,0,0.6); }
.lyric-frame::before, .lyric-frame::after { content: ''; position: absolute; left: 0; right: 0; height: 74px; z-index: 3; pointer-events: none; }
.lyric-frame::before { top: 0; background: linear-gradient(to bottom, color-mix(in srgb, var(--ink-950) 70%, transparent), transparent); opacity: 0.55; }
.lyric-frame::after { bottom: 0; background: linear-gradient(to top, color-mix(in srgb, var(--ink-950) 70%, transparent), transparent); opacity: 0.55; }
:root[data-theme='light'] .lyric-frame::before, :root[data-theme='light'] .lyric-frame::after { display: none; }
.lyric-scroll { height: 100%; overflow-y: auto; padding: 0 30px; scrollbar-width: none; scroll-behavior: smooth; mask-image: linear-gradient(to bottom, transparent 0, #000 16%, #000 84%, transparent 100%); }
.lyric-scroll::-webkit-scrollbar { display: none; }
.lyric-pad { height: 42%; }
.lyric-line { position: relative; padding: 9px 4px; margin: 2px 0; font-size: clamp(17px, 1.9vw, 25px); font-weight: 700; line-height: 1.42; letter-spacing: -0.01em; color: rgba(214, 222, 255, 0.36); transition: color 0.45s var(--ease-out), transform 0.55s var(--ease-out), opacity 0.45s, filter 0.45s; cursor: pointer; transform-origin: left center; opacity: calc(0.95 - var(--dist) * 0.13); }
.lyric-line:hover { color: var(--text-hi); }
.lyric-line.near { color: rgba(214, 222, 255, 0.52); }
.lyric-line.active { color: #ffffff; transform: scale(1.045); opacity: 1; text-shadow: 0 0 34px color-mix(in srgb, var(--accent-a) 40%, transparent), 0 2px 12px rgba(0,0,0,0.35); }
.lyric-line.static { font-size: 17px; font-weight: 550; color: var(--text-mid); cursor: default; transform: none; opacity: 1; padding: 7px 4px; }
.translation { margin-top: 6px; font-size: 0.66em; font-weight: 500; color: var(--text-low); letter-spacing: 0; }
.lyric-line.active .translation { color: var(--text-mid); }
.romanization { margin-top: 3px; font-size: 0.56em; font-weight: 500; color: var(--text-faint); letter-spacing: 0.02em; }
.kw { background: linear-gradient(90deg, var(--text-faint) 0%, var(--text-faint) var(--fill), var(--text-hi) var(--fill), var(--text-hi) 100%); -webkit-background-clip: text; background-clip: text; color: transparent; }
.lyric-line.past .kw { color: var(--text-low); background: none; }
.lyric-line:not(.active) .kw { background: none; color: inherit; }
.lyric-line.active { background: linear-gradient(90deg, color-mix(in srgb, var(--accent-a) 0%, transparent), transparent); }
.lyric-state { height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; color: var(--text-low); padding: 24px; text-align: center; }
.lyric-state h3 { margin: 6px 0 0; color: var(--text-hi); font-size: 19px; font-weight: 650; }
.lyric-state p { margin: 0; max-width: 340px; font-size: 13px; line-height: 1.7; }
.lyric-orb { width: 86px; height: 86px; border-radius: 50%; display: grid; place-items: center; color: var(--accent-a); background: radial-gradient(circle at 35% 30%, color-mix(in srgb, var(--accent-a) 30%, transparent), color-mix(in srgb, var(--accent-b) 16%, transparent)); box-shadow: 0 0 60px -10px color-mix(in srgb, var(--accent-a) 50%, transparent); animation: breathe 4s ease-in-out infinite; }
.np-bottom { flex-shrink: 0; display: flex; flex-direction: column; gap: 10px; padding-top: 8px; }
.spec-bars { display: flex; align-items: flex-end; justify-content: center; gap: 4px; height: 42px; padding: 0 6%; }
.spec-bars i { display: block; flex: 1; max-width: 14px; border-radius: 99px 99px 3px 3px; background: linear-gradient(to top, var(--accent-a), var(--accent-b) 60%, var(--accent-c)); transition: height 70ms linear; box-shadow: 0 0 10px -2px color-mix(in srgb, var(--accent-a) 50%, transparent); min-height: 4px; }
.np-progress { display: flex; align-items: center; gap: 12px; max-width: 760px; margin: 0 auto; width: 100%; }
.np-progress .time { font-size: 11px; min-width: 38px; text-align: center; }
.prog-track { flex: 1; height: 4px; border-radius: 99px; background: rgba(255,255,255,0.1); overflow: hidden; }
:root[data-theme='light'] .prog-track { background: rgba(20,30,80,0.12); }
.prog-fill { height: 100%; border-radius: 99px; background: linear-gradient(90deg, var(--accent-a), var(--accent-b)); transition: width 120ms linear; }
@media (max-width: 1180px) { .np-body { grid-template-columns: minmax(260px, 0.9fr) minmax(280px, 1.1fr); gap: 20px; } .now-playing { padding: 4px 20px 10px; } .disc { display: none; } }
@media (max-height: 760px) { .stage-wrap { width: min(230px, 27vh); } .np-stage { gap: 16px; } .track-actions { margin-top: 10px; } .lyric-frame { height: min(100%, 420px); } }
</style>