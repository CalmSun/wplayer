/** App theme preference shared by the root document, title bar, command palette and Settings. */
export const THEME_STORAGE_KEY = 'wplayer.theme'
export type AppTheme = 'dark' | 'light'
export const DEFAULT_THEME: AppTheme = 'dark'

/** Accept only the two known themes (trimmed, case-insensitive); everything else falls back to dark. */
export function normalizeTheme(value: unknown): AppTheme {
  const text = typeof value === 'string' ? value.trim().toLowerCase() : ''
  return text === 'light' ? 'light' : text === 'dark' ? 'dark' : DEFAULT_THEME
}

/** Read the persisted theme, repairing stale/unknown storage so the toggle label, root dataset and store agree. */
export function loadThemePreference(storage?: Pick<Storage, 'getItem'> & Partial<Pick<Storage, 'setItem'>>): AppTheme {
  const store = storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined)
  let raw: string | null = null
  try { raw = store?.getItem(THEME_STORAGE_KEY) ?? null } catch { return DEFAULT_THEME }
  const theme = normalizeTheme(raw)
  if (raw !== null && raw !== theme) { try { store?.setItem?.(THEME_STORAGE_KEY, theme) } catch { /* ignore */ } }
  return theme
}

/** Next theme for a toggle, normalising any stale in-memory value first so one click always changes the picture. */
export function nextTheme(current: unknown): AppTheme { return normalizeTheme(current) === 'dark' ? 'light' : 'dark' }

/** Persist a normalised theme and return the value stored in memory. */
export function writeThemePreference(value: unknown, storage?: Pick<Storage, 'setItem'>): AppTheme {
  const next = normalizeTheme(value)
  try { (storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined))?.setItem(THEME_STORAGE_KEY, next) } catch { /* ignore */ }
  return next
}
