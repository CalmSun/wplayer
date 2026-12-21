<script setup lang="ts">
import { CheckCircle2, Info, AlertCircle } from 'lucide-vue-next'
import { usePlayerStore } from '@/stores/player'
const player = usePlayerStore()
</script>

<template>
  <div class="toast-host">
    <TransitionGroup name="toast">
      <div v-for="t in player.toasts" :key="t.id" class="toast glass-strong" :class="t.kind">
        <CheckCircle2 v-if="t.kind === 'success'" :size="16" /><AlertCircle v-else-if="t.kind === 'error'" :size="16" /><Info v-else :size="16" />
        <span>{{ t.text }}</span>
      </div>
    </TransitionGroup>
  </div>
</template>

<style scoped>
.toast-host { position: fixed; z-index: var(--z-toast, 200); top: 58px; left: 50%; transform: translateX(-50%); display: flex; flex-direction: column; gap: 8px; align-items: center; pointer-events: none; }
.toast { display: flex; align-items: center; gap: 8px; padding: 10px 16px; border-radius: 14px; font-size: 13px; font-weight: 550; box-shadow: var(--shadow-deep); max-width: 520px; }
.toast.success :deep(svg) { color: var(--accent-a); }
.toast.error :deep(svg) { color: #ff8a9c; }
.toast.info :deep(svg) { color: var(--accent-b); }
.toast-enter-active, .toast-leave-active { transition: all 0.3s var(--ease-spring); }
.toast-enter-from, .toast-leave-to { opacity: 0; transform: translateY(-10px) scale(0.95); }
</style>
