import { describe, expect, it } from 'vitest'
import { LatestSearchGate, remoteSearchNotice } from './searchSession'

describe('latest online search gate', () => {
  it('accepts only the newest keyword request', () => {
    const gate = new LatestSearchGate()
    const old = gate.begin('晴天')
    const next = gate.begin('孤勇者')
    expect(gate.isCurrent(next)).toBe(true)
    expect(gate.isCurrent(old)).toBe(false)
    // Even a repeat of the same keyword is a new request; the earlier response is stale.
    const repeat = gate.begin('孤勇者')
    expect(gate.isCurrent(repeat)).toBe(true)
    expect(gate.isCurrent(next)).toBe(false)
  })
  it('invalidates an in-flight request when input is cleared or the palette closes', () => {
    const gate = new LatestSearchGate()
    const token = gate.begin('晴天')
    gate.invalidate()
    expect(gate.isCurrent(token)).toBe(false)
    const reopened = gate.begin('孤勇者')
    expect(gate.isCurrent(reopened)).toBe(true)
    expect(gate.isCurrent(token)).toBe(false)
  })
})

describe('remote search notices', () => {
  it('distinguishes both failed, one provider failed and full success', () => {
    expect(remoteSearchNotice(true, true)).toBe('在线搜索暂时不可用，已显示本地结果')
    expect(remoteSearchNotice(true, false)).toContain('网易云音乐搜索失败')
    expect(remoteSearchNotice(false, true)).toContain('哔哩哔哩搜索失败')
    expect(remoteSearchNotice(true, false)).not.toBe(remoteSearchNotice(false, true))
    expect(remoteSearchNotice(false, false)).toBe('')
  })
})
