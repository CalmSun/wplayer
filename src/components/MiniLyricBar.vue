<script setup lang="ts">
import { computed } from 'vue'
import { usePlayerStore } from '@/stores/player'
const player = usePlayerStore()
const lines = computed(() => player.lyrics?.synced ? player.lyrics.lines : [])
const cur = computed(() => (player.activeLine >= 0 ? lines.value[player.activeLine] : lines.value[0]))
const next = computed(() => (player.activeLine >= 0 ? lines.value[player.activeLine + 1] : lines.value[1]))
</script>

<template>
  <div v-if="cur && !player.isVideo" class="mini-lyric">
    <div class="ml-glow"></div>
    <div class="ml-inner">
      <span class="ml-tag mono">歌词</span>
      <div class="ml-cur ellipsis">{{ cur.text }}</div>
      <div v-if="next" class="ml-next ellipsis muted">{{ next.text }}</div>
    </div>
  </div>
</template>

<style scoped>
.mini-lyric { position: relative; z-index: 3; display: flex; justify-content: center; padding: 0 20px 8px; pointer-events: none; }
.ml-inner { display: flex; align-items: baseline; gap: 10px; max-width: 78%; padding: 5px 18px; border-radius: 99px; background: color-mix(in srgb, var(--ink-900) 55%, transparent); border: 1px solid var(--glass-stroke); backdrop-filter: blur(16px); white-space: nowrap; overflow: hidden; }
:root[data-theme='light'] .ml-inner { background: rgba(255,255,255,0.62); }
.ml-tag { font-size: 9.5px; letter-spacing: 0.18em; color: var(--accent-a); text-transform: uppercase; flex-shrink: 0; }
.ml-cur { font-size: 13.5px; font-weight: 650; color: var(--text-hi); text-shadow: 0 0 20px color-mix(in srgb, var(--accent-a) 35%, transparent); min-width: 0; }
.ml-next { font-size: 12.5px; min-width: 0; flex-shrink: 2; }
</style>
