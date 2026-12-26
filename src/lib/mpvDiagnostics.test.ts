import { describe, expect, it } from 'vitest'
import { diagHeadline, summarizeDiagLines } from './mpvDiagnostics'
describe('mpv diagnostics summaries', () => {
  it('keeps decode/vo related lines only and caps to the newest entries', () => {
    const lines = [
      '[cplayer] Opening done',
      '[vd] Using hardware decoding (d3d11va).',
      '[vo/gpu-next] Ping: test',
      '[vd] Could not open codec: hardware decoder unavailable, falling back to software decoding',
      '[af] Audio filter',
      '[vo/gpu-next] Display sync enabled',
    ]
    const picked = summarizeDiagLines(lines)
    expect(picked.some((l) => l.includes('hardware decoding'))).toBe(true)
    expect(picked.some((l) => l.includes('falling back'))).toBe(true)
    expect(picked.some((l) => l.startsWith('[af]'))).toBe(false)
    expect(summarizeDiagLines(lines, 1).length).toBe(1)
    expect(summarizeDiagLines(lines, 1)[0]).toContain('Display sync')
  })
  it('builds a truthful headline for software, hardware and unknown states', () => {
    expect(diagHeadline({ hwdecCurrent: 'no', hwdec: 'auto-safe', videoW: 7680, videoH: 4320, fps: 29.97, displaySync: true })).toBe('CPU 软解 · 7680×4320 @ 29.97 FPS · 显示同步开启')
    expect(diagHeadline({ hwdecCurrent: 'd3d11va-copy', hwdec: 'auto-copy', videoW: 3840, videoH: 2160, fps: 60, displaySync: false })).toBe('d3d11va-copy · 3840×2160 @ 60 FPS · 显示同步关闭')
    expect(diagHeadline({ hwdecCurrent: '', hwdec: 'auto-safe', videoW: 0, videoH: 0, fps: 0, displaySync: false })).toBe('CPU 软解 · 未知分辨率 · 显示同步关闭')
  })
})

describe('decode diagnostics headline guards', () => {
  it('treats none as software decoding and ignores non-finite geometry or frame rate', () => {
    expect(diagHeadline({ hwdecCurrent: ' NONE ', hwdec: 'auto', videoW: 3840, videoH: 2160, fps: 60, displaySync: true })).toBe('CPU 软解 · 3840×2160 @ 60 FPS · 显示同步开启')
    expect(diagHeadline({ hwdecCurrent: 'd3d11va', hwdec: 'd3d11va', videoW: NaN, videoH: 1080, fps: Infinity, displaySync: false })).toBe('d3d11va · 未知分辨率 · 显示同步关闭')
  })
})

describe('diagnostic line summariser limits', () => {
  it('honours zero, fractional and non-numeric maxLines and ignores non-string rows', () => {
    const rows: any[] = ['hwdec: d3d11va', 'normal line', 'error: fallback', null, 42]
    expect(summarizeDiagLines(rows, 0)).toEqual([])
    expect(summarizeDiagLines(rows, 1)).toEqual(['error: fallback'])
    expect(summarizeDiagLines(rows, 1.9)).toEqual(['error: fallback'])
    expect(summarizeDiagLines(rows, NaN)).toHaveLength(2)
  })
})
