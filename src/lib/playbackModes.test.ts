import { describe, expect, it } from 'vitest'
import { repeatControlState, shuffleControlState } from './playbackModes'

describe('music bar shuffle / repeat control state', () => {
  it('reports shuffle pressed state and clear on/off wording in the title and accessible name', () => {
    const off = shuffleControlState(false)
    const on = shuffleControlState(true)
    expect(off.pressed).toBe(false); expect(on.pressed).toBe(true)
    expect(off.title).toContain('已关闭'); expect(off.label).toBe('随机播放，已关闭')
    expect(on.title).toContain('已开启'); expect(on.label).toBe('随机播放，已开启')
    expect(off.title).not.toBe(on.title); expect(off.label).not.toBe(on.label)
  })

  it('names the real repeat mode instead of calling off looping, and marks only enabled modes pressed', () => {
    expect(repeatControlState('off')).toEqual({ pressed: false, title: '循环播放：已关闭（点击开启列表循环）', label: '播放循环，已关闭' })
    expect(repeatControlState('all')).toEqual({ pressed: true, title: '列表循环：已开启（点击切换为单曲循环）', label: '播放循环，列表循环' })
    expect(repeatControlState('one')).toEqual({ pressed: true, title: '单曲循环：已开启（点击关闭循环）', label: '播放循环，单曲循环' })
    expect(new Set([repeatControlState('off').title, repeatControlState('all').title, repeatControlState('one').title]).size).toBe(3)
  })
})
