<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Settings, FolderPlus, Trash2, HardDrive, Palette, Info, Keyboard, Cloud, Tv, RefreshCw, CheckCircle2, Heart, Github, Scale, Volume2, Sun, Moon, Database, ShieldCheck, ExternalLink, Sparkles, ListMusic, X, DownloadCloud, LoaderCircle, Bell, MonitorUp, SlidersHorizontal, MessageSquareText, Rocket, FolderOpen, Download, Music2, Type, Eraser, Save } from 'lucide-vue-next'
import { api, isTauri } from '@/api'
import { useLibraryStore } from '@/stores/library'
import { usePlayerStore } from '@/stores/player'
import { useNavStore } from '@/stores/nav'

const library = useLibraryStore()
const player = usePlayerStore()
const nav = useNavStore()
const emit = defineEmits<{ login: [provider: 'netease' | 'bilibili'] }>()
const info = ref<{ version: string; dataDir: string; platform: string; arch: string } | null>(null)
const manualPath = ref('')
const downloadDir = ref('')
const cacheDir = ref('')
const dirMsg = ref('')
const dlBusy = ref(false)
const dlStyle = ref({ opacity: 1, scale: 1, translation: true, accent: '#3ef0c8', accentB: '#9d7bff', bg: 'transparent', bgColor: '#0a0e1e', showNext: true, stroke: true, bold: true })
async function loadDirs() { if (!isTauri()) return; try { downloadDir.value = await api.neDownloadDirGet(); cacheDir.value = await api.audioCacheGetDir() } catch { /* ignore */ } }
async function pickDownloadDir() { if (!isTauri()) return; try { const d = await api.neDownloadPickDir(); if (d) { downloadDir.value = await api.neDownloadDirSet(d); dirMsg.value = '下载目录已设置为 ' + downloadDir.value } } catch (e) { dirMsg.value = (e as Error).message || '设置下载目录失败' } }
async function applyDownloadDir(dir: string) { if (dlBusy.value || !isTauri()) return; dlBusy.value = true; try { downloadDir.value = await api.neDownloadDirSet(dir.trim()); dirMsg.value = dir.trim() ? '下载目录已设置为 ' + downloadDir.value : '已恢复默认下载目录：' + downloadDir.value } catch (e) { dirMsg.value = (e as Error).message || '设置下载目录失败' } finally { dlBusy.value = false } }
async function pickCacheDir() { if (!isTauri()) return; try { const d = await api.pickFolder(); if (d) { cacheDir.value = await api.audioCacheSetDir(d); dirMsg.value = '音频缓存目录已设置为 ' + cacheDir.value } } catch (e) { dirMsg.value = (e as Error).message || '设置缓存目录失败' } }
async function applyCacheDir(dir: string) { if (dlBusy.value || !isTauri()) return; dlBusy.value = true; try { cacheDir.value = await api.audioCacheSetDir(dir.trim()); dirMsg.value = dir.trim() ? '音频缓存目录已设置为 ' + cacheDir.value : '已恢复默认缓存目录：' + cacheDir.value } catch (e) { dirMsg.value = (e as Error).message || '设置缓存目录失败' } finally { dlBusy.value = false } }
async function resetCacheDir() { await applyCacheDir('') }
function saveLyricsStyle() { try { localStorage.setItem('wplayer.desktopLyricsStyle', JSON.stringify(dlStyle.value)); if (isTauri()) void api.lyricsWindowSaveState({ ...dlStyle.value } as any).catch(() => {}); player.toast('桌面歌词样式已保存', 'success') } catch { /* ignore */ } }
function resetLyricsStyle() { dlStyle.value = { opacity: 1, scale: 1, translation: true, accent: '#3ef0c8', accentB: '#9d7bff', bg: 'transparent', bgColor: '#0a0e1e', showNext: true, stroke: true, bold: true }; saveLyricsStyle() }

const activeSection = ref<'library' | 'accounts' | 'appearance' | 'downloads' | 'shortcuts' | 'about'>('library')
const qualities = [{ v: 'standard', l: '标准 128k' }, { v: 'higher', l: '较高 192k' }, { v: 'exhigh', l: '极高 320k' }, { v: 'lossless', l: '无损 SQ' }, { v: 'hires', l: 'Hi-Res' }]
const quality = ref(localStorage.getItem('wplayer.neteaseQuality') || 'exhigh')
const theme = computed(() => nav.theme)
const updateState = ref<'idle' | 'checking' | 'latest' | 'available' | 'error'>('idle')
const updateInfo = ref<any>(null)
async function doCheckUpdate() { if (!isTauri()) { player.toast('检查更新仅在桌面端可用', 'info'); return } updateState.value = 'checking'; try { const info = await api.checkUpdate(); updateInfo.value = info; if (info.error) updateState.value = 'error'; else if (info.hasUpdate) updateState.value = 'available'; else updateState.value = 'latest' } catch (e) { updateState.value = 'error'; updateInfo.value = { error: (e as Error).message } } }
function downloadUpdate() { const url = updateInfo.value?.assetUrl || updateInfo.value?.url; if (url) void api.openExternal(url).catch(() => {}) }

onMounted(async () => { if (isTauri()) { try { info.value = await api.appInfo() } catch { /* ignore */ } }
  void loadDirs()
  try { const raw = localStorage.getItem('wplayer.desktopLyricsStyle'); if (raw) dlStyle.value = { ...dlStyle.value, ...JSON.parse(raw) } } catch { /* ignore */ }
  try { if (isTauri()) { const saved = await api.lyricsWindowReadState(); if (saved && Object.keys(saved).length) dlStyle.value = { ...dlStyle.value, ...(saved as any) } } } catch { /* ignore */ }
})
async function persistFolders() { if (!isTauri()) return; try { const i = await api.appInfo(); await api.savePrefs({ ...i.prefs, folders: library.folders }) } catch { /* ignore */ } }
async function addFolder() { const rep = await library.addFolders(); if (rep) player.toast(`扫描完成：新增 ${rep.audioAdded} 首音乐、${rep.videoAdded} 个视频`, 'success') }
async function addManual() {
  const p = manualPath.value.trim(); if (!p) return
  if (!library.folders.includes(p)) { library.folders = [...library.folders, p]; await persistFolders() }
  manualPath.value = ''
  const rep = await library.scan(); if (rep) player.toast(`扫描完成：新增 ${rep.audioAdded} 首音乐、${rep.videoAdded} 个视频`, 'success')
}
async function removeFolder(f: string) { library.folders = library.folders.filter((x) => x !== f); await persistFolders(); player.toast('已从监视列表移除（不会删除磁盘上的文件）', 'info') }
async function rescan() { const rep = await library.scan(); if (rep) player.toast(`曲库已同步：新增 ${rep.audioAdded + rep.videoAdded}，移除 ${rep.removed}`, 'success') }
function setQuality(q: string) { quality.value = q; localStorage.setItem('wplayer.neteaseQuality', q) }
function open(url: string) { void api.openExternal(url).catch(() => {}) }
const shortcuts = [
  ['Ctrl K', '唤起指令中心 / 全局搜索'], ['Space', '播放 / 暂停'], ['F', '进入或退出沉浸播放页'], ['Esc', '关闭面板 / 退出播放页'], ['M', '静音 / 取消静音'], ['Alt + → / ←', '下一首 / 上一首'], ['Ctrl + → / ←', '快进 / 快退 10 秒'], ['Alt + ↑ / ↓', '音量增大 / 减小'], ['视频中 ← / →', '后退 / 前进 5 秒'], ['双击卡片', '立即播放'], ['Alt + Shift + L', '开关桌面歌词'], ['Alt + Shift + U', '解锁 / 锁定桌面歌词'],
]
const cacheBusy = ref(false)
const cacheMsg = ref('')
async function clearAudioCache() {
  if (!isTauri()) return
  cacheBusy.value = true
  try { const freed = await api.audioCacheClear(); cacheMsg.value = '已清理 ' + (freed / 1048576).toFixed(1) + ' MB。' } catch (e) { cacheMsg.value = (e as Error).message || '清理失败' } finally { cacheBusy.value = false }
}
</script>

<template>
  <div class="view settings-view">
    <header class="page-head">
      <div><div class="eyebrow mono">SETTINGS & ABOUT</div><h1><Settings :size="27" /> 设置与关于</h1><p class="muted desc">WPlayer 本地优先、无遥测、开源透明。这里管理曲库目录、账号与外观。</p></div>
    </header>

    <div class="settings-layout">
      <nav class="set-nav glass">
        <button :class="{ on: activeSection === 'library' }" @click="activeSection = 'library'"><HardDrive :size="16" /> 曲库目录</button>
        <button :class="{ on: activeSection === 'accounts' }" @click="activeSection = 'accounts'"><Cloud :size="16" /> 账号与音源</button>
        <button :class="{ on: activeSection === 'appearance' }" @click="activeSection = 'appearance'"><Palette :size="16" /> 外观与主题</button>
        <button :class="{ on: activeSection === 'shortcuts' }" @click="activeSection = 'shortcuts'"><Keyboard :size="16" /> 快捷键</button>
        <button :class="{ on: activeSection === 'downloads' }" @click="activeSection = 'downloads'"><Download :size="16" /> 下载与歌词</button>
        <button :class="{ on: activeSection === 'about' }" @click="activeSection = 'about'"><Info :size="16" /> 关于 WPlayer</button>
      </nav>

      <div class="set-content">
        <!-- Library -->
        <section v-if="activeSection === 'library'" class="glass set-card fade-up">
          <h2><HardDrive :size="19" /> 曲库目录</h2>
          <p class="muted">WPlayer 会递归扫描这些文件夹中的音频与视频，读取标签与内嵌封面并存入本地 SQLite 数据库。文件只读，不会被修改或上传。</p>
          <div class="folder-list">
            <div v-for="f in library.folders" :key="f" class="folder-item"><HardDrive :size="15" /><span class="mono ellipsis grow" :title="f">{{ f }}</span><button class="icon-btn" title="移除" @click="removeFolder(f)"><X :size="15" /></button></div>
            <div v-if="!library.folders.length" class="muted no-folder">尚未添加任何目录</div>
          </div>
          <div class="row gap-8 wrap">
            <button class="btn primary" @click="addFolder"><FolderPlus :size="15" /> 选择文件夹并扫描</button>
            <button class="btn" @click="rescan"><RefreshCw :size="15" /> 重新扫描全部</button>
          </div>
          <div class="manual"><input v-model="manualPath" class="input" placeholder="或直接粘贴文件夹路径，例如 D:\Music" @keydown.enter="addManual" /><button class="btn" @click="addManual">添加路径</button></div>
          <div class="stats-row">
            <div class="stat-box"><b class="mono">{{ library.tracks.length }}</b><span>首音乐</span></div>
            <div class="stat-box"><b class="mono">{{ library.videos.length }}</b><span>个视频</span></div>
            <div class="stat-box"><b class="mono">{{ library.albums.length }}</b><span>张专辑</span></div>
            <div class="stat-box"><b class="mono">{{ library.artists.length }}</b><span>位艺术家</span></div>
          </div>
        </section>

        <!-- Accounts -->
        <section v-else-if="activeSection === 'accounts'" class="glass set-card fade-up">
          <h2><Cloud :size="19" /> 账号与在线音源</h2>
          <p class="muted">在线功能通过各平台公开接口提供，登录凭据仅保存在本机系统凭据库（Windows Credential Manager / macOS Keychain / Secret Service）。</p>
          <div class="acct-row">
            <div class="acct-icon rose"><Cloud :size="22" /></div>
            <div class="grow"><div class="acct-title">网易云音乐</div><div class="muted acct-desc">{{ library.neteaseAccount ? '已登录 · ' + library.neteaseAccount.nickname + ' · UID ' + library.neteaseAccount.uid : '未登录 · 游客可使用搜索、榜单、歌单、歌词与试听' }}</div></div>
            <button v-if="!library.neteaseAccount" class="btn primary sm" @click="emit('login', 'netease')">登录</button>
            <span v-else class="chip"><CheckCircle2 :size="12" /> 已连接</span>
          </div>
          <div class="acct-row">
            <div class="acct-icon cyan"><Tv :size="22" /></div>
            <div class="grow"><div class="acct-title">哔哩哔哩</div><div class="muted acct-desc">{{ library.biliNav?.loggedIn ? '已登录 · ' + library.biliNav.uname + ' · Lv.' + library.biliNav.level : '未登录 · 游客可浏览热门、排行榜与搜索，弹幕可匿名获取' }}</div></div>
            <button v-if="!library.biliNav?.loggedIn" class="btn primary sm bili" @click="emit('login', 'bilibili')">登录</button>
            <span v-else class="chip"><CheckCircle2 :size="12" /> 已连接</span>
          </div>
          <div class="quality-row"><div class="grow"><div class="acct-title">网易云音质偏好</div><div class="muted acct-desc">实际可用音质取决于你的账号等级与歌曲版权</div></div><select v-model="quality" class="select" @change="setQuality(quality)"><option v-for="q in qualities" :key="q.v" :value="q.v">{{ q.l }}</option></select></div>
          <div class="note glass"><ShieldCheck :size="16" /><div><b>合规声明</b><p class="muted">WPlayer 仅播放当前账号与接口正常返回的内容，不提供付费墙绕过、版权规避或 DRM 破解。在线平台接口可能随时调整，若遇风控请稍后重试或使用本地曲库。</p></div></div>
        </section>

        <!-- Appearance -->
        <section v-else-if="activeSection === 'appearance'" class="glass set-card fade-up">
          <h2><Palette :size="19" /> 外观与主题</h2>
          <p class="muted">极光声场 Aurora Glass 以深空墨色为底，随当前封面实时提取主色，驱动背景极光、按钮与歌词光晕。</p>
          <div class="theme-cards">
            <button class="theme-card" :class="{ on: theme === 'dark' }" @click="theme === 'light' && nav.toggleTheme()"><div class="theme-preview dark"><span></span><i></i></div><div class="row gap-8"><Moon :size="15" /><b>极夜</b><span class="muted">深空墨色 · 极光霓虹</span></div></button>
            <button class="theme-card" :class="{ on: theme === 'light' }" @click="theme === 'dark' && nav.toggleTheme()"><div class="theme-preview light"><span></span><i></i></div><div class="row gap-8"><Sun :size="15" /><b>晨光</b><span class="muted">柔白雾面 · 清晨极光</span></div></button>
          </div>
          <div class="swatches"><span class="muted">当前动态色板</span><i :style="{ background: player.palette.a }" title="主极光色"></i><i :style="{ background: player.palette.b }" title="副极光色"></i><i :style="{ background: player.palette.c }" title="点缀色"></i><span class="mono muted small">{{ player.palette.a }} · {{ player.palette.b }} · {{ player.palette.c }}</span></div>
          <div class="setting-row"><Volume2 :size="17" /><div class="grow"><div class="acct-title">播放音量</div><div class="muted acct-desc">{{ Math.round(player.volume * 100) }}%</div></div><input type="range" min="0" max="1" step="0.01" :value="player.volume" @input="player.setVolume(Number(($event.target as HTMLInputElement).value))" /></div>
        </section>

        <!-- Downloads & Desktop Lyrics -->
        <section v-else-if="activeSection === 'downloads'" class="glass set-card fade-up">
          <h2><Download :size="19" /> 下载与桌面歌词</h2>
          <p class="muted">网易云歌曲（单曲与歌单批量）下载到下方目录，每个音频会同时保存同名 .lrc 歌词文件。</p>
          <h3 class="sub-h">网易云下载目录</h3>
          <div class="dir-box glass">
            <FolderOpen :size="16" />
            <input class="dir-input mono" :value="downloadDir" placeholder="默认：应用数据目录/downloads/netease" spellcheck="false" @change="applyDownloadDir(($event.target as HTMLInputElement).value)" />
            <button class="btn sm primary" :disabled="dlBusy" @click="pickDownloadDir"><FolderOpen :size="13" /> 选择文件夹</button>
            <button class="btn sm" :disabled="dlBusy" @click="applyDownloadDir(downloadDir)"><Save :size="13" /> 保存</button>
            <button class="btn sm" :disabled="dlBusy" title="恢复默认下载目录" @click="applyDownloadDir('')"><Eraser :size="13" /> 默认</button>
          </div>
          <div class="muted small" style="margin:6px 4px 14px">可以直接粘贴任意文件夹路径（例如 D:\Music\WPlayer）后按回车或点「保存」；目录不存在时会自动创建。{{ dirMsg }}</div>
          <h3 class="sub-h">音频播放缓存目录</h3>
          <div class="dir-box glass">
            <Database :size="16" />
            <input class="dir-input mono" :value="cacheDir" placeholder="默认：应用数据目录/audio-cache" spellcheck="false" @change="applyCacheDir(($event.target as HTMLInputElement).value)" />
            <button class="btn sm" :disabled="dlBusy" @click="pickCacheDir"><FolderOpen :size="13" /> 选择文件夹</button>
            <button class="btn sm" :disabled="dlBusy" @click="resetCacheDir"><Eraser :size="13" /> 默认</button>
            <button class="btn sm" :disabled="dlBusy" @click="applyCacheDir(cacheDir)"><Save :size="13" /> 保存</button>
          </div>
          <div class="muted small" style="margin:6px 4px 14px">在线歌曲首次播放时会缓存到该目录，之后拖动进度、重新播放都从本地读取。</div>
          <h3 class="sub-h">桌面歌词样式</h3>
          <div class="dl-style-box glass">
            <div class="dl-style-row"><span>背景</span><div class="seg"><button :class="{ on: dlStyle.bg === 'transparent' }" @click="dlStyle.bg = 'transparent'">完全透明（默认）</button><button :class="{ on: dlStyle.bg === 'glass' }" @click="dlStyle.bg = 'glass'">毛玻璃卡片</button><button :class="{ on: dlStyle.bg === 'solid' }" @click="dlStyle.bg = 'solid'">纯色卡片</button></div></div>
            <label v-if="dlStyle.bg === 'solid'" class="dl-style-row"><span>卡片颜色</span><input type="color" v-model="dlStyle.bgColor" /></label>
            <label class="dl-style-row"><span>文字不透明度 <b>{{ Math.round(dlStyle.opacity * 100) }}%</b></span><input type="range" min="0.25" max="1" step="0.05" v-model.number="dlStyle.opacity" /></label>
            <label class="dl-style-row"><span>字号缩放 <b>{{ Math.round(dlStyle.scale * 100) }}%</b></span><input type="range" min="0.6" max="1.8" step="0.05" v-model.number="dlStyle.scale" /></label>
            <label class="dl-style-row"><span>主色（渐变尾色）</span><input type="color" v-model="dlStyle.accent" /></label>
            <label class="dl-style-row"><span>辅色</span><input type="color" v-model="dlStyle.accentB" /></label>
            <div class="dl-style-checks"><label><input type="checkbox" v-model="dlStyle.translation" /> 显示翻译</label><label><input type="checkbox" v-model="dlStyle.showNext" /> 显示下一句</label><label><input type="checkbox" v-model="dlStyle.stroke" /> 文字描边阴影</label><label><input type="checkbox" v-model="dlStyle.bold" /> 加粗歌词</label></div>
            <div class="row gap-8 wrap" style="margin-top:8px"><button class="btn sm primary" @click="saveLyricsStyle"><Save :size="13" /> 保存并应用到桌面歌词</button><button class="btn sm" @click="resetLyricsStyle"><Eraser :size="13" /> 恢复默认</button><button class="btn sm" @click="player.toggleDesktopLyrics()"><MonitorUp :size="13" /> {{ player.lyricsWindowOpen ? '关闭桌面歌词' : '打开桌面歌词' }}</button></div>
            <div class="muted small" style="margin-top:8px">桌面歌词窗口中也可双击歌词打开同样的设置面板；锁定后鼠标穿透，可通过托盘菜单「解锁 / 锁定桌面歌词」或快捷键 Alt+Shift+U 解锁，也可在设置页直接关闭后重新打开。</div>
          </div>
        </section>

        <!-- Shortcuts -->
        <section v-else-if="activeSection === 'shortcuts'" class="glass set-card fade-up">
          <h2><Keyboard :size="19" /> 键盘快捷键</h2>
          <p class="muted">所有核心操作都可以脱离鼠标完成，像指挥家一样控制你的声场。</p>
          <div class="shortcut-grid"><div v-for="[k, d] in shortcuts" :key="k" class="sc-item"><kbd>{{ k }}</kbd><span>{{ d }}</span></div></div>
        </section>

        <!-- About -->
        <section v-else class="glass set-card fade-up">
          <div class="about-hero">
            <div class="about-logo"><span class="logo-bars"><i></i><i></i><i></i><i></i><i></i></span></div>
            <div><h2 class="about-title">WPlayer <span class="gradient-text">极光声场</span></h2><p class="muted">用 Rust 打造的统一播放器 · 本地音乐与视频 · 在线网易云 · 在线哔哩哔哩</p></div>
          </div>
          <p class="about-text">WPlayer 将三种声源收进同一个声场：本地曲库完全离线可用，网易云音乐与哔哩哔哩作为内置音源共享同一个播放队列、搜索入口与正在播放舞台。核心播放、曲库扫描、协议加密、弹幕解码与媒体代理全部由 Rust 原生实现，界面由 Tauri 2 + Vue 3 驱动。</p>
          <div class="about-grid">
            <div class="about-cell"><b>版本</b><span class="mono">v{{ info?.version ?? '0.1.0' }}</span></div>
            <div class="about-cell"><b>运行平台</b><span class="mono">{{ info?.platform ?? '—' }} / {{ info?.arch ?? '—' }}</span></div>
            <div class="about-cell"><b>技术栈</b><span>Tauri 2 · Rust · Vue 3 · TypeScript · SQLite · rodio / Symphonia</span></div>
            <div class="about-cell"><b>数据目录</b><span class="mono ellipsis" :title="info?.dataDir">{{ info?.dataDir ?? '—' }}</span></div>
            <div class="about-cell"><b>开源许可</b><span>MIT OR Apache-2.0 双许可</span></div>
            <div class="about-cell"><b>隐私</b><span>无遥测、无广告、无账号上传</span></div>
          </div>
          <h3 class="sub-h">Rust Workspace 架构</h3>
          <div class="crates">
            <div class="crate"><b>wplayer-core</b><span>跨声源统一媒体模型、歌词结构与错误类型</span></div>
            <div class="crate"><b>wplayer-audio</b><span>纯 Rust 音频引擎：rodio / Symphonia 解码输出 + FFT 实时频谱</span></div>
            <div class="crate"><b>wplayer-library</b><span>SQLite 曲库、lofty 标签与内嵌封面读取、增量扫描</span></div>
            <div class="crate"><b>wplayer-netease</b><span>基于 ncm-api-rs 的网易云适配，并融合 kaoyan-helper-next 的加密与降级经验</span></div>
            <div class="crate"><b>wplayer-bilibili</b><span>WBI 签名、DASH 取流、手写 Protobuf 弹幕解码、字幕、本地 Range 媒体代理</span></div>
            <div class="crate"><b>wplayer (src-tauri)</b><span>命令桥、凭据库、窗口与事件流</span></div>
          </div>
          <h3 class="sub-h">致谢与参考</h3>
          <p class="muted small">感谢 <a @click.prevent="open('https://github.com/SPlayer-Dev/ncm-api-rs')" href="#">ncm-api-rs</a>（WTFPL，网易云 Rust SDK）以及参考项目 <a @click.prevent="open('https://github.com/bggRGjQaUbCoE/PiliPlus')" href="#">PiliPlus</a>、<a @click.prevent="open('https://github.com/SPlayer-Dev/SPlayer')" href="#">SPlayer</a>、<a @click.prevent="open('https://github.com/qier222/YesPlayMusic')" href="#">YesPlayMusic</a>。WPlayer 未复制任何 GPL/AGPL 项目的源码或素材，仅借鉴其公开功能思路。网易云兜底传输逻辑整理自用户自有项目 kaoyan-helper-next。</p>
          <h3 class="sub-h">检查更新</h3>
          <div class="update-box glass">
            <div class="grow"><div class="acct-title">当前版本 v{{ info?.version ?? '0.1.7' }}</div><div class="muted acct-desc"><template v-if="updateState === 'idle'">从 GitHub Releases 检查最新版本，下载安装包后手动安装（不强制自动替换文件）。</template><template v-else-if="updateState === 'checking'">正在检查更新…</template><template v-else-if="updateState === 'latest'">已是最新版本 v{{ updateInfo?.latest }}。</template><template v-else-if="updateState === 'available'">发现新版本 <b>v{{ updateInfo?.latest }}</b> · {{ updateInfo?.publishedAt ? new Date(updateInfo.publishedAt).toLocaleDateString('zh-CN') : '' }}</template><template v-else>{{ updateInfo?.error || '检查更新失败' }}</template></div></div>
            <button class="btn sm" :disabled="updateState === 'checking'" @click="doCheckUpdate"><LoaderCircle v-if="updateState === 'checking'" :size="14" class="spin" /><RefreshCw v-else :size="14" /> 检查更新</button>
            <button v-if="updateState === 'available'" class="btn sm primary" @click="downloadUpdate"><DownloadCloud :size="14" /> 获取新版</button>
          </div>
          <h3 class="sub-h">播放缓存</h3>
          <div class="update-box glass">
            <div class="grow"><div class="acct-title">网易云在线音频缓存</div><div class="muted acct-desc">在线歌曲首次播放前会下载到本地缓存，之后离线播放、拖动进度与切歌不再依赖网络。{{ cacheMsg }}</div></div>
            <button class="btn sm" :disabled="cacheBusy" @click="clearAudioCache"><LoaderCircle v-if="cacheBusy" :size="14" class="spin" /><Trash2 v-else :size="14" /> 清理缓存</button>
          </div>
          <h3 class="sub-h">v0.1.2 新增能力</h3>
          <div class="crates"><div class="crate"><b>桌面歌词 / 任务栏歌词</b><span>独立透明置顶歌词窗，可拖动、锁定鼠标穿透、调透明度/字号；底栏与标题栏同步当前歌词</span></div><div class="crate"><b>全局媒体键</b><span>Alt+Space 播放/暂停，Alt+Shift+←/→ 上一首/下一首，Alt+Shift+L 桌面歌词，Alt+Shift+Space 停止</span></div><div class="crate"><b>10 段均衡器</b><span>Rust 音频引擎内实时 RBJ 峰值滤波，9 套预设 + 手动调节 + 前级增益</span></div><div class="crate"><b>评论中心</b><span>网易云热门/全部评论、B 站最热/最新评论分页、点赞、楼中楼回复</span></div><div class="crate"><b>B 站功能扩展</b><span>相关推荐、标签、点赞、收藏夹、关注动态、我的关注、观看历史、稍后再看</span></div><div class="crate"><b>托盘与更新</b><span>关闭窗口最小化到系统托盘、托盘菜单控制播放；GitHub Releases 检查更新</span></div></div>
          <div class="row gap-8 wrap" style="margin-top:16px"><button class="btn" @click="open('https://github.com/CalmSun/wplayer')"><Github :size="15" /> GitHub 仓库</button><button class="btn ghost" @click="open('https://github.com/CalmSun/wplayer/issues')"><ExternalLink :size="15" /> 反馈问题</button></div>
        </section>
      </div>
    </div>
  </div>
</template>

<style scoped>
.settings-view { height: 100%; overflow-y: auto; padding: 10px 30px 40px 18px; }
.page-head { margin: 6px 4px 16px; }
.eyebrow { font-family: var(--font-mono); font-size: 10.5px; letter-spacing: 0.22em; color: var(--accent-a); margin-bottom: 6px; }
.page-head h1 { margin: 0; font-size: 32px; font-weight: 760; letter-spacing: -0.025em; display: flex; align-items: center; gap: 12px; }
.desc { margin: 8px 0 0; font-size: 13px; }
.settings-layout { display: grid; grid-template-columns: 210px minmax(0, 1fr); gap: 18px; align-items: start; }
.set-nav { padding: 8px; border-radius: 22px; display: flex; flex-direction: column; gap: 2px; position: sticky; top: 0; }
.set-nav button { display: flex; align-items: center; gap: 10px; height: 42px; padding: 0 14px; border-radius: 13px; font-size: 13.5px; font-weight: 600; color: var(--text-mid); text-align: left; transition: all var(--dur-fast); }
.set-nav button:hover { background: var(--glass-1); color: var(--text-hi); }
.set-nav button.on { color: var(--text-hi); background: linear-gradient(100deg, color-mix(in srgb, var(--accent-a) 20%, transparent), color-mix(in srgb, var(--accent-b) 13%, transparent)); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent-a) 24%, transparent); }
.set-nav button.on :deep(svg) { color: var(--accent-a); }
.set-card { padding: 26px 28px; border-radius: 26px; min-height: 380px; }
.set-card h2 { margin: 0 0 8px; font-size: 21px; font-weight: 720; display: flex; align-items: center; gap: 9px; }
.set-card > p { margin: 0 0 18px; font-size: 13px; line-height: 1.75; }
.folder-list { display: flex; flex-direction: column; gap: 6px; margin-bottom: 16px; }
.folder-item { display: flex; align-items: center; gap: 10px; padding: 9px 10px 9px 14px; border-radius: 13px; background: var(--glass-1); border: 1px solid var(--glass-stroke); font-size: 12.5px; color: var(--text-mid); }
.folder-item :deep(svg) { color: var(--accent-a); flex-shrink: 0; }
.no-folder { padding: 18px; text-align: center; border: 1px dashed var(--glass-stroke-strong); border-radius: 14px; font-size: 12.5px; }
.row.wrap { flex-wrap: wrap; }
.manual { display: flex; gap: 8px; margin-top: 14px; }
.manual .input { flex: 1; user-select: text; }
.stats-row { display: grid; grid-template-columns: repeat(4, 1fr); gap: 10px; margin-top: 22px; }
.stat-box { padding: 14px; border-radius: 16px; background: var(--glass-1); border: 1px solid var(--glass-stroke); text-align: center; }
.stat-box b { display: block; font-size: 24px; font-weight: 600; color: var(--accent-a); }
.stat-box span { font-size: 12px; color: var(--text-low); }
.acct-row, .quality-row { display: flex; align-items: center; gap: 14px; padding: 14px 16px; border-radius: 18px; background: var(--glass-1); border: 1px solid var(--glass-stroke); margin-bottom: 10px; }
.acct-icon { width: 46px; height: 46px; border-radius: 14px; display: grid; place-items: center; flex-shrink: 0; }
.acct-icon.rose { color: #fff; background: linear-gradient(140deg, #ff4d6d, #c41e4a); }
.acct-icon.cyan { color: #fff; background: linear-gradient(140deg, #00a1d6, #fb7299); }
.acct-title { font-size: 14px; font-weight: 650; }
.acct-desc { font-size: 12px; margin-top: 2px; }
.btn.bili { background: linear-gradient(110deg, #00c8ff, #fb7299); color: #06121f; }
.select { height: 36px; padding: 0 12px; border-radius: 12px; background: var(--glass-2); border: 1px solid var(--glass-stroke); color: var(--text-hi); outline: none; cursor: pointer; font-size: 13px; }
.select option { background: #10162e; }
.note { display: flex; gap: 10px; padding: 14px 16px; border-radius: 16px; margin-top: 16px; font-size: 12.5px; line-height: 1.7; }
.note :deep(svg) { color: var(--accent-a); flex-shrink: 0; margin-top: 2px; }
.note b { display: block; margin-bottom: 2px; }
.note p { margin: 0; }
.theme-cards { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; margin-bottom: 18px; }
.theme-card { padding: 12px; border-radius: 20px; background: var(--glass-1); border: 1.5px solid var(--glass-stroke); text-align: left; transition: all var(--dur-fast); }
.theme-card:hover { border-color: var(--glass-stroke-strong); }
.theme-card.on { border-color: var(--accent-a); box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent-a) 16%, transparent); }
.theme-preview { position: relative; height: 110px; border-radius: 14px; overflow: hidden; margin-bottom: 10px; }
.theme-preview.dark { background: radial-gradient(60% 80% at 25% 30%, rgba(62,240,200,0.45), transparent 70%), radial-gradient(60% 80% at 75% 70%, rgba(157,123,255,0.55), transparent 70%), #070a16; }
.theme-preview.light { background: radial-gradient(60% 80% at 25% 30%, rgba(15,191,154,0.3), transparent 70%), radial-gradient(60% 80% at 75% 70%, rgba(123,92,255,0.3), transparent 70%), #f2f5ff; }
.theme-preview span { position: absolute; left: 14px; top: 16px; width: 34px; height: 34px; border-radius: 10px; background: linear-gradient(135deg, var(--accent-a), var(--accent-b)); }
.theme-preview i { position: absolute; left: 58px; top: 20px; width: 100px; height: 8px; border-radius: 6px; background: rgba(255,255,255,0.45); box-shadow: 0 18px 0 rgba(255,255,255,0.22); }
.theme-preview.light i { background: rgba(20,30,80,0.35); box-shadow: 0 18px 0 rgba(20,30,80,0.15); }
.theme-card b { font-size: 13.5px; } .theme-card .muted { font-size: 12px; }
.swatches { display: flex; align-items: center; gap: 8px; margin-bottom: 16px; font-size: 12.5px; flex-wrap: wrap; }
.swatches i { width: 22px; height: 22px; border-radius: 50%; border: 2px solid rgba(255,255,255,0.25); box-shadow: 0 2px 8px rgba(0,0,0,0.3); }
.small { font-size: 11.5px; }
.setting-row { display: flex; align-items: center; gap: 12px; padding: 12px 4px; }
.setting-row input[type=range] { width: 180px; accent-color: var(--accent-a); }
.shortcut-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
.sc-item { display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-radius: 12px; background: var(--glass-1); font-size: 13px; color: var(--text-mid); }
.sc-item kbd { min-width: 104px; text-align: center; font-family: var(--font-mono); font-size: 11.5px; padding: 4px 10px; border-radius: 8px; background: var(--glass-2); border: 1px solid var(--glass-stroke-strong); color: var(--text-hi); }
.about-hero { display: flex; align-items: center; gap: 16px; margin-bottom: 16px; }
.about-logo { width: 62px; height: 62px; border-radius: 20px; display: grid; place-items: center; background: linear-gradient(140deg, color-mix(in srgb, var(--accent-a) 32%, #0a1022), color-mix(in srgb, var(--accent-b) 34%, #0a1022)); border: 1px solid var(--glass-stroke-strong); box-shadow: var(--glow-a); }
.logo-bars { display: flex; align-items: center; gap: 3px; height: 28px; }
.logo-bars i { display: block; width: 4px; border-radius: 3px; background: linear-gradient(to top, var(--accent-a), var(--accent-b)); }
.logo-bars i:nth-child(1) { height: 12px; } .logo-bars i:nth-child(2) { height: 22px; } .logo-bars i:nth-child(3) { height: 28px; } .logo-bars i:nth-child(4) { height: 19px; } .logo-bars i:nth-child(5) { height: 10px; }
.about-title { margin: 0 0 4px !important; font-size: 26px !important; }
.about-hero p { margin: 0; font-size: 13px; }
.about-text { font-size: 13.5px; line-height: 1.8; color: var(--text-mid); margin: 0 0 18px !important; }
.about-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
.about-cell { display: flex; flex-direction: column; gap: 3px; padding: 11px 14px; border-radius: 13px; background: var(--glass-1); font-size: 12.5px; min-width: 0; }
.about-cell b { font-size: 11px; letter-spacing: 0.06em; color: var(--text-low); font-weight: 600; text-transform: uppercase; }
.sub-h { margin: 22px 0 10px; font-size: 15px; font-weight: 700; }
.crates { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
.crate { padding: 11px 14px; border-radius: 13px; background: var(--glass-1); border: 1px solid var(--glass-stroke); font-size: 12px; display: flex; flex-direction: column; gap: 3px; color: var(--text-mid); }
.crate b { font-family: var(--font-mono); font-size: 12px; color: var(--accent-a); font-weight: 600; }
.about-text a, .set-card p a { color: var(--accent-a); cursor: pointer; }
@media (max-width: 1100px) { .settings-layout { grid-template-columns: 1fr; } .set-nav { flex-direction: row; flex-wrap: wrap; position: static; } .about-grid, .crates, .shortcut-grid { grid-template-columns: 1fr; } }
.update-box { display: flex; align-items: center; gap: 12px; padding: 14px 16px; border-radius: 16px; margin-bottom: 6px; flex-wrap: wrap; }
.dir-box { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; padding: 10px 12px; border-radius: 16px; margin-top: 8px; }
.dir-box :deep(svg) { color: var(--accent-a); flex-shrink: 0; }
.dir-input { flex: 1; min-width: 200px; height: 34px; padding: 0 12px; border-radius: 10px; background: var(--glass-1); border: 1px solid var(--glass-stroke); color: var(--text-hi); font-size: 12px; outline: none; user-select: text; }
.dir-input:focus { border-color: color-mix(in srgb, var(--accent-a) 55%, transparent); }
.dl-style-box { display: flex; flex-direction: column; gap: 8px; padding: 14px 16px; border-radius: 18px; margin-top: 8px; }
.dl-style-row { display: flex; align-items: center; justify-content: space-between; gap: 12px; font-size: 12.5px; color: var(--text-mid); }
.dl-style-row b { color: var(--accent-a); font-weight: 600; margin-left: 4px; }
.dl-style-row input[type=range] { width: 180px; accent-color: var(--accent-a); }
.dl-style-row input[type=color] { width: 40px; height: 24px; border: none; background: transparent; padding: 0; }
.seg { display: flex; gap: 4px; flex-wrap: wrap; }
.seg button { padding: 4px 10px; border-radius: 99px; font-size: 11.5px; color: var(--text-mid); background: var(--glass-1); border: 1px solid var(--glass-stroke); }
.seg button.on { color: #06121a; background: linear-gradient(110deg, var(--accent-a), var(--accent-b)); font-weight: 700; border-color: transparent; }
.dl-style-checks { display: flex; flex-wrap: wrap; gap: 8px 18px; font-size: 12.5px; color: var(--text-mid); }
.dl-style-checks label { display: inline-flex; align-items: center; gap: 5px; cursor: pointer; }
.dl-style-checks input { accent-color: var(--accent-a); }
</style>