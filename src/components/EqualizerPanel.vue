<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { SlidersHorizontal, X, RotateCcw, Power, Sparkles, Check } from 'lucide-vue-next'
import { api, isTauri } from '@/api'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'
import { normalizeEqGains, normalizeEqPreamp } from '@/lib/equalizer'
import { backdropDismissAllowed } from '@/lib/pickerBackdrop'

const player = usePlayerStore()
const nav = useNavStore()
const freqs = ref<number[]>([31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000])
const labels = ['31', '62', '125', '250', '500', '1K', '2K', '4K', '8K', '16K']
const gains = ref<number[]>(new Array(10).fill(0))
const preamp = ref(0)
const enabled = ref(localStorage.getItem('wplayer.eqEnabled') === '1')
const preset = ref(localStorage.getItem('wplayer.eqPreset') || 'flat')
const PREF_KEY = 'wplayer.eqPrefs.v1'
function savedPrefs(): Partial<{ gains: number[]; preamp: number; enabled: boolean; preset: string }> | null {
  try { const raw = JSON.parse(localStorage.getItem(PREF_KEY) || 'null'); if (!raw || typeof raw !== 'object') return null; const gains = Array.isArray(raw.gains) && raw.gains.length === 10 ? raw.gains.map(Number) : undefined; return { gains: gains?.every(Number.isFinite) ? gains : undefined, preamp: Number.isFinite(Number(raw.preamp)) ? Number(raw.preamp) : undefined, enabled: typeof raw.enabled === 'boolean' ? raw.enabled : undefined, preset: typeof raw.preset === 'string' ? raw.preset : undefined } } catch { return null }
}
function rememberPrefs() { try { localStorage.setItem(PREF_KEY, JSON.stringify({ gains: gains.value, preamp: preamp.value, enabled: enabled.value, preset: preset.value })) } catch { /* storage full */ } }
let saveTimer = 0
let syncing = false
let dirtyWhileSyncing = false
const presets: Record<string, { label: string; gains: number[]; preamp?: number }> = {
  flat: { label: '原声', gains: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
  pop: { label: '流行', gains: [-1, 1, 3, 4, 2, 0, -1, -1, 1, 2] },
  rock: { label: '摇滚', gains: [4, 3, 1, -1, -2, -1, 1, 3, 4, 5] },
  jazz: { label: '爵士', gains: [3, 2, 1, 2, -1, -1, 0, 2, 3, 4] },
  classical: { label: '古典', gains: [4, 3, 2, 0, -1, -1, 0, 2, 3, 4] },
  vocal: { label: '人声', gains: [-2, -1, 0, 2, 4, 4, 3, 1, 0, -1] },
  bass: { label: '重低音', gains: [7, 6, 5, 3, 1, 0, 0, 0, 0, 0], preamp: -4 },
  electronic: { label: '电子', gains: [4, 3, 1, 0, -2, 1, 1, 2, 4, 5] },
  night: { label: '夜间', gains: [-3, -2, 0, 1, 2, 1, 0, -1, -2, -3] },
}
function curvePath(values: number[], w = 560, h = 120): string {
  // Catmull-Rom-ish smooth path across 10 points
  const pts = values.map((v, i) => [ (i / (values.length - 1)) * w, h / 2 - (v / 12) * (h / 2 - 6) ])
  let d = 'M ' + pts[0][0] + ' ' + pts[0][1]
  for (let i = 0; i < pts.length - 1; i++) {
    const p0 = pts[i - 1] ?? pts[i], p1 = pts[i], p2 = pts[i + 1], p3 = pts[i + 2] ?? p2
    const c1x = p1[0] + (p2[0] - p0[0]) / 6, c1y = p1[1] + (p2[1] - p0[1]) / 6
    const c2x = p2[0] - (p3[0] - p1[0]) / 6, c2y = p2[1] - (p3[1] - p1[1]) / 6
    d += ' C ' + c1x + ' ' + c1y + ', ' + c2x + ' ' + c2y + ', ' + p2[0] + ' ' + p2[1]
  }
  return d
}
const path = computed(() => curvePath(gains.value))
const area = computed(() => path.value + ' L 560 120 L 0 120 Z')
function syncEngine() { if (!isTauri()) return; window.clearTimeout(saveTimer); if (syncing) { dirtyWhileSyncing = true; return }; syncing = true; dirtyWhileSyncing = false; const snapshot = { gains: normalizeEqGains(gains.value), preamp: normalizeEqPreamp(preamp.value), enabled: enabled.value }; return api.eqSet(snapshot.gains, snapshot.preamp, snapshot.enabled).catch(() => {}).finally(() => { syncing = false; if (dirtyWhileSyncing) { dirtyWhileSyncing = false; void syncEngine() } }) }
function push() { rememberPrefs(); if (!isTauri()) return; window.clearTimeout(saveTimer); saveTimer = window.setTimeout(() => { void syncEngine() }, 45) }
function onBand(i: number, v: number) { if (i < 0 || i >= gains.value.length) return; const g = [...gains.value]; g[i] = normalizeEqGains(Object.assign(new Array(10).fill(0), g, { [i]: v }))[i]; gains.value = g; preset.value = 'custom'; push() }
// Presets include their preamp (bass uses -4 dB); editing it produces a custom curve just like editing a band.
function onPreamp(v: number) { preamp.value = normalizeEqPreamp(v); preset.value = 'custom'; push() }
function applyPreset(key: string) { const p = presets[key]; if (!p) return; preset.value = key; gains.value = [...p.gains]; preamp.value = p.preamp ?? 0; enabled.value = true; push() }
function togglePower() { enabled.value = !enabled.value; push() }
function reset() { preset.value = 'flat'; gains.value = new Array(10).fill(0); preamp.value = 0; enabled.value = true; push() }
function fmtDb(v: number) { return (v > 0 ? '+' : '') + v.toFixed(1) + ' dB' }
// Record each open so the second press of a double-click on a toolbar opener cannot dismiss the panel it just opened.
let openedAt = 0
watch(() => player.eqOpen, (open) => { if (open) openedAt = performance.now() }, { immediate: true })
function onBackdropDown() { if (backdropDismissAllowed(openedAt, performance.now())) { player.eqOpen = false; nav.bumpOverlay() } }
onMounted(async () => {
  // Apply the same persisted snapshot on every start (enabled is a real boolean, not server OR stale storage).
  const saved = savedPrefs()
  if (saved) { if (saved.gains) gains.value = normalizeEqGains(saved.gains); if (saved.preamp !== undefined) preamp.value = normalizeEqPreamp(saved.preamp); if (saved.enabled !== undefined) enabled.value = saved.enabled; if (saved.preset) preset.value = saved.preset }
  else { try { const g = JSON.parse(localStorage.getItem('wplayer.eqGains') || 'null'); if (Array.isArray(g) && g.length === 10) gains.value = normalizeEqGains(g); preamp.value = normalizeEqPreamp(localStorage.getItem('wplayer.eqPreamp')); } catch { /* ignore */ } }
  if (isTauri()) { try { const st = await api.eqGet(); if (st.freqs?.length) freqs.value = st.freqs; if (!saved) { gains.value = normalizeEqGains(st.gains); preamp.value = normalizeEqPreamp(st.preamp); enabled.value = st.enabled } else await syncEngine() } catch { /* ignore */ } }
  rememberPrefs()
})
onBeforeUnmount(() => { window.clearTimeout(saveTimer); saveTimer = 0 })
</script>

<template>
  <Teleport to="body">
    <Transition name="eq-pop">
      <div v-if="player.eqOpen" class="eq-backdrop" @pointerdown.self="onBackdropDown">
        <section class="eq glass-strong">
          <header class="eq-head">
            <div class="eq-title"><span class="eq-orb"><SlidersHorizontal :size="17" /></span><div><div class="eyebrow mono">10-BAND GRAPHIC EQUALIZER</div><h3>声场均衡器</h3></div></div>
            <div class="row gap-8">
              <button class="eq-power" :class="{ on: enabled }" @click="togglePower"><Power :size="14" /> {{ enabled ? '已启用' : '已旁通' }}</button>
              <button class="icon-btn" @click="player.eqOpen = false; nav.bumpOverlay()"><X :size="18" /></button>
            </div>
          </header>
          <div class="eq-presets">
            <button v-for="(p, k) in presets" :key="k" class="eq-preset" :class="{ on: preset === k && enabled }" @click="applyPreset(String(k))">{{ p.label }}</button>
            <button class="eq-preset reset" @click="reset"><RotateCcw :size="12" /> 重置</button>
          </div>
          <div class="eq-curve">
            <svg viewBox="0 0 560 120" preserveAspectRatio="none">
              <defs><linearGradient id="eqfill" x1="0" x2="1" y1="0" y2="0"><stop offset="0" stop-color="var(--accent-a)" stop-opacity="0.38" /><stop offset="1" stop-color="var(--accent-b)" stop-opacity="0.38" /></linearGradient><linearGradient id="eqline" x1="0" x2="1"><stop offset="0" stop-color="var(--accent-a)" /><stop offset="1" stop-color="var(--accent-b)" /></linearGradient></defs>
              <line x1="0" x2="560" y1="60" y2="60" stroke="rgba(255,255,255,0.14)" stroke-dasharray="4 5" />
              <line x1="0" x2="560" y1="3" y2="3" stroke="rgba(255,255,255,0.06)" /><line x1="0" x2="560" y1="117" y2="117" stroke="rgba(255,255,255,0.06)" />
              <path :d="area" fill="url(#eqfill)" :opacity="enabled ? 1 : 0.25" />
              <path :d="path" fill="none" stroke="url(#eqline)" stroke-width="3" stroke-linecap="round" :opacity="enabled ? 1 : 0.35" />
              <circle v-for="(g, i) in gains" :key="i" :cx="(i / 9) * 560" :cy="60 - (g / 12) * 54" r="4.5" fill="#fff" :opacity="enabled ? 1 : 0.4" />
            </svg>
            <div class="eq-scale"><span>+12 dB</span><span>0</span><span>−12 dB</span></div>
          </div>
          <div class="eq-bands">
            <div v-for="(g, i) in gains" :key="i" class="eq-band">
              <span class="eq-db mono">{{ g > 0 ? '+' : '' }}{{ g.toFixed(0) }}</span>
              <input class="eq-slider" type="range" min="-12" max="12" step="0.5" :value="g" :disabled="false" @input="onBand(i, Number(($event.target as HTMLInputElement).value))" />
              <span class="eq-hz mono">{{ labels[i] }}</span>
            </div>
          </div>
          <footer class="eq-foot">
            <div class="eq-pre"><span class="muted">前级增益</span><input type="range" min="-12" max="6" step="0.5" :value="preamp" @input="onPreamp(Number(($event.target as HTMLInputElement).value))" /><span class="mono eq-pre-val">{{ fmtDb(preamp) }}</span></div>
          <div class="muted eq-tip"><Sparkles :size="12" /> 10 段 RBJ 峰值滤波实时作用于 Rust 音频引擎（当前歌曲同样生效），设置会跨重启保留；预设自带前级衰减以防削波。</div>
          </footer>
        </section>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.eq-backdrop { position: fixed; inset: 0; z-index: var(--z-eq, 130); background: rgba(3,5,12,0.45); backdrop-filter: blur(4px); display: flex; justify-content: flex-end; align-items: flex-end; padding: 24px 24px calc(var(--playerbar-h) + 28px); }
.eq { width: min(720px, 94vw); border-radius: 28px; padding: 22px 26px 20px; box-shadow: var(--shadow-deep); border: 1px solid var(--glass-stroke-strong); }
.eq-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 14px; }
.eq-title { display: flex; align-items: center; gap: 12px; }
.eq-orb { width: 42px; height: 42px; border-radius: 14px; display: grid; place-items: center; color: #050a14; background: linear-gradient(135deg, var(--accent-a), var(--accent-b)); box-shadow: 0 8px 22px -8px var(--accent-b); }
.eyebrow { font-family: var(--font-mono); font-size: 9.5px; letter-spacing: 0.2em; color: var(--accent-a); }
.eq-head h3 { margin: 2px 0 0; font-size: 19px; font-weight: 730; }
.eq-power { display: inline-flex; align-items: center; gap: 6px; height: 32px; padding: 0 14px; border-radius: 99px; font-size: 12.5px; font-weight: 650; color: var(--text-low); background: var(--glass-1); border: 1px solid var(--glass-stroke); transition: all var(--dur-fast); }
.eq-power.on { color: #050a14; background: linear-gradient(110deg, var(--accent-a), var(--accent-b)); border-color: transparent; }
.eq-presets { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 12px; }
.eq-preset { display: inline-flex; align-items: center; gap: 4px; height: 30px; padding: 0 13px; border-radius: 99px; font-size: 12.5px; font-weight: 600; color: var(--text-mid); background: var(--glass-1); border: 1px solid transparent; transition: all var(--dur-fast); }
.eq-preset:hover { background: var(--glass-2); color: var(--text-hi); }
.eq-preset.on { color: var(--text-hi); border-color: color-mix(in srgb, var(--accent-a) 45%, transparent); background: color-mix(in srgb, var(--accent-a) 16%, transparent); }
.eq-preset.reset { color: var(--text-low); margin-left: auto; }
.eq-curve { position: relative; border-radius: 18px; padding: 8px 14px 6px; background: linear-gradient(180deg, rgba(8,11,24,0.5), rgba(8,11,24,0.25)); border: 1px solid var(--glass-stroke); margin-bottom: 10px; }
.eq-curve svg { display: block; width: 100%; height: 104px; }
.eq-scale { display: flex; justify-content: space-between; font-family: var(--font-mono); font-size: 9.5px; color: var(--text-faint); padding: 0 4px 2px; }
.eq-bands { display: grid; grid-template-columns: repeat(10, 1fr); gap: 4px; padding: 4px 4px 0; }
.eq-band { display: flex; flex-direction: column; align-items: center; gap: 6px; }
.eq-db { font-size: 10px; color: var(--text-low); min-width: 32px; text-align: center; }
.eq-hz { font-size: 11px; color: var(--text-mid); font-weight: 600; }
.eq-slider { -webkit-appearance: none; appearance: none; width: 112px; height: 5px; transform: rotate(-90deg); margin: 52px 0; border-radius: 99px; background: linear-gradient(90deg, color-mix(in srgb, var(--accent-a) 60%, rgba(255,255,255,0.12)), color-mix(in srgb, var(--accent-b) 60%, rgba(255,255,255,0.12))); outline: none; cursor: pointer; accent-color: var(--accent-a); }
.eq-slider::-webkit-slider-thumb { -webkit-appearance: none; width: 16px; height: 16px; border-radius: 50%; background: #fff; box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent-a) 55%, transparent), 0 2px 8px rgba(0,0,0,0.5); cursor: grab; }
.eq-foot { display: flex; flex-direction: column; gap: 8px; margin-top: 2px; border-top: 1px solid var(--glass-stroke); padding-top: 12px; }
.eq-pre { display: flex; align-items: center; gap: 10px; font-size: 12.5px; }
.eq-pre input { flex: 1; accent-color: var(--accent-a); }
.eq-pre-val { min-width: 64px; text-align: right; color: var(--accent-a); font-size: 12px; }
.eq-tip { display: flex; align-items: flex-start; gap: 6px; font-size: 11.5px; line-height: 1.6; }
.eq-tip :deep(svg) { flex-shrink: 0; margin-top: 3px; color: var(--accent-a); }
.eq-pop-enter-active, .eq-pop-leave-active { transition: opacity 0.22s, transform 0.28s var(--ease-out); }
.eq-pop-enter-from, .eq-pop-leave-to { opacity: 0; transform: translateY(14px) scale(0.98); }
</style>
