/** Geometry for the native libmpv surface. Video panels (quality/rate/danmaku settings/chapters/
 *  recommendations/favorites/online captions) float over the picture instead of shrinking it, so
 *  opening a control panel must never change the native video rectangle or its aspect ratio. */
export interface VideoRegion { x: number; y: number; w: number; h: number; topInset: number; bottomInset: number; stageLeft: number; stageTop: number; stageW: number; stageH: number }

/** Measure the full video stage rectangle. Kept independent from every popover so panel toggles leave
 *  the mpv bounds untouched and no redundant mpvSetBounds call is emitted. */
export function measureStageRegion(rect: { left: number; top: number; width: number; height: number }): VideoRegion | null {
  if (!rect || rect.width < 16 || rect.height < 16) return null
  return { x: rect.left, y: rect.top, w: Math.max(1, rect.width), h: Math.max(1, rect.height), topInset: 0, bottomInset: 0, stageLeft: rect.left, stageTop: rect.top, stageW: rect.width, stageH: rect.height }
}

/** Native mpv surface bounds in physical pixels for a stage rect. Always the whole stage: floating
 *  overlays are translucent and never carve a right-hand rail out of the picture. */
export function nativeBoundsForStage(rect: { left: number; top: number; width: number; height: number }, dpr: number) {
  const r = Math.max(1, dpr || 1)
  return { x: Math.round(rect.left * r), y: Math.round(rect.top * r), w: Math.round(Math.max(1, rect.width) * r), h: Math.round(Math.max(1, rect.height) * r) }
}

/** Panels that float above a video and must NOT hide the native surface or shrink its bounds. */
export const VIDEO_FLOATING_PANEL_KEYS = ['desc', 'fav', 'quality', 'dm', 'rate', 'chapters', 'heat', 'sub', 'coin'] as const
export type VideoFloatingPanelKey = typeof VIDEO_FLOATING_PANEL_KEYS[number]

export function isFloatingVideoPanel(key: string): key is VideoFloatingPanelKey { return (VIDEO_FLOATING_PANEL_KEYS as readonly string[]).includes(key) }

/** Only a modal drawer/menu that genuinely obscures the stage hides the native picture; floating rail
 *  panels stay live. Fullscreen comments remain a live side drawer. */
export function shouldHideNativeVideoForOverlay(input: { commentsOpen: boolean; commentsFullscreenRail: boolean; loginOpen: boolean; queueOpen: boolean; paletteOpen: boolean; eqOpen: boolean; pagesOpen: boolean }): boolean {
  return ((input.commentsOpen && !input.commentsFullscreenRail) || input.loginOpen || input.queueOpen || input.paletteOpen || input.eqOpen || input.pagesOpen)
}

/** Whether the WebView's fullscreen/backdrop styling must be transparent so the native mpv surface
 *  keeps showing through. Only the native video stage is transparent; DOM fallback stays opaque. */
export function nativeFullscreenBackdropTransparent(nativeVideoStage: boolean): boolean { return nativeVideoStage }

/** Human-readable progress for the default-player one-click flow. */
export function defaultPlayerProgressLabel(input: { audioTotal: number; videoTotal: number; defaultAudioCount: number; defaultVideoCount: number }): string {
  const total = Math.max(0, input.audioTotal + input.videoTotal)
  const done = Math.max(0, Math.min(total, input.defaultAudioCount + input.defaultVideoCount))
  return done + '/' + total
}

export function defaultPlayerRemaining(input: { audioTotal: number; videoTotal: number; defaultAudioCount: number; defaultVideoCount: number }): number {
  return Math.max(0, input.audioTotal + input.videoTotal - Math.max(0, input.defaultAudioCount) - Math.max(0, input.defaultVideoCount))
}
