<script setup lang="ts">
import { computed } from 'vue'
import { useRoute } from 'vue-router'
import { Home, Library, Cloud, Tv, Clapperboard, ListMusic, Settings, Search, Heart, Disc3, Sparkles, Radio } from 'lucide-vue-next'
import { useNavStore, type ViewName } from '@/stores/nav'
import { useLibraryStore } from '@/stores/library'
import { usePlayerStore } from '@/stores/player'

const emit = defineEmits<{ login: [provider: 'netease' | 'bilibili'] }>()
const nav = useNavStore()
const library = useLibraryStore()
const player = usePlayerStore()
const route = useRoute()

interface Item { view: ViewName; label: string; icon: any; badge?: string | number; accent?: string }
const primary = computed<Item[]>(() => [
  { view: 'home', label: '声场首页', icon: Home },
  { view: 'search', label: '全局搜索', icon: Search, badge: '⌘K' },
])
const sources = computed<Item[]>(() => [
  { view: 'local', label: '本地曲库', icon: Library, badge: library.tracks.length + library.videos.length || undefined, accent: 'teal' },
  { view: 'netease', label: '网易云音乐', icon: Cloud, badge: library.neteaseAccount ? undefined : '未登录', accent: 'rose' },
  { view: 'bilibili', label: '哔哩哔哩', icon: Tv, badge: undefined, accent: 'cyan' },
  { view: 'bangumi', label: '番剧时间表', icon: Clapperboard, badge: undefined, accent: 'rose' },
])
const mine = computed<Item[]>(() => [
  { view: 'playlists', label: '我的歌单', icon: ListMusic, badge: library.playlists.length || undefined },
  { view: 'settings', label: '设置与关于', icon: Settings },
])

function isActive(v: ViewName) {
  if (v === 'home') return route.name === 'home'
  if (v === 'playlists') return route.name === 'playlists' || route.name === 'playlist-detail'
  return route.name === v
}
function go(v: ViewName) { nav.go(v) }
</script>

<template>
  <aside class="sidebar">
    <nav class="nav-group">
      <div class="group-label">探索</div>
      <button v-for="it in primary" :key="it.view" class="nav-item" :class="{ active: isActive(it.view) }" @click="go(it.view)">
        <component :is="it.icon" :size="17" />
        <span class="grow">{{ it.label }}</span>
        <span v-if="it.badge" class="kbd-badge">{{ it.badge }}</span>
      </button>
    </nav>

    <nav class="nav-group">
      <div class="group-label">声源</div>
      <button v-for="it in sources" :key="it.view" class="nav-item" :class="{ active: isActive(it.view) }" @click="go(it.view)">
        <component :is="it.icon" :size="17" />
        <span class="grow">{{ it.label }}</span>
        <span v-if="it.badge" class="mini-badge">{{ it.badge }}</span>
      </button>
    </nav>

    <nav class="nav-group">
      <div class="group-label">我的</div>
      <button v-for="it in mine" :key="it.view" class="nav-item" :class="{ active: isActive(it.view) }" @click="go(it.view)">
        <component :is="it.icon" :size="17" />
        <span class="grow">{{ it.label }}</span>
        <span v-if="it.badge" class="mini-badge">{{ it.badge }}</span>
      </button>
    </nav>

    <!-- Now playing mini card -->
    <div class="side-spacer"></div>
    <div v-if="player.current" class="now-card" @click="nav.toggleQueue()">
      <div class="now-cover">
        <img v-if="player.current.coverUrl" :src="player.current.coverUrl" alt="" referrerpolicy="no-referrer" />
        <div v-else class="now-cover-fallback"><Disc3 :size="20" :class="{ spin: player.playing }" /></div>
        <span class="now-eq" v-if="player.playing"><i></i><i></i><i></i></span>
      </div>
      <div class="grow">
        <div class="eyebrow">正在播放</div>
        <div class="now-title ellipsis">{{ player.current.title }}</div>
        <div class="now-sub ellipsis">{{ player.current.subtitle }}</div>
      </div>
    </div>

    <div class="side-foot">
      <div class="ver"><span class="gradient-text">WPlayer</span> <span class="muted">v0.2.1</span></div>
      <div class="muted tiny">Rust · Tauri 2 · 极光声场</div>
    </div>
  </aside>
</template>

<style scoped>
.sidebar { width: var(--sidebar-w); flex-shrink: 0; display: flex; flex-direction: column; padding: 8px 12px 14px; gap: 6px; overflow-y: auto; }
.nav-group { display: flex; flex-direction: column; gap: 2px; margin-bottom: 10px; }
.group-label { font-family: var(--font-mono); font-size: 10px; letter-spacing: 0.2em; text-transform: uppercase; color: var(--text-faint); padding: 8px 12px 6px; }
.nav-item { position: relative; display: flex; align-items: center; gap: 11px; height: 40px; padding: 0 12px; border-radius: 13px; color: var(--text-mid); font-size: 13.5px; font-weight: 550; letter-spacing: 0.01em; transition: background var(--dur-fast), color var(--dur-fast), transform var(--dur-fast); text-align: left; }
.nav-item:hover { background: var(--glass-1); color: var(--text-hi); }
.nav-item:active { transform: scale(0.985); }
.nav-item.active { color: var(--text-hi); background: linear-gradient(100deg, color-mix(in srgb, var(--accent-a) 20%, transparent), color-mix(in srgb, var(--accent-b) 13%, transparent) 60%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent-a) 24%, transparent); }
.nav-item.active::before { content: ''; position: absolute; left: -12px; top: 10px; bottom: 10px; width: 3px; border-radius: 3px; background: linear-gradient(var(--accent-a), var(--accent-b)); box-shadow: 0 0 12px var(--accent-a); }
.nav-item.active :deep(svg) { color: var(--accent-a); }
.mini-badge { font-family: var(--font-mono); font-size: 10.5px; padding: 2px 7px; border-radius: 99px; background: var(--glass-2); color: var(--text-low); }
.kbd-badge { font-family: var(--font-mono); font-size: 10.5px; padding: 2px 6px; border-radius: 6px; border: 1px solid var(--glass-stroke); color: var(--text-low); }
.side-spacer { flex: 1; min-height: 16px; }
.now-card { display: flex; align-items: center; gap: 11px; padding: 10px; border-radius: var(--r-md); background: var(--glass-1); border: 1px solid var(--glass-stroke); cursor: pointer; transition: background var(--dur-fast), border-color var(--dur-fast); margin-bottom: 12px; }
.now-card:hover { background: var(--glass-2); border-color: var(--glass-stroke-strong); }
.now-cover { position: relative; width: 46px; height: 46px; border-radius: 12px; overflow: hidden; flex-shrink: 0; background: linear-gradient(140deg, color-mix(in srgb, var(--accent-a) 30%, #111), color-mix(in srgb, var(--accent-b) 30%, #111)); display: grid; place-items: center; }
.now-cover img { width: 100%; height: 100%; object-fit: cover; }
.now-cover-fallback { color: #fff; opacity: 0.85; }
.now-eq { position: absolute; right: 4px; bottom: 4px; display: flex; gap: 1.5px; align-items: flex-end; height: 11px; padding: 2px 3px; border-radius: 4px; background: rgba(0,0,0,0.45); }
.now-eq i { width: 2px; background: var(--accent-a); border-radius: 1px; animation: eq 0.9s ease-in-out infinite; }
.now-eq i:nth-child(1) { height: 6px; } .now-eq i:nth-child(2) { height: 9px; animation-delay: -0.3s; } .now-eq i:nth-child(3) { height: 5px; animation-delay: -0.5s; }
@keyframes eq { 0%, 100% { transform: scaleY(0.4); } 50% { transform: scaleY(1); } }
.eyebrow { font-family: var(--font-mono); font-size: 9.5px; letter-spacing: 0.18em; text-transform: uppercase; color: var(--accent-a); margin-bottom: 2px; }
.now-title { font-size: 13px; font-weight: 650; color: var(--text-hi); }
.now-sub { font-size: 11.5px; color: var(--text-low); }
.side-foot { padding: 4px 10px 0; font-size: 12px; }
.ver { display: flex; gap: 6px; align-items: baseline; font-weight: 650; }
.tiny { font-size: 10.5px; margin-top: 2px; letter-spacing: 0.03em; }
</style>
