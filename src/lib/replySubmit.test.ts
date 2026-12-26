import { describe, expect, it } from 'vitest'
import { isReplySubmitKey, replySendDecision } from './replySubmit'

describe('comment reply keyboard and in-flight guards', () => {
  it('submits on a finished Enter only, not during IME composition', () => {
    expect(isReplySubmitKey({ key: 'Enter', isComposing: false, keyCode: 13 })).toBe(true)
    expect(isReplySubmitKey({ key: 'Enter', isComposing: true })).toBe(false)
    expect(isReplySubmitKey({ key: 'Enter', keyCode: 229 })).toBe(false)
    expect(isReplySubmitKey({ key: 'a', isComposing: false })).toBe(false)
    expect(isReplySubmitKey(null)).toBe(false)
  })
  it('keeps blank, non-Bilibili and already-sending replies from issuing requests', () => {
    expect(replySendDecision({ sending: true, draft: '草稿', loggedIn: true, provider: 'bilibili' })).toBe('ignore')
    expect(replySendDecision({ sending: true, draft: '草稿', loggedIn: false, provider: 'bilibili' })).toBe('ignore')
    expect(replySendDecision({ sending: false, draft: '   ', loggedIn: true, provider: 'bilibili' })).toBe('ignore')
    expect(replySendDecision({ sending: false, draft: '草稿', loggedIn: true, provider: 'netease' })).toBe('ignore')
  })
  it('preserves the login prompt and the signed-in send path', () => {
    expect(replySendDecision({ sending: false, draft: '草稿', loggedIn: false, provider: 'bilibili' })).toBe('login')
    expect(replySendDecision({ sending: false, draft: ' 草稿 ', loggedIn: true, provider: 'bilibili' })).toBe('send')
  })
})
