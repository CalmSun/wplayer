<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import QRCode from 'qrcode'
import { X, Cloud, Tv, RefreshCw, Smartphone, ShieldCheck, LoaderCircle, CheckCircle2, LogOut, ScanLine, AlertCircle } from 'lucide-vue-next'
import { api } from '@/api'
import { useLibraryStore } from '@/stores/library'
import { usePlayerStore } from '@/stores/player'
import { modalEscapeAction } from '@/lib/modalKeys'
import { backdropDismissAllowed, isOpeningRepeatedClick } from '@/lib/pickerBackdrop'
import { isPlainEnterSubmit } from '@/lib/replySubmit'

const props = defineProps<{ initialProvider: 'netease' | 'bilibili' }>()
const emit = defineEmits<{ close: [] }>()
const library = useLibraryStore()
const player = usePlayerStore()
// Account buttons mount this dialog under the pointer. Guard only that opening gesture, not ordinary clicks inside.
const openedAt = performance.now()
function onLoginBackdropDown() { if (backdropDismissAllowed(openedAt, performance.now())) emit('close') }
function onOpeningRepeat(e: MouseEvent) { if (isOpeningRepeatedClick(e.detail, openedAt, performance.now())) { e.preventDefault(); e.stopPropagation() } }
const provider = ref(props.initialProvider)
const qrDataUrl = ref('')
const qrKey = ref('')
const statusText = ref('正在生成登录二维码…')
const qrState = ref<'loading' | 'waiting' | 'scanned' | 'success' | 'expired' | 'error'>('loading')
const phone = ref('')
const password = ref('')
const busy = ref(false)
const errorMsg = ref('')
const mode = ref<'qr' | 'phone' | 'cookie'>('qr')
const cookieText = ref('')
const cookieBusy = ref(false)
const cookieMsg = ref('')
async function importCookie() {
  if (!cookieText.value.trim()) { cookieMsg.value = '请粘贴包含 MUSIC_U 的 Cookie'; return }
  cookieBusy.value = true; cookieMsg.value = ''
  try {
    const acc = await api.neImportCookie(cookieText.value.trim())
    qrState.value = 'success'; statusText.value = '登录成功，欢迎回来'
    await library.refreshNeteaseAccount()
    player.toast('已登录网易云音乐 · ' + (acc.nickname || ''), 'success')
    window.setTimeout(() => emit('close'), 700)
  } catch (e) { cookieMsg.value = (e as Error).message || 'Cookie 无效或已过期' } finally { cookieBusy.value = false }
}
let pollTimer = 0
let pollFailures = 0
let generation = 0

async function startQr() {
  stopPoll()
  const gen = ++generation
  qrState.value = 'loading'; qrDataUrl.value = ''; qrKey.value = ''; errorMsg.value = ''; pollFailures = 0
  statusText.value = '正在生成登录二维码…'
  try {
    if (provider.value === 'netease') {
      const s = await api.neQrKey()
      if (gen !== generation) return
      qrKey.value = s.key
      qrDataUrl.value = await QRCode.toDataURL(s.url, { width: 420, margin: 1, color: { dark: '#05070f', light: '#ffffff' }, errorCorrectionLevel: 'M' })
      if (gen !== generation) return
      statusText.value = '请使用网易云音乐 App 扫码登录'; qrState.value = 'waiting'
      pollTimer = window.setInterval(pollNetease, 1800)
    } else {
      const s = await api.biliQrGenerate()
      if (gen !== generation) return
      qrKey.value = s.key
      qrDataUrl.value = await QRCode.toDataURL(s.url, { width: 420, margin: 1, color: { dark: '#05070f', light: '#ffffff' }, errorCorrectionLevel: 'M' })
      if (gen !== generation) return
      statusText.value = '请使用哔哩哔哩 App 扫码登录'; qrState.value = 'waiting'
      pollTimer = window.setInterval(pollBili, 1800)
    }
  } catch (e) { qrState.value = 'error'; errorMsg.value = (e as Error).message || '二维码生成失败'; statusText.value = '二维码生成失败' }
}
async function pollNetease() {
  if (!qrKey.value || qrState.value === 'success') return
  try {
    const r = await api.neQrCheck(qrKey.value)
    pollFailures = 0
    if (r.code === 800) { qrState.value = 'expired'; statusText.value = '二维码已过期，请刷新'; stopPoll() }
    else if (r.code === 801) { statusText.value = '等待扫码…' }
    else if (r.code === 802) { qrState.value = 'scanned'; statusText.value = '已扫码，请在手机上确认登录' }
    else if (r.loggedIn || (r.code === 803 && r.account)) {
      qrState.value = 'success'; statusText.value = '登录成功，欢迎回来'; stopPoll()
      await library.refreshNeteaseAccount()
      player.toast(`已登录网易云音乐 · ${r.account?.nickname ?? ''}`, 'success')
      window.setTimeout(() => emit('close'), 700)
    } else if (r.code !== 0) { statusText.value = r.message || '等待扫码…' }
  } catch (e) {
    pollFailures++
    if (pollFailures >= 3) { errorMsg.value = (e as Error).message || '登录状态查询失败'; statusText.value = '轮询登录状态失败，将继续重试' }
  }
}
async function pollBili() {
  if (!qrKey.value || qrState.value === 'success') return
  try {
    const r = await api.biliQrPoll(qrKey.value)
    pollFailures = 0
    if (r.code === 86038 || r.code === 86039) { qrState.value = 'expired'; statusText.value = '二维码已过期，请刷新'; stopPoll() }
    else if (r.code === 86101) { statusText.value = '等待扫码…' }
    else if (r.code === 86090) { qrState.value = 'scanned'; statusText.value = '已扫码，请在手机上确认登录' }
    else if (r.code === 0 || r.loggedIn) {
      qrState.value = 'success'; statusText.value = '登录成功，欢迎回来'; stopPoll()
      await library.refreshBiliNav()
      player.toast(`已登录哔哩哔哩 · ${library.biliNav?.uname ?? ''}`, 'success')
      window.setTimeout(() => emit('close'), 700)
    } else { statusText.value = r.message || '等待扫码…' }
  } catch (e) {
    pollFailures++
    if (pollFailures >= 3) { errorMsg.value = (e as Error).message || '登录状态查询失败'; statusText.value = '轮询登录状态失败，将继续重试' }
  }
}
function onPasswordKeydown(e: KeyboardEvent) {
  // Enter that confirms an IME candidate belongs to text composition, not to submitting credentials.
  if (!isPlainEnterSubmit(e)) return
  e.preventDefault()
  void phoneLogin()
}
async function phoneLogin() {
  if (!phone.value.trim() || !password.value) { errorMsg.value = '请输入手机号与密码'; return }
  busy.value = true; errorMsg.value = ''
  try {
    const acc = await api.neLoginPhone(phone.value.trim(), password.value)
    qrState.value = 'success'; statusText.value = '登录成功'
    await library.refreshNeteaseAccount()
    player.toast(`已登录网易云音乐 · ${acc.nickname}`, 'success')
    window.setTimeout(() => emit('close'), 600)
  } catch (e) { errorMsg.value = (e as Error).message || '登录失败' } finally { busy.value = false }
}
function stopPoll() { if (pollTimer) { window.clearInterval(pollTimer); pollTimer = 0 } }
watch(provider, () => { mode.value = 'qr'; void startQr() })
watch(mode, (m) => { if (m === 'qr') { void startQr() } else if (m === 'cookie') { stopPoll() } })
// Escape dismisses the dialog from anywhere inside it, including when focus is in the phone/password/Cookie inputs where the global shortcut handler only blurs the field. Capture phase prevents the app-level Escape handler from also acting on the page underneath.
function onModalKey(e: KeyboardEvent) {
  if (modalEscapeAction(e) !== 'close') return
  e.preventDefault(); e.stopImmediatePropagation()
  emit('close')
}
onMounted(() => { window.addEventListener('keydown', onModalKey, true); void startQr() })
onBeforeUnmount(() => { generation++; stopPoll(); window.removeEventListener('keydown', onModalKey, true) })
async function logout() {
  try {
    if (provider.value === 'netease') { await api.neLogout(); await library.refreshNeteaseAccount(); library.likedIds = []; player.toast('已退出网易云音乐，可重新扫码登录其他账号', 'success') }
    else { await api.biliLogout(); await library.refreshBiliNav(); player.toast('已退出哔哩哔哩', 'success') }
    emit('close')
  } catch (e) { errorMsg.value = (e as Error).message }
}
const isLoggedIn = computed(() => provider.value === 'netease' ? !!library.neteaseAccount : !!library.biliNav?.loggedIn)
const accountName = computed(() => provider.value === 'netease' ? library.neteaseAccount?.nickname : library.biliNav?.uname)
</script>

<template>
  <Teleport to="body">
    <div class="login-backdrop" @pointerdown.self="onLoginBackdropDown" @mousedown.capture="onOpeningRepeat" @mouseup.capture="onOpeningRepeat" @click.capture="onOpeningRepeat" @dblclick.capture="onOpeningRepeat">
      <div class="login glass-strong fade-up">
        <button class="icon-btn close-btn" @click="emit('close')"><X :size="18" /></button>
        <div class="login-head">
          <div class="eyebrow mono">ACCOUNT</div>
          <h2>连接你的声源</h2>
          <p class="muted">登录后可同步歌单、喜欢、评论与个人推荐。凭据仅保存在本机。</p>
        </div>
        <div class="tabs">
          <button class="tab" :class="{ on: provider === 'netease' }" @click="provider = 'netease'"><Cloud :size="16" /> 网易云音乐</button>
          <button class="tab" :class="{ on: provider === 'bilibili' }" @click="provider = 'bilibili'"><Tv :size="16" /> 哔哩哔哩</button>
        </div>

        <div v-if="isLoggedIn" class="already">
          <CheckCircle2 :size="34" />
          <div class="grow" style="min-width:0">
            <h3 class="ellipsis">当前账号：{{ accountName }}</h3>
            <p class="muted">如需切换到其他账号，请先退出当前登录，再重新扫码。</p>
          </div>
          <button class="btn sm danger" @click="logout"><LogOut :size="14" /> 退出并切换账号</button>
        </div>
        <template v-else>
          <div class="mode-row" v-if="provider === 'netease'">
            <button class="mode" :class="{ on: mode === 'qr' }" @click="mode = 'qr'">扫码登录</button>
            <button class="mode" :class="{ on: mode === 'phone' }" @click="mode = 'phone'">手机号密码</button>
            <button class="mode" :class="{ on: mode === 'cookie' }" @click="mode = 'cookie'">Cookie 导入</button>
          </div>
          <div v-if="mode === 'qr' || provider === 'bilibili'" class="qr-area">
            <div class="qr-box" :class="qrState">
              <img v-if="qrDataUrl" :src="qrDataUrl" alt="登录二维码" />
              <div v-else class="qr-placeholder"><LoaderCircle :size="30" class="spin" /></div>
              <div v-if="qrState === 'expired' || qrState === 'error'" class="qr-overlay">
                <button class="btn sm primary" @click="startQr"><RefreshCw :size="14" /> 刷新二维码</button>
              </div>
              <div v-if="qrState === 'success'" class="qr-overlay success"><CheckCircle2 :size="46" /></div>
            </div>
            <div class="qr-info">
              <div class="status" :class="qrState">
                <LoaderCircle v-if="qrState === 'loading' || qrState === 'waiting'" :size="15" class="spin" /><ScanLine v-else-if="qrState === 'scanned'" :size="16" /><ShieldCheck v-else :size="16" /><span>{{ statusText }}</span>
              </div>
              <ol class="steps">
                <li>打开 <b>{{ provider === 'netease' ? '网易云音乐' : '哔哩哔哩' }}</b> 手机 App，点击扫一扫</li>
                <li>扫描左侧二维码，并在手机上确认授权</li>
                <li>状态会自动变为「已扫码」→「登录成功」，无需刷新</li>
              </ol>
              <button class="btn sm" @click="startQr"><RefreshCw :size="14" /> 重新生成二维码</button>
              <p class="note muted">若二维码显示过期请点击刷新；游客模式下搜索、榜单、歌词与大部分试听仍可用。</p>
            </div>
          </div>
          <div v-else-if="mode === 'cookie'" class="cookie-area">
            <p class="note muted">若扫码被网易云风控拦截，可在已登录 music.163.com 的浏览器开发者工具 → 网络请求中复制完整 Cookie（必须包含 <b>MUSIC_U</b>），粘贴到下方导入。</p>
            <textarea v-model="cookieText" class="input cookie-input" rows="4" placeholder="MUSIC_U=...; __csrf=...; NMTID=..." spellcheck="false"></textarea>
            <div class="row gap-8">
              <button class="btn primary" :disabled="cookieBusy" @click="importCookie"><LoaderCircle v-if="cookieBusy" :size="15" class="spin" /><ShieldCheck v-else :size="15" /> 验证并导入</button>
            </div>
            <div v-if="cookieMsg" class="error"><AlertCircle :size="14" /> {{ cookieMsg }}</div>
            <p class="note muted">Cookie 仅保存在本机凭据库，不会上传到任何第三方。</p>
          </div>
          <div v-else class="phone-area">
            <div class="field"><Smartphone :size="16" /><input v-model="phone" class="input" placeholder="手机号" inputmode="numeric" autocomplete="username" /></div>
            <div class="field"><ShieldCheck :size="16" /><input v-model="password" class="input" type="password" placeholder="密码" autocomplete="current-password" @keydown.enter="onPasswordKeydown" /></div>
            <button class="btn primary" :disabled="busy" @click="phoneLogin"><LoaderCircle v-if="busy" :size="15" class="spin" /> 登录</button>
            <p class="note muted">密码经 MD5 后加密传输，只发送给网易云官方接口，不会保存在本机。</p>
          </div>
          <div v-if="errorMsg" class="error"><AlertCircle :size="14" /> {{ errorMsg }}</div>
        </template>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.login-backdrop { position: fixed; inset: 0; z-index: var(--z-login, 160); background: rgba(3,5,12,0.6); backdrop-filter: blur(10px); display: grid; place-items: center; }
.cookie-area { display: flex; flex-direction: column; gap: 10px; }
.cookie-input { width: 100%; resize: vertical; font-family: var(--font-mono); font-size: 12px; line-height: 1.5; padding: 10px 12px; border-radius: 14px; background: var(--glass-1); border: 1px solid var(--glass-stroke); color: var(--text-hi); }
.login { position: relative; width: min(620px, 92vw); border-radius: 30px; padding: 30px 32px 28px; box-shadow: var(--shadow-deep); }
.close-btn { position: absolute; right: 16px; top: 16px; }
.eyebrow { font-size: 10.5px; letter-spacing: 0.24em; color: var(--accent-a); font-weight: 600; }
.login-head h2 { margin: 6px 0 6px; font-size: 26px; font-weight: 750; letter-spacing: -0.02em; }
.login-head p { margin: 0; font-size: 13px; line-height: 1.65; }
.tabs { display: flex; gap: 8px; margin: 20px 0 18px; padding: 4px; border-radius: 16px; background: var(--glass-1); border: 1px solid var(--glass-stroke); }
.tab { flex: 1; display: inline-flex; align-items: center; justify-content: center; gap: 7px; height: 38px; border-radius: 12px; font-size: 13.5px; font-weight: 600; color: var(--text-low); transition: all var(--dur-fast); }
.tab:hover { color: var(--text-hi); }
.tab.on { color: var(--text-hi); background: linear-gradient(110deg, color-mix(in srgb, var(--accent-a) 20%, transparent), color-mix(in srgb, var(--accent-b) 16%, transparent)); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent-a) 30%, transparent); }
.mode-row { display: flex; gap: 16px; margin-bottom: 14px; }
.mode { font-size: 12.5px; color: var(--text-low); padding: 4px 0; border-bottom: 2px solid transparent; }
.mode.on { color: var(--text-hi); border-color: var(--accent-a); font-weight: 600; }
.qr-area { display: flex; gap: 24px; align-items: center; }
.qr-box { position: relative; width: 196px; height: 196px; border-radius: 22px; padding: 10px; background: #fff; flex-shrink: 0; box-shadow: 0 16px 40px -14px rgba(0,0,0,0.6); }
.qr-box img { width: 100%; height: 100%; border-radius: 12px; }
.qr-placeholder { width: 100%; height: 100%; display: grid; place-items: center; color: #0b1022; }
.qr-overlay { position: absolute; inset: 0; border-radius: 22px; background: rgba(255,255,255,0.9); display: grid; place-items: center; }
.qr-overlay.success { color: #0fbf9a; }
.qr-box.expired img, .qr-box.error img { opacity: 0.25; filter: blur(2px); }
.qr-info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 10px; align-items: flex-start; }
.status { display: inline-flex; align-items: center; gap: 7px; font-size: 13.5px; font-weight: 600; color: var(--text-hi); }
.status.success { color: var(--accent-a); }
.status.scanned { color: var(--accent-a); }
.steps { margin: 0; padding-left: 18px; font-size: 12.5px; color: var(--text-mid); line-height: 1.9; }
.note { margin: 0; font-size: 11.5px; line-height: 1.6; }
.phone-area { display: flex; flex-direction: column; gap: 12px; max-width: 360px; }
.field { display: flex; align-items: center; gap: 8px; color: var(--text-low); }
.field .input { user-select: text; }
.error { display: flex; align-items: center; gap: 6px; margin-top: 12px; color: #ff8a9c; font-size: 12.5px; }
.already { display: flex; align-items: center; gap: 14px; padding: 16px; border-radius: 18px; background: var(--glass-1); border: 1px solid var(--glass-stroke); color: var(--accent-a); }
.already h3 { margin: 0 0 2px; font-size: 15px; color: var(--text-hi); }
.already p { margin: 0; font-size: 12.5px; }
</style>
