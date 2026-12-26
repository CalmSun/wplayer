import { describe, expect, it } from 'vitest'
import { chooseQualityCapChangeTarget, chooseQualityCapTarget, hasKnownQualityCapTarget, mayRequireQualityDowngrade, qualityCapFeedback } from './qualityCapTarget'

describe('quality-cap target when changing from either settings entry', () => {
  const menu = [{ qn: 80, label: '高清 1080P' }, { qn: 64, label: '高清 720P' }, { qn: 32, label: '清晰 480P' }, { qn: 16, label: '流畅 360P' }]
  it('requests the highest allowed served option when lowering cap below the active video tier', () => {
    expect(chooseQualityCapChangeTarget(menu, 64, 80)).toEqual({ qn: 64, label: '高清 720P' })
    expect(chooseQualityCapChangeTarget(menu, 32, 64)).toEqual({ qn: 32, label: '清晰 480P' })
    expect(chooseQualityCapChangeTarget([{ qn: 80, label: '1080P' }, { qn: 32, label: '480P' }], 64, 80)).toEqual({ qn: 32, label: '480P' })
  })
  it('falls back to finite cap for backend clamping if the menu is still probing or missing an allowed tier', () => {
    expect(chooseQualityCapChangeTarget([], 64, 80)).toEqual({ qn: 64, label: undefined })
    expect(chooseQualityCapChangeTarget([{ qn: 80, label: '1080P' }], 32, 80)).toEqual({ qn: 32, label: undefined })
  })
  it('distinguishes possible downgrade from proven target and from definitely future-only clearing/raising', () => {
    expect(mayRequireQualityDowngrade(64, 80)).toBe(true)
    expect(mayRequireQualityDowngrade(32, 64)).toBe(true)
    expect(mayRequireQualityDowngrade(64, 64)).toBe(false)
    expect(mayRequireQualityDowngrade(0, 80)).toBe(false)
    expect(mayRequireQualityDowngrade(80, 32)).toBe(false)
    expect(mayRequireQualityDowngrade(0, 0)).toBe(false)
    // The generic quality-cap chooser falls back to a finite cap; whether an exact target is known before probing requires an allowed served tier.
    expect(hasKnownQualityCapTarget([], 64, 80)).toBe(false)
    expect(hasKnownQualityCapTarget([{ qn: 80 }], 32, 80)).toBe(false)
    expect(hasKnownQualityCapTarget(menu, 64, 80)).toBe(true)
    expect(hasKnownQualityCapTarget(menu, 32, 80)).toBe(true)
    expect(hasKnownQualityCapTarget(menu, 0, 80)).toBe(false)
  })
  it('clearing the cap or raising it above the current tier never forces a restart of the current stream', () => {
    expect(chooseQualityCapChangeTarget(menu, 0, 64)).toBeNull()
    expect(chooseQualityCapChangeTarget(menu, 0, 80)).toBeNull()
    expect(chooseQualityCapChangeTarget(menu, 80, 32)).toBeNull()
    expect(chooseQualityCapChangeTarget(menu, 64, 64)).toBeNull()
    expect(chooseQualityCapChangeTarget(menu, 0, 80)).toBeNull()
  })
 describe('qualityCapFeedback matches store behaviour at both UI entries', () => {
  it('announces a switch only for a lowered cap that needs a downgrade, using known-target or probing wording', () => {
    expect(qualityCapFeedback({ previousCap: 0, nextCap: 64, currentQn: 80, targetKnown: true, savedLabel: '720P' })).toEqual({ text: '清晰度上限已设为 720P，正在切换到上限内的清晰度…', kind: 'success' })
    expect(qualityCapFeedback({ previousCap: 0, nextCap: 64, currentQn: 80, targetKnown: false, savedLabel: '720P' })).toEqual({ text: '清晰度上限已保存为 720P；正在按上限检查当前视频…', kind: 'info' })
  })
  it('does not promise an automatic upgrade when raising or clearing the cap', () => {
    expect(qualityCapFeedback({ previousCap: 64, nextCap: 80, currentQn: 64, targetKnown: false, savedLabel: '1080P' }).text).toBe('清晰度上限已保存为 1080P；当前档位不受影响，手动选档时生效')
    expect(qualityCapFeedback({ previousCap: 64, nextCap: 0, currentQn: 64, targetKnown: false, savedLabel: '' }).text).toContain('当前流不变')
    expect(qualityCapFeedback({ previousCap: 64, nextCap: 0, currentQn: 64, targetKnown: false, savedLabel: '' }).text).not.toContain('将自动选择接口实际送达的最高档')
  })
  it('keeps an unchanged permitted tier silent about switching when the cap equals or exceeds it', () => {
    expect(qualityCapFeedback({ previousCap: 80, nextCap: 80, currentQn: 32, targetKnown: false, savedLabel: '1080P' }).text).toContain('当前清晰度不变')
    expect(qualityCapFeedback({ previousCap: 32, nextCap: 64, currentQn: 32, targetKnown: false, savedLabel: '720P' }).text).toContain('当前档位不受影响')
  })
 })
})
