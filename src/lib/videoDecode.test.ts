import { describe, expect, it } from 'vitest'
import { VIDEO_DECODE_MODES, VIDEO_DECODE_STORAGE_KEY, decodeBadgeText, normalizeDecodeMode, readVideoDecodeMode, videoDecodeLabel } from './videoDecode'
describe('video decode mode preferences', () => {
  it('defaults to auto-safe and reads only known persisted modes', () => {
    const store = { getItem: (k: string) => k === VIDEO_DECODE_STORAGE_KEY ? 'auto-copy' : null }
    expect(readVideoDecodeMode(store)).toBe('auto-copy')
    expect(readVideoDecodeMode({ getItem: () => 'bogus' })).toBe('auto-safe')
    expect(readVideoDecodeMode({ getItem: () => null })).toBe('auto-safe')
    expect(normalizeDecodeMode('no')).toBe('no')
    expect(normalizeDecodeMode('garbage')).toBe('auto-safe')
  })
  it('offers hardware, copy-back, software and auto options with Chinese labels', () => {
    expect(VIDEO_DECODE_MODES.map((m) => m.value)).toEqual(expect.arrayContaining(['auto-safe', 'auto', 'auto-copy', 'd3d11va', 'nvdec-copy', 'no']))
    expect(videoDecodeLabel('auto-safe')).toBe('自动（推荐）')
    expect(videoDecodeLabel('auto-copy')).toBe('硬件解码并回拷（兼容性最好）')
    expect(videoDecodeLabel('d3d11va-copy')).toBe('D3D11VA copy-back')
  })
  it('renders decode badges truthfully for hardware, software and unknown states', () => {
    expect(decodeBadgeText('')).toBe('GPU 渲染')
    expect(decodeBadgeText('no')).toBe('软解（未启用硬解）')
    expect(decodeBadgeText('d3d11va')).toBe('硬解 d3d11va')
    expect(decodeBadgeText('d3d11va-copy')).toBe('硬解 d3d11va-copy')
  })
})

describe('decode preference normalization', () => {
  it('trims whitespace-padded persisted modes and tolerates non-string values', () => {
    expect(readVideoDecodeMode({ getItem: () => ' d3d11va ' })).toBe('d3d11va')
    expect(readVideoDecodeMode({ getItem: () => ' auto-copy\t' })).toBe('auto-copy')
    expect(normalizeDecodeMode('  no ')).toBe('no')
    expect(normalizeDecodeMode(undefined as any)).toBe('auto-safe')
    expect(videoDecodeLabel(' d3d11va ')).toBe('D3D11VA（直出显存）')
    expect(videoDecodeLabel('unknown')).toBe('unknown')
  })
})
