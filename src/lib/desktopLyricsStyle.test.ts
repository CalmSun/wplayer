import { describe, expect, it } from 'vitest'
import { applyPaletteAccent, isPlaybackLyricsPayload, mergeDesktopLyricsStyle, type DesktopAccentState } from './desktopLyricsStyle'

const base = (): DesktopAccentState => ({ accent: '#3ef0c8', accentB: '#9d7bff', accentCustom: false, accentBCustom: false })

describe('desktop lyrics accent palette following', () => {
  it('follows the song palette while neither colour is customised and avoids redundant writes', () => {
    const start = base()
    const themed = applyPaletteAccent(start, 'hsl(231 55% 56%)', 'hsl(277 55% 60%)')
    expect(themed).not.toBe(start)
    expect(themed).toEqual({ accent: 'hsl(231 55% 56%)', accentB: 'hsl(277 55% 60%)', accentCustom: false, accentBCustom: false })
    expect(applyPaletteAccent(themed, 'hsl(231 55% 56%)', 'hsl(277 55% 60%)')).toBe(themed)
    expect(applyPaletteAccent(start, '  #ff0000  ', undefined)).toMatchObject({ accent: '#ff0000', accentB: '#9d7bff' })
    expect(applyPaletteAccent(start, null, '')).toEqual(start)
  })

  it('keeps custom accents across later palette broadcasts while untouched colours still update', () => {
    const customA: DesktopAccentState = { accent: '#ff0000', accentB: '#9d7bff', accentCustom: true, accentBCustom: false }
    const nextA = applyPaletteAccent(customA, 'hsl(231 55% 56%)', 'hsl(277 55% 60%)')
    expect(nextA).not.toBe(customA)
    expect(nextA.accent).toBe('#ff0000')
    expect(nextA.accentB).toBe('hsl(277 55% 60%)')
    expect(nextA.accentCustom).toBe(true)
    const both: DesktopAccentState = { accent: '#ff0000', accentB: '#00ff00', accentCustom: true, accentBCustom: true }
    expect(applyPaletteAccent(both, 'hsl(231 55% 56%)', 'hsl(277 55% 60%)')).toBe(both)
    const customBOnly = applyPaletteAccent({ ...base(), accentB: '#00ff00', accentBCustom: true }, 'hsl(231 55% 56%)', 'hsl(277 55% 60%)')
    expect(customBOnly.accent).toBe('hsl(231 55% 56%)')
    expect(customBOnly.accentB).toBe('#00ff00')
    // Legacy persisted styles have no flags and therefore still follow the palette.
    const legacy: DesktopAccentState = { accent: 'hsl(1 2% 3%)', accentB: 'hsl(4 5% 6%)' }
    expect(applyPaletteAccent(legacy, 'hsl(231 55% 56%)', 'hsl(277 55% 60%)')).toMatchObject({ accent: 'hsl(231 55% 56%)', accentB: 'hsl(277 55% 60%)' })
  })
  it('merges a live Settings style patch without accepting unknown keys or redundant writes', () => {
    const current = { ...base(), opacity: 1, accent: '#ff0000', accentCustom: true }
    const patched = mergeDesktopLyricsStyle(current, { accent: '#ff0000', accentCustom: true, opacity: 0.5, scale: 1.25, bg: 'glass', unknown: 'ignored' })
    expect(patched).not.toBe(current)
    expect(patched).toMatchObject({ accent: '#ff0000', accentCustom: true, opacity: 0.5, scale: 1.25, bg: 'glass' })
    expect('unknown' in patched).toBe(false)
    expect(mergeDesktopLyricsStyle(current, { accent: '#ff0000', accentCustom: true })).toBe(current)
    expect(mergeDesktopLyricsStyle(current, null)).toBe(current)
    expect(mergeDesktopLyricsStyle(current, ['accent'])).toBe(current)
  })
  it('distinguishes playback broadcasts from style-only Settings updates', () => {
    expect(isPlaybackLyricsPayload({ title: '', subtitle: '', lines: [], positionMs: 1000, playing: true })).toBe(true)
    expect(isPlaybackLyricsPayload({ accent: '#ff0000' })).toBe(true)
    expect(isPlaybackLyricsPayload({ style: { accent: '#ff0000', accentCustom: true } })).toBe(false)
    expect(isPlaybackLyricsPayload({})).toBe(false)
    expect(isPlaybackLyricsPayload(null)).toBe(false)
  })
  it('drops wrong-typed style fields and clamps numeric ranges instead of corrupting the lyrics window', () => {
    const current = { ...base(), opacity: 1, scale: 1, bg: 'transparent', bgColor: '#0a0e1e', translation: true, showNext: true, stroke: true, bold: true }
    const corrupt = mergeDesktopLyricsStyle(current, { opacity: 'oops', scale: null, accent: 123, accentB: false, bg: 'neon', bgColor: 7, translation: 'yes', showNext: 0, stroke: 'no', bold: null, accentCustom: 'yes', accentBCustom: 1 })
    expect(corrupt).toBe(current)
    const clamped = mergeDesktopLyricsStyle(current, { opacity: 9, scale: 0.1, accent: '  #00aa00 ', accentCustom: true, bg: 'glass', bgColor: ' #112233 ', bold: false })
    expect(clamped).toMatchObject({ opacity: 1, scale: 0.6, accent: '#00aa00', accentCustom: true, bg: 'glass', bgColor: '#112233', bold: false })
    expect(mergeDesktopLyricsStyle(current, { opacity: 0.01, scale: 9 })).toMatchObject({ opacity: 0.25, scale: 1.8 })
    expect(mergeDesktopLyricsStyle(current, { accent: '   ', bgColor: 42 })).toBe(current)
  })
})
