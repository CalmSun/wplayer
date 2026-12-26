/** Availability and UI state for lyric translation / romanization toggles. Pure over store lyrics. */
export interface LyricExtraLine {
  translation?: string | null
  romanization?: string | null
}

export interface LyricExtrasAvailability {
  translation: boolean
  romanization: boolean
}

/** True only when at least one lyric line has non-whitespace translation/romanization content to show. */
export function lyricExtrasAvailability(lines: readonly LyricExtraLine[] | null | undefined): LyricExtrasAvailability {
  let translation = false
  let romanization = false
  for (const line of Array.isArray(lines) ? lines : []) {
    if (!line || typeof line !== 'object') continue
    if (!translation && typeof line.translation === 'string' && line.translation.trim().length > 0) translation = true
    if (!romanization && typeof line.romanization === 'string' && line.romanization.trim().length > 0) romanization = true
    if (translation && romanization) break
  }
  return { translation, romanization }
}

export interface LyricExtraToggleState {
  /** Whether this control should render as active/accented. An unavailable control never looks enabled. */
  on: boolean
  /** Whether the user can toggle it for the current lyrics. */
  available: boolean
  title: string
  /** Accessible pressed state for available controls; absent when disabled so no fake toggle is exposed. */
  pressed?: boolean
}

/** Compute button state without mutating the user's persisted preference: data arriving later can honour it. */
export function lyricExtraToggleState(kind: 'translation' | 'romanization', userEnabled: boolean, available: boolean): LyricExtraToggleState {
  const label = kind === 'translation' ? '翻译' : '罗马音'
  const on = available && userEnabled
  return {
    on,
    available,
    title: available ? (on ? `隐藏${label}歌词（当前歌曲可用）` : `显示${label}歌词（当前歌曲可用）`) : `当前歌曲暂无可显示的${label}歌词`,
    pressed: available ? on : undefined,
  }
}
