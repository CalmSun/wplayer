import { describe, expect, it } from 'vitest'
import { DanmakuRenderer, DEFAULT_DANMAKU_OPTIONS, normalizeDanmakuOptions, buildDanmakuAss, assTime, parseAssTime, assEscape, type DanmakuItem } from './danmaku'

const item = (timeMs: number, text: string, extra: Partial<DanmakuItem> = {}): DanmakuItem => ({ timeMs, mode: 1, color: 0xffffff, fontSize: 25, text, ...extra })

describe('danmaku ASS builder (libmpv / libass)', () => {
  it('writes colours in ASS BGR order with independent alpha overrides', () => {
    const ass = buildDanmakuAss([item(1000, 'red', { color: 0xff0000 }), item(1600, 'blue', { color: 0x0000ff })], { ...DEFAULT_DANMAKU_OPTIONS, opacity: 1 }, 16 / 9)
    // Pure red = BB=00, GG=00, RR=FF -> &H0000FF& in ASS; pure blue -> &HFF0000&.
    expect(ass).toContain('\\c&H0000FF&\\alpha&H00&}red')
    expect(ass).toContain('\\c&HFF0000&\\alpha&H00&}blue')
    expect(ass).not.toContain('&HFF0000&}red')
    // 50% opacity -> alpha byte 0x80 (ASS alpha 00 is opaque).
    const half = buildDanmakuAss([item(0, 'x')], { opacity: 0.5 })
    expect(half).toContain('\\alpha&H80&')
    expect(half).toMatch(/Style: Scroll,Microsoft YaHei UI,42,&H80FFFFFF/)
  })

  it('formats and parses ASS timestamps without rounding seconds to 60', () => {
    expect(assTime(0)).toBe('0:00:00.00')
    expect(assTime(1999)).toBe('0:00:02.00')
    expect(assTime(59999)).toBe('0:01:00.00')
    expect(assTime(3661099)).toBe('1:01:01.10')
    for (const ms of [0, 10, 995, 59995, 99999, 3600000, 3723456]) expect(parseAssTime(assTime(ms))).toBe(Math.round(ms / 10) * 10)
  })

  it('escapes override braces, backslashes and newlines in user text', () => {
    expect(assEscape('{\\pos(0,0)}hi\\Nline1\nline2')).toBe('＼pos(0,0)hi＼Nline1 line2')
    const ass = buildDanmakuAss([item(0, '{\\fs200}boom')])
    const ev = ass.split('\n').find((l) => l.startsWith('Dialogue:'))!
    expect(ev.endsWith('}＼fs200boom')).toBe(true)
  })

  it('respects block flags and animation modes; coordinates adapt to video aspect', () => {
    const list = [item(100, 'scroll'), item(500, 'bottom', { mode: 4 }), item(900, 'top', { mode: 5 }), item(1200, 'ignored-advanced', { mode: 7 }), item(1300, '   ')]
    const all = buildDanmakuAss(list)
    expect((all.match(/^Dialogue:/gm) || []).length).toBe(3)
    expect(all).not.toContain('ignored-advanced')
    const noScroll = buildDanmakuAss(list, { blockScroll: true })
    expect(noScroll).not.toContain('}scroll')
    expect(noScroll).toContain('}bottom'); expect(noScroll).toContain('}top')
    const none = buildDanmakuAss(list, { blockScroll: true, blockTop: true, blockBottom: true })
    expect((none.match(/^Dialogue:/gm) || []).length).toBe(0)
    const vertical = buildDanmakuAss([item(0, 'x')], {}, 9 / 16)
    expect(vertical).toContain('PlayResX: 608\nPlayResY: 1080')
    expect(buildDanmakuAss([], { opacity: 9, density: -3, speed: Number.NaN })).toContain('PlayResX: 1920')
  })

  it('produces identical output for identical input (safe to reload after quality switch)', () => {
    const list = [item(3000, '同屏 A'), item(3000, '同屏 B'), item(3000, '同屏 C')]
    const a = buildDanmakuAss(list, { density: 3 })
    const b = buildDanmakuAss([...list], { density: 3 })
    expect(a).toBe(b)
    // Same speed for all scrolling comments -> one shared slope xx in \\move(x1,y,x2,y): x2-x1 constant.
    const moves = [...a.matchAll(/\\move\((-?\d+),(\d+),(-?\d+),(\d+)\)/g)]
    expect(moves.length).toBe(3)
    expect(new Set(moves.map((m) => Number(m[3]) - Number(m[1]))).size).toBe(1)
    expect(normalizeDanmakuOptions({ opacity: 5, density: 0 }).opacity).toBe(1)
    expect(normalizeDanmakuOptions({ density: 0 }).density).toBe(4)
  })
})

describe('canvas danmaku fallback', () => {
  function fakeCanvas(w: number, h: number) {
    const calls: string[] = []
    const ctx: any = {
      font: '', fillStyle: '', strokeStyle: '', globalAlpha: 1, textBaseline: 'alphabetic', lineJoin: 'miter', lineWidth: 1,
      measureText: (t: string) => ({ width: t.length * 20 }),
      clearRect: () => calls.push('clear'), fillText: (t: string, x: number) => calls.push('fill:' + t + '@' + Math.round(x)), strokeText: () => {}, setTransform: () => {},
    }
    const canvas: any = {
      width: 0, height: 0, offsetParent: {}, clientWidth: w, clientHeight: h,
      getBoundingClientRect: () => ({ width: w, height: h }),
      getContext: () => ctx,
    }
    return { canvas, calls }
  }

  it('shows comments that are already in flight after a late async load or mid-flight seek', () => {
    const { canvas, calls } = fakeCanvas(800, 400)
    const r = new DanmakuRenderer(canvas as any)
    const clock = { currentTime: 0, paused: false, ended: false }
    r.setClock(clock)
    r.setOptions({ ...DEFAULT_DANMAKU_OPTIONS, speed: 1 })
    // Data arrives late: comments at 3s and 5s while playback is already at 9.5s (scroll lasts ~8.2s).
    r.setData([item(3000, 'late-old'), item(5000, 'late-inflight')])
    clock.currentTime = 9.5
    r.render(0)
    expect(calls.some((c) => c.startsWith('fill:late-inflight'))).toBe(true)
    // After a backwards seek to 4.0s, the comment at 3s must be reconstructed as well.
    calls.length = 0
    clock.currentTime = 4.0
    r.render(16)
    expect(calls.some((c) => c.startsWith('fill:late-old'))).toBe(true)
    // Seeking far back before any comment shows nothing but keeps working.
    calls.length = 0
    clock.currentTime = 0.5
    r.render(32)
    expect(calls.filter((c) => c.startsWith('fill:')).length).toBe(0)
  })

  it('keeps in-flight comments visible while paused and continues without duplicating them', () => {
    const { canvas, calls } = fakeCanvas(800, 400)
    const r = new DanmakuRenderer(canvas as any)
    const clock = { currentTime: 1.0, paused: true, ended: false }
    r.setClock(clock); r.setData([item(1000, 'pinned-here')]); r.render(0)
    // Paused on an in-flight comment: the canvas still paints it (a frozen picture keeps its danmaku).
    expect(calls.some((c) => c.startsWith('fill:pinned-here'))).toBe(true)
    // Resuming spawns nothing twice: the same comment text is painted once per frame.
    clock.paused = false
    calls.length = 0
    r.render(16)
    expect(calls.filter((c) => c.startsWith('fill:pinned-here')).length).toBe(1)
    // Explicit clear empties the canvas, and the next frame rebuilds the visible set from the clock.
    r.clear(); calls.length = 0; r.render(32)
    expect(calls.filter((c) => c.startsWith('fill:pinned-here')).length).toBe(1)
  })
  it('hides danmaku matching keyword block rules in both Canvas and ASS output', () => {
    const list = [item(1000, '前方高能剧透警告'), item(1200, '正常评论'), item(1400, 'Buy SPOILER now', { mode: 5 }), item(1600, 'bottom ad', { mode: 4 })]
    // ASS (libmpv/libass) path: matching scrolling and pinned comments are omitted, others remain.
    const ass = buildDanmakuAss(list, { ...DEFAULT_DANMAKU_OPTIONS, blockKeywords: ['剧透', 'spoiler', 'AD'] }, 16 / 9)
    expect((ass.match(/^Dialogue:/gm) || []).length).toBe(1)
    expect(ass).toContain('}正常评论')
    expect(ass).not.toContain('剧透警告'); expect(ass).not.toContain('SPOILER'); expect(ass).not.toContain('bottom ad')
    // Empty rules keep everything.
    expect((buildDanmakuAss(list, { ...DEFAULT_DANMAKU_OPTIONS, blockKeywords: [] }).match(/^Dialogue:/gm) || []).length).toBe(4)
    // Canvas fallback path: the renderer filters the same way.
    const calls: string[] = []
    const ctx: any = { font: '', fillStyle: '', strokeStyle: '', globalAlpha: 1, textBaseline: 'alphabetic', lineJoin: 'miter', lineWidth: 1, measureText: (t: string) => ({ width: t.length * 20 }), clearRect: () => calls.push('clear'), fillText: (t: string) => calls.push('fill:' + t), strokeText: () => {}, setTransform: () => {} }
    const canvas: any = { width: 0, height: 0, offsetParent: {}, clientWidth: 800, clientHeight: 400, getBoundingClientRect: () => ({ width: 800, height: 400 }), getContext: () => ctx }
    const r = new DanmakuRenderer(canvas)
    const clock = { currentTime: 1.05, paused: false, ended: false }
    r.setClock(clock); r.setOptions({ ...DEFAULT_DANMAKU_OPTIONS, blockKeywords: ['剧透', '广告'] }); r.setData(list); r.render(0); clock.currentTime = 1.16; r.render(16); clock.currentTime = 1.25; r.render(32)
    expect(calls.some((c) => c === 'fill:正常评论')).toBe(true)
    expect(calls.some((c) => c.includes('剧透警告'))).toBe(false)
    expect(calls.some((c) => c === 'fill:bottom ad')).toBe(false)
    // Changing rules live rebuilds the active set; clearing rules shows the previously blocked ones again.
    const advance = (r: any, t: number, n = 4) => { for (let i = 0; i < n; i++) { clock.currentTime = t + i * 0.05; r.render(40 + i * 16) } }
    calls.length = 0; r.setOptions({ ...DEFAULT_DANMAKU_OPTIONS, blockKeywords: ['正常评论'] }); r.setData(list); advance(r, 1.22)
    expect(calls.some((c) => c === 'fill:正常评论')).toBe(false)
    expect(calls.some((c) => c.includes('剧透警告'))).toBe(true)
    calls.length = 0; r.setOptions({ ...DEFAULT_DANMAKU_OPTIONS, blockKeywords: [] }); r.setData(list); advance(r, 1.22)
    expect(calls.some((c) => c === 'fill:正常评论')).toBe(true)
    expect(calls.some((c) => c.includes('剧透警告'))).toBe(true)
  })
})
