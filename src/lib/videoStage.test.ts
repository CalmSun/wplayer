import { describe, it, expect } from 'vitest'
import { measureStageRegion, nativeBoundsForStage, shouldHideNativeVideoForOverlay, isFloatingVideoPanel, VIDEO_FLOATING_PANEL_KEYS, defaultPlayerProgressLabel, defaultPlayerRemaining } from './videoStage'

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
  it('reports default player progress and remaining formats', () => {
    expect(defaultPlayerProgressLabel({ audioTotal: 12, videoTotal: 10, defaultAudioCount: 5, defaultVideoCount: 3 })).toBe('8/22')
    expect(defaultPlayerRemaining({ audioTotal: 12, videoTotal: 10, defaultAudioCount: 5, defaultVideoCount: 3 })).toBe(14)
    expect(defaultPlayerProgressLabel({ audioTotal: 12, videoTotal: 10, defaultAudioCount: 99, defaultVideoCount: 0 })).toBe('22/22')
  })
})
