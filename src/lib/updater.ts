import type { UpdateInfo, UpdateDownloadStatus } from '@/api'

export function formatBytes(n?: number | null): string {
  if (!n || n <= 0) return ''
  if (n < 1024) return n + ' B'
  if (n < 1024 * 1024) return (n / 1024).toFixed(n < 10240 ? 1 : 0) + ' KB'
  if (n < 1024 * 1024 * 1024) return (n / 1048576).toFixed(1) + ' MB'
  return (n / 1073741824).toFixed(2) + ' GB'
}

export function updateStatusTitle(info: UpdateInfo | null, checking: boolean): string {
  if (checking) return '正在检查更新…'
  if (!info) return '尚未检查更新'
  if (info.error && !info.latest) return info.error
  if (info.hasUpdate) return `发现新版本 v${info.latest}`
  if (info.latest) return `已是最新版本 v${info.latest}`
  return '暂时无法获取版本信息'
}

export function updateStatusDetail(info: UpdateInfo | null, checking: boolean): string {
  if (checking && !info) return '正在连接 GitHub Releases…'
  if (!info) return '从 GitHub Releases 检查最新版本，并将安装包下载到本地后由你确认安装。'
  if (info.error && !info.latest) return info.error
  if (info.cached) return '已展示上次缓存的版本信息（本次网络检查未取得更新）。'
  if (info.hasUpdate) return '可以下载安装包；下载完成后可一键运行安装程序并手动重启 WPlayer。'
  if (info.latest && info.source) return '当前版本已是发布站最新版本；如为本地开发版，可能高于已发布版本。'
  return ''
}

export function updateSourceLabel(info: UpdateInfo | null): string {
  if (!info) return ''
  if (info.source === 'api') return 'GitHub API'
  if (info.source === 'atom') return 'GitHub Releases Atom 回退'
  if (info.source === 'page') return 'GitHub Releases 页面回退'
  if (info.cached) return '本地缓存'
  return ''
}

export function updateAssetLabel(info: UpdateInfo | null): string {
  if (!info?.assetUrl) return ''
  const parts: string[] = []
  if (info.assetName) parts.push(info.assetName)
  const size = formatBytes(info.assetSize)
  if (size) parts.push(size)
  return parts.join(' · ')
}

export function downloadLabel(d: UpdateDownloadStatus | null): string {
  if (!d) return ''
  if (d.done) return `下载完成：${d.fileName}` + (d.total ? `（${formatBytes(d.total)}）` : '')
  if (d.active) { if (d.downloaded === 0) return '正在连接更新服务器…'; return `正在下载 ${d.percent.toFixed(0)}%` + (d.total ? ` · ${formatBytes(d.downloaded)} / ${formatBytes(d.total)}` : ` · ${formatBytes(d.downloaded)}`) }
  if (d.cancelled) return '已取消下载'
  if (d.error) return d.error
  return ''
}

export function shouldOfferUpdate(info: UpdateInfo | null): boolean { return !!info && info.hasUpdate === true && !!info.assetUrl }

export function updatePublishedText(info: UpdateInfo | null): string {
  if (!info?.publishedAt) return ''
  const d = new Date(info.publishedAt)
  return Number.isNaN(d.getTime()) ? '' : d.toLocaleString('zh-CN', { year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' })
}
