import { describe, expect, it } from 'vitest'
import { DEFAULT_THEME, THEME_STORAGE_KEY, loadThemePreference, nextTheme, normalizeTheme, writeThemePreference } from './theme'

describe('theme preference normalisation', () => {
  it('accepts only dark and light, trimming case and falling back to dark', () => {
    expect(DEFAULT_THEME).toBe('dark')
    expect(normalizeTheme('light')).toBe('light')
    expect(normalizeTheme('  LIGHT ')).toBe('light')
    expect(normalizeTheme('Dark')).toBe('dark')
    expect(normalizeTheme('bogus')).toBe('dark')
    expect(normalizeTheme('')).toBe('dark')
    expect(normalizeTheme(null)).toBe('dark')
    expect(normalizeTheme(42)).toBe('dark')
    expect(nextTheme('dark')).toBe('light')
    expect(nextTheme('light')).toBe('dark')
    expect(nextTheme('bogus')).toBe('light')
    expect(nextTheme(' Light ')).toBe('dark')
  })
  it('loads defensively, repairs invalid persisted values and writes normalised toggles', () => {
    const saved = new Map<string, string>([[THEME_STORAGE_KEY, 'bogus']])
    const storage = { getItem: (k: string) => saved.get(k) ?? null, setItem: (k: string, v: string) => { saved.set(k, v) } }
    expect(loadThemePreference(storage)).toBe('dark')
    expect(saved.get(THEME_STORAGE_KEY)).toBe('dark')
    saved.set(THEME_STORAGE_KEY, '  Light ')
    expect(loadThemePreference(storage)).toBe('light')
    expect(saved.get(THEME_STORAGE_KEY)).toBe('light')
    saved.delete(THEME_STORAGE_KEY)
    expect(loadThemePreference(storage)).toBe('dark')
    expect(saved.has(THEME_STORAGE_KEY)).toBe(false)
    expect(loadThemePreference({ getItem: () => { throw new Error('denied') } })).toBe('dark')
    expect(writeThemePreference('bogus', storage)).toBe('dark')
    expect(saved.get(THEME_STORAGE_KEY)).toBe('dark')
    expect(writeThemePreference('light', { setItem: () => { throw new Error('quota') } })).toBe('light')
  })
})
