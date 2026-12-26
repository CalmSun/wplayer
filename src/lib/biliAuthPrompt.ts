/** True when a backend error message is an authentication requirement (English prefix or Chinese wording). */
export function isAuthRequiredError(message: unknown): boolean {
  const s = String(message ?? '')
  return /authentication required/i.test(s) || /登录状态无效|账号未登录|需要登录/.test(s)
}

/** Whether an account tab should show the login guidance panel instead of raw backend auth errors. */
export function needsBiliLogin(tab: string, loggedIn: boolean | undefined): boolean {
  return !loggedIn && ['dynamic', 'following', 'history', 'later', 'favorites'].includes(tab)
}

/** Human-readable text for a Bilibili account tab error, mapping auth failures to login guidance. */
export function biliAccountErrorText(message: unknown, tab: string): string {
  if (isAuthRequiredError(message)) return `登录哔哩哔哩后可查看${biliTabLabel(tab)}`
  return String(message ?? '') || '加载失败，请稍后重试'
}

export function biliTabLabel(tab: string): string {
  switch (tab) {
    case 'dynamic': return '关注动态'
    case 'following': return '关注列表'
    case 'history': return '观看历史'
    case 'later': return '稍后再看'
    case 'favorites': return '收藏夹'
    default: return '该内容'
  }
}
