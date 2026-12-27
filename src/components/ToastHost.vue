<script setup lang="ts">
import { computed, ref, onMounted, onBeforeUnmount } from 'vue'
import { CheckCircle2, Info, AlertCircle } from 'lucide-vue-next'
import { usePlayerStore } from '@/stores/player'
const player = usePlayerStore()
// Native mpv is a real Win32 child window above all HTML. Inside the video stage only the newest toast is
// shown and it is placed in the top control strip above the native surface rectangle, so it can never be
// hidden behind the playing picture; ordinary pages still show the full toast stack.
const inVideo = computed(() => player.stage === 'video' && player.isVideo)
const shown = computed(() => inVideo.value ? player.toasts.slice(-1) : player.toasts)
// The toast host always lives inside the browser's top layer. In Fullscreen API mode only the fullscreen
// element's subtree is painted, so a host attached to <body> is invisible while watching video full screen.
const target = ref<string | HTMLElement>('body')
function syncTarget() { target.value = (document.fullscreenElement as HTMLElement | null) || 'body' }
onMounted(() => { syncTarget(); document.addEventListener('fullscreenchange', syncTarget); document.addEventListener('webkitfullscreenchange', syncTarget as EventListener) })
onBeforeUnmount(() => { document.removeEventListener('fullscreenchange', syncTarget); document.removeEventListener('webkitfullscreenchange', syncTarget as EventListener) })
</script>

<template>
  <teleport :to="target">
  <div class="toast-host" :class="{ 'in-video': inVideo }">
    <TransitionGroup name="toast">
      <div v-for="t in shown" :key="t.id" class="toast glass-strong" :class="t.kind">
        <CheckCircle2 v-if="t.kind === 'success'" :size="16" /><AlertCircle v-else-if="t.kind === 'error'" :size="16" /><Info v-else :size="16" />
        <span>{{ t.text }}</span>
      </div>
    </TransitionGroup>
  </div>
  </teleport>
</template>

<style scoped>
.toast-host { position: fixed; z-index: 9999; top: 58px; left: 50%; transform: translateX(-50%); display: flex; flex-direction: column; gap: 8px; align-items: center; pointer-events: none; max-width: min(92vw, 560px); }
/* Video stage: single-line top strip above the measured native mpv rectangle (fullscreen teleports this host into .video-stage). */
.video-stage .toast-host, .toast-host.in-video { top: 10px; }
.toast { background: rgba(8,12,24,0.94); border: 1px solid rgba(255,255,255,0.16); color: #fff; }
.toast { display: flex; align-items: center; gap: 8px; padding: 10px 16px; border-radius: 14px; font-size: 13px; font-weight: 550; box-shadow: var(--shadow-deep); max-width: 520px; }
.toast.success :deep(svg) { color: var(--accent-a); }
.toast.error :deep(svg) { color: #ff8a9c; }
.toast.info :deep(svg) { color: var(--accent-b); }
.toast-enter-active { transition: opacity 0.2s ease, transform 0.2s ease; }
.toast-enter-from { opacity: 0; transform: translateY(-10px) scale(0.95); }
</style>
