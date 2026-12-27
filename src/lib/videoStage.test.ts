import { describe, it, expect } from 'vitest'
import { containRect, measureStageRegion, nativeBoundsForStage, shouldHideNativeVideoForOverlay, isFloatingVideoPanel, VIDEO_FLOATING_PANEL_KEYS, defaultPlayerProgressLabel, defaultPlayerRemaining } from './videoStage'

describe('video stage layout', () => {
  it('keeps the whole stage for native video no matter which floating panels are open', () => {
    const r = measureStageRegion({ left: 0, top: 0, width: 1481, height: 920 })
    expect(r).toMatchObject({ x: 0, y: 0, w: 1481, h: 920, stageW: 1481, stageH: 920 })
    expect(r!.w / r!.h).toBeCloseTo(1481 / 920, 5)
    // Every floating panel key must be recognized and must never hide the native surface on its own.
    for (const k of VIDEO_FLOATING_PANEL_KEYS) {
      expect(isFloatingVideoPanel(k)).toBe(true)
      expect(shouldHideNativeVideoForOverlay({ commentsOpen: false, commentsFullscreenRail: false, loginOpen: false, queueOpen: false, paletteOpen: false, eqOpen: false, pagesOpen: false })).toBe(false)
    }
    expect(isFloatingVideoPanel('comments')).toBe(false)
  })
  it('ignores degenerate stage rects and maps bounds to physical pixels', () => {
    expect(measureStageRegion({ left: 0, top: 0, width: 10, height: 10 })).toBeNull()
    expect(nativeBoundsForStage({ left: 10, top: 20, width: 1000, height: 500 }, 1.25)).toEqual({ x: 13, y: 25, w: 1250, h: 625 })
    expect(nativeBoundsForStage({ left: 0, top: 0, width: 1000, height: 500 }, 0)).toEqual({ x: 0, y: 0, w: 1000, h: 500 })
  })
  it('only hides native video for truly modal overlays, not fullscreen comments rail', () => {
    const base = { commentsOpen: false, commentsFullscreenRail: false, loginOpen: false, queueOpen: false, paletteOpen: false, eqOpen: false, pagesOpen: false }
    expect(shouldHideNativeVideoForOverlay(base)).toBe(false)
    expect(shouldHideNativeVideoForOverlay({ ...base, commentsOpen: true })).toBe(true)
    expect(shouldHideNativeVideoForOverlay({ ...base, commentsOpen: true, commentsFullscreenRail: true })).toBe(false)
    expect(shouldHideNativeVideoForOverlay({ ...base, loginOpen: true })).toBe(true)
    expect(shouldHideNativeVideoForOverlay({ ...base, queueOpen: true })).toBe(true)
    expect(shouldHideNativeVideoForOverlay({ ...base, paletteOpen: true })).toBe(true)
    expect(shouldHideNativeVideoForOverlay({ ...base, eqOpen: true })).toBe(true)
    expect(shouldHideNativeVideoForOverlay({ ...base, pagesOpen: true })).toBe(true)
  })
  it('fits the whole video inside the window at its original aspect ratio (contain, centered)', () => {
    const wide = containRect({ width: 1481, height: 920 }, { width: 1280, height: 720 })
    expect(wide.width / wide.height).toBeCloseTo(16 / 9, 6)
    expect(wide.width).toBeCloseTo(1481, 6)
    expect(wide.height).toBeCloseTo(1481 * 9 / 16, 6)
    expect(wide.left).toBeCloseTo(0, 6)
    expect(wide.top).toBeGreaterThan(0)
    expect(wide.top + wide.height).toBeLessThanOrEqual(920)
    const narrow = containRect({ width: 1481, height: 920 }, { width: 406, height: 720 })
    expect(narrow.width / narrow.height).toBeCloseTo(406 / 720, 6)
    expect(narrow.height).toBeCloseTo(920, 6)
    expect(narrow.left).toBeGreaterThan(0)
    expect(narrow.left + narrow.width).toBeLessThanOrEqual(1481)
    const square = containRect({ width: 800, height: 800 }, { width: 960, height: 720 })
    expect(square.width).toBeCloseTo(800, 6); expect(square.height).toBeCloseTo(600, 6); expect(square.top).toBeCloseTo(100, 6)
    expect(containRect({ width: 0, height: 0 }, { width: 0, height: 0 })).toEqual({ left: 0, top: 0, width: 0, height: 0 })
  })
  it('reports default player progress and remaining formats', () => {
    expect(defaultPlayerProgressLabel({ audioTotal: 12, videoTotal: 10, defaultAudioCount: 5, defaultVideoCount: 3 })).toBe('8/22')
    expect(defaultPlayerRemaining({ audioTotal: 12, videoTotal: 10, defaultAudioCount: 5, defaultVideoCount: 3 })).toBe(14)
    expect(defaultPlayerProgressLabel({ audioTotal: 12, videoTotal: 10, defaultAudioCount: 99, defaultVideoCount: 0 })).toBe('22/22')
  })
})
