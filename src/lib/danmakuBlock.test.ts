import { describe, expect, it } from 'vitest'
import { DANMAKU_SUSPENDED_RULES_KEY, MAX_DANMAKU_BLOCK_RULES, countBlockedDanmaku, isDanmakuBlocked, parseDanmakuBlockRules, parseSuspendedDanmakuRules, readSuspendedDanmakuRules, removeDanmakuBlockRule, restoreDanmakuBlockRules, saveSuspendedDanmakuRules, suspendDanmakuBlockRules } from './danmakuBlock'
describe('danmaku keyword blocking', () => {
  it('parses separators, trims, dedupes case-insensitively and caps rules', () => {
    expect(parseDanmakuBlockRules(' 剧透 \n广告，前排;  Spoiler ')).toEqual(['剧透', '广告', '前排', 'Spoiler'])
    expect(parseDanmakuBlockRules(['a', 'A', ' ', 'b'])).toEqual(['a', 'b'])
    expect(parseDanmakuBlockRules(null)).toEqual([])
    expect(parseDanmakuBlockRules('x'.repeat(100))).toEqual(['x'.repeat(40)])
    expect(parseDanmakuBlockRules(Array.from({ length: 100 }, (_, i) => 'r' + i).join('\n')).length).toBe(MAX_DANMAKU_BLOCK_RULES)
  })
  it('supports one-click disable, restore and per-rule removal without losing the saved list', () => {
    const rules = ['剧透', '广告', 'Spoiler']
    const off = suspendDanmakuBlockRules(rules)
    expect(off.active).toEqual([])
    expect(off.suspended).toEqual(rules)
    expect(countBlockedDanmaku([{ text: '剧透警告' }, { text: 'SPOILER' }], off.active)).toBe(0)
    expect(restoreDanmakuBlockRules(off.suspended, [])).toEqual(rules)
    expect(restoreDanmakuBlockRules(off.suspended, ['新增', '剧透'])).toEqual(['剧透', '广告', 'Spoiler', '新增'])
    expect(removeDanmakuBlockRule(rules, 'spoiler')).toEqual(['剧透', '广告'])
    expect(removeDanmakuBlockRule(rules, '不存在')).toEqual(rules)
    expect(removeDanmakuBlockRule(rules, '')).toEqual(rules)
    expect(rules).toEqual(['剧透', '广告', 'Spoiler'])
  })
  it('persists suspended rules, sanitises corrupt data and removes the key when emptied', () => {
    const store = new Map<string, string>()
    const fake = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v) }, removeItem: (k: string) => { store.delete(k) } }
    expect(readSuspendedDanmakuRules(fake)).toEqual([])
    saveSuspendedDanmakuRules([' 剧透 ', '广告', 'spoiler', ''], fake)
    expect(JSON.parse(store.get(DANMAKU_SUSPENDED_RULES_KEY)!)).toEqual(['剧透', '广告', 'spoiler'])
    expect(readSuspendedDanmakuRules(fake)).toEqual(['剧透', '广告', 'spoiler'])
    saveSuspendedDanmakuRules([], fake)
    expect(store.has(DANMAKU_SUSPENDED_RULES_KEY)).toBe(false)
    expect(parseSuspendedDanmakuRules('{bad')).toEqual([])
    expect(parseSuspendedDanmakuRules({})).toEqual([])
    expect(parseSuspendedDanmakuRules('{"a":1}')).toEqual([])
    store.set(DANMAKU_SUSPENDED_RULES_KEY, '["ok","",123]')
    expect(readSuspendedDanmakuRules(fake)).toEqual(['ok'])
    expect(() => saveSuspendedDanmakuRules(['x'], { setItem: () => { throw new Error('quota') }, removeItem: () => {} })).not.toThrow()
  })
  it('matches substring rules case-insensitively and ignores empty rule lists', () => {
    expect(isDanmakuBlocked('前方高能，剧透警告', ['剧透', '广告'])).toBe(true)
    expect(isDanmakuBlocked('SPOILER alert', ['spoiler'])).toBe(true)
    expect(isDanmakuBlocked('正常弹幕', ['剧透', '广告'])).toBe(false)
    expect(isDanmakuBlocked('正常弹幕', [])).toBe(false)
    expect(isDanmakuBlocked('正常弹幕', undefined)).toBe(false)
    expect(isDanmakuBlocked('', ['x'])).toBe(false)
    expect(countBlockedDanmaku([{ text: '剧透1' }, { text: '正常' }, { text: '广告' }], ['剧透', '广告'])).toBe(2)
    expect(countBlockedDanmaku([{ text: 'x' }], [])).toBe(0)
  })
})

describe('danmaku rule parser defensive input', () => {
  it('ignores non-string array entries and whitespace-only rules without throwing', () => {
    expect(parseDanmakuBlockRules(['剧透', null as any, 123 as any, ' 广告 '])).toEqual(['剧透', '广告'])
    expect(parseDanmakuBlockRules(42 as any)).toEqual([])
    expect(isDanmakuBlocked('剧透警告', ['剧透'])).toBe(true)
    expect(isDanmakuBlocked('剧透警告', [null as any, ' 剧透 '])).toBe(true)
    expect(isDanmakuBlocked('正常弹幕', [null as any])).toBe(false)
    expect(removeDanmakuBlockRule([null as any, '剧透'], '剧透')).toEqual([])
    expect(removeDanmakuBlockRule(['剧透'], null as any)).toEqual(['剧透'])
  })
})
