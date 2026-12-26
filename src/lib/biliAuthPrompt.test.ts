import { describe, expect, it } from 'vitest'
import { biliAccountErrorText, biliTabLabel, isAuthRequiredError, needsBiliLogin } from './biliAuthPrompt'
describe('Bilibili login guidance helpers', () => {
  it('detects authentication errors from host and API wording', () => {
    expect(isAuthRequiredError('authentication required: Bilibili 登录状态无效 (-101): 账号未登录')).toBe(true)
    expect(isAuthRequiredError('Bilibili 登录状态无效 (-111): csrf 校验失败')).toBe(true)
    expect(isAuthRequiredError('需要登录哔哩哔哩账号后才能操作稍后再看')).toBe(true)
    expect(isAuthRequiredError('Bilibili 风控限制 (-352): 风控校验失败')).toBe(false)
    expect(isAuthRequiredError(null)).toBe(false)
  })
  it('requires login only for account tabs when logged out', () => {
    expect(needsBiliLogin('history', false)).toBe(true)
    expect(needsBiliLogin('later', undefined)).toBe(true)
    expect(needsBiliLogin('following', true)).toBe(false)
    expect(needsBiliLogin('popular', false)).toBe(false)
    expect(needsBiliLogin('ranking', false)).toBe(false)
  })
  it('maps account tab auth failures to clear login guidance while keeping other errors', () => {
    expect(biliAccountErrorText('authentication required: Bilibili 登录状态无效 (-101): 账号未登录', 'history')).toBe('登录哔哩哔哩后可查看观看历史')
    expect(biliAccountErrorText('需要登录', 'later')).toBe('登录哔哩哔哩后可查看稍后再看')
    expect(biliAccountErrorText('Bilibili 风控限制 (-352): 风控校验失败', 'dynamic')).toBe('Bilibili 风控限制 (-352): 风控校验失败')
    expect(biliAccountErrorText('', 'following')).toBe('加载失败，请稍后重试')
    expect(biliTabLabel('favorites')).toBe('收藏夹')
  })
})
