import { describe, expect, it } from 'vitest'
import { DEFAULT_NETEASE_QUALITY, NETEASE_QUALITY_OPTIONS, NETEASE_QUALITY_STORAGE_KEY, normalizeNeteaseQuality, readNeteaseQuality, writeNeteaseQuality } from './neteaseQuality'

describe('NetEase quality preference normalisation', () => {
  it('accepts only the five known ids and falls back to exhigh for invalid values', () => {
    expect(DEFAULT_NETEASE_QUALITY).toBe('exhigh')
    expect(NETEASE_QUALITY_OPTIONS.map((o) => o.v)).toEqual(['standard', 'higher', 'exhigh', 'lossless', 'hires'])
    expect(normalizeNeteaseQuality('lossless')).toBe('lossless')
    expect(normalizeNeteaseQuality('  HiRes ')).toBe('hires')
    expect(normalizeNeteaseQuality(' HIRES ')).toBe('hires')
    expect(normalizeNeteaseQuality('ultra')).toBe('exhigh')
    expect(normalizeNeteaseQuality('')).toBe('exhigh')
    expect(normalizeNeteaseQuality(null)).toBe('exhigh')
    expect(normalizeNeteaseQuality(42)).toBe('exhigh')
  })
  it('reads and writes the persisted key defensively', () => {
    expect(readNeteaseQuality({ getItem: (k) => k === NETEASE_QUALITY_STORAGE_KEY ? 'higher' : 'hires' })).toBe('higher')
    expect(readNeteaseQuality({ getItem: () => 'bogus' })).toBe('exhigh')
    expect(readNeteaseQuality({ getItem: () => null })).toBe('exhigh')
    expect(readNeteaseQuality({ getItem: () => { throw new Error('denied') } })).toBe('exhigh')
    const saved = new Map<string, string>()
    const storage = { setItem: (k: string, v: string) => { saved.set(k, v) } }
    expect(writeNeteaseQuality('lossless', storage)).toBe('lossless')
    expect(saved.get(NETEASE_QUALITY_STORAGE_KEY)).toBe('lossless')
    expect(writeNeteaseQuality('bogus', storage)).toBe('exhigh')
    expect(saved.get(NETEASE_QUALITY_STORAGE_KEY)).toBe('exhigh')
    expect(writeNeteaseQuality('hires', { setItem: () => { throw new Error('quota') } })).toBe('hires')
  })
})
