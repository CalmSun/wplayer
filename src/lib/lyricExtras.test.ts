import { describe, expect, it } from 'vitest'
import { lyricExtraToggleState, lyricExtrasAvailability } from './lyricExtras'

describe('lyric extra controls availability', () => {
  it('detects non-blank translation and romanization anywhere in the lyric lines', () => {
    expect(lyricExtrasAvailability([{ translation: null }, { translation: '中文译意', romanization: '' }])).toEqual({ translation: true, romanization: false })
    expect(lyricExtrasAvailability([{ translation: '   ', romanization: '\t' }, { romanization: 'la la' }])).toEqual({ translation: false, romanization: true })
    expect(lyricExtrasAvailability([{ translation: '译', romanization: 'rom' }])).toEqual({ translation: true, romanization: true })
  })
  it('treats missing lyrics, empty lists, blank fields and malformed lines as unavailable', () => {
    expect(lyricExtrasAvailability(null)).toEqual({ translation: false, romanization: false })
    expect(lyricExtrasAvailability(undefined)).toEqual({ translation: false, romanization: false })
    expect(lyricExtrasAvailability([])).toEqual({ translation: false, romanization: false })
    expect(lyricExtrasAvailability([{}])).toEqual({ translation: false, romanization: false })
    expect(lyricExtrasAvailability([null as unknown as object, 42 as unknown as object, { translation: ' ', romanization: '' }] as never)).toEqual({ translation: false, romanization: false })
  })
  it('never renders an unavailable toggle as pressed or active, even when the saved preference is on', () => {
    const hidden = lyricExtraToggleState('translation', true, false)
    expect(hidden).toMatchObject({ on: false, available: false }); expect(hidden.pressed).toBeUndefined()
    expect(hidden.title).toContain('暂无'); expect(hidden.title).toContain('翻译')
    const hiddenRoman = lyricExtraToggleState('romanization', true, false)
    expect(hiddenRoman.on).toBe(false); expect(hiddenRoman.title).toContain('罗马音'); expect(hiddenRoman.pressed).toBeUndefined()
  })
  it('reflects the persisted on/off preference only when matching lyric data is available', () => {
    expect(lyricExtraToggleState('translation', false, true)).toEqual({ on: false, available: true, pressed: false, title: '显示翻译歌词（当前歌曲可用）' })
    expect(lyricExtraToggleState('translation', true, true)).toEqual({ on: true, available: true, pressed: true, title: '隐藏翻译歌词（当前歌曲可用）' })
    expect(lyricExtraToggleState('romanization', false, true).title).toBe('显示罗马音歌词（当前歌曲可用）')
    expect(lyricExtraToggleState('romanization', true, true).title).toBe('隐藏罗马音歌词（当前歌曲可用）')
    const st = lyricExtraToggleState('translation', true, true); expect(st.pressed).toBe(true)
  })
})
