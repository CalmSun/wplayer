/** State shared by the desktop-lyrics window and Settings for song-palette accent following. */
export interface DesktopAccentState { accent: string; accentB: string; accentCustom?: boolean; accentBCustom?: boolean }

/**
 * Apply a song's palette colours only to accents the user has not customised.
 * Custom colours win over every later palette broadcast; untouched colours keep following the song.
 * Returns the same object when nothing changes so deep watchers do not persist redundant writes.
 */
export function applyPaletteAccent<T extends DesktopAccentState>(style: T, accent?: unknown, accentB?: unknown): T {
  let next = style
  const a = typeof accent === 'string' ? accent.trim() : ''
  if (a && !style.accentCustom && next.accent !== a) next = { ...next, accent: a }
  const b = typeof accentB === 'string' ? accentB.trim() : ''
  if (b && !style.accentBCustom && next.accentB !== b) next = { ...next, accentB: b }
  return next
}

/** Style fields accepted from persisted storage or a live Settings save. Unknown keys are ignored. */
export const DESKTOP_LYRICS_STYLE_KEYS = ['opacity', 'scale', 'translation', 'accent', 'accentB', 'accentCustom', 'accentBCustom', 'bg', 'bgColor', 'showNext', 'stroke', 'bold'] as const

/** Validate and normalise one style field; undefined means the stored value is unusable and the current/default value stays. */
function sanitizeStyleValue(key: typeof DESKTOP_LYRICS_STYLE_KEYS[number], value: unknown): unknown {
  switch (key) {
    case 'opacity': return typeof value === 'number' && Number.isFinite(value) ? Math.min(1, Math.max(0.25, value)) : undefined
    case 'scale': return typeof value === 'number' && Number.isFinite(value) ? Math.min(1.8, Math.max(0.6, value)) : undefined
    case 'translation': case 'showNext': case 'stroke': case 'bold': case 'accentCustom': case 'accentBCustom': return typeof value === 'boolean' ? value : undefined
    case 'accent': case 'accentB': case 'bgColor': {
      if (typeof value !== 'string') return undefined
      const text = value.trim()
      return text && text.length <= 64 ? text : undefined
    }
    case 'bg': return value === 'transparent' || value === 'glass' || value === 'solid' ? value : undefined
  }
}

/** Merge a known style patch into the current style; returns the same object when nothing changes or the patch is invalid. */
export function mergeDesktopLyricsStyle<T extends DesktopAccentState>(current: T, patch: unknown): T {
  if (!patch || typeof patch !== 'object' || Array.isArray(patch)) return current
  const source = patch as Record<string, unknown>
  let next = current
  for (const key of DESKTOP_LYRICS_STYLE_KEYS) {
    const value = sanitizeStyleValue(key, source[key])
    if (value === undefined) continue
    if ((next as unknown as Record<string, unknown>)[key] !== value) next = { ...next, [key]: value } as T
  }
  return next
}

/** True for playback broadcasts from the player; a Settings style-only message carries no playback clock to apply. */
export function isPlaybackLyricsPayload(payload: unknown): boolean {
  if (!payload || typeof payload !== 'object') return false
  const d = payload as Record<string, unknown>
  return typeof d.title === 'string' || typeof d.subtitle === 'string' || Array.isArray(d.lines) || typeof d.positionMs === 'number' || typeof d.playing === 'boolean' || typeof d.accent === 'string' || typeof d.accentB === 'string'
}
