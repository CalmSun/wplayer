/** Pure helpers for formatting times and counts in the comments drawer. */
export function formatTimeAgo(ms: number, now = Date.now()): string {
  if (!Number.isFinite(ms) || ms <= 0 || !Number.isFinite(now)) return ''
  const diff = Math.max(0, now - ms)
  const m = Math.floor(diff / 60000); if (m < 1) return '刚刚'; if (m < 60) return m + ' 分钟前'
  const h = Math.floor(m / 60); if (h < 24) return h + ' 小时前'
  const d = Math.floor(h / 24); if (d < 30) return d + ' 天前'
  const date = new Date(ms)
  return Number.isNaN(date.getTime()) ? '' : date.toLocaleDateString('zh-CN')
}
/** Shorten large counts without rounding 9,950 to '1.0万' (truncates to one decimal instead). */
export function formatCount(n: number): string {
  if (!Number.isFinite(n) || n < 0) return '0'
  if (n < 10000) return String(Math.floor(n))
  return (Math.floor(n / 1000) / 10).toFixed(1) + '万'
}
