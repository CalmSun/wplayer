import { describe, expect, it } from 'vitest'
import { lyricJumpTarget } from './lyricJump'

describe('clicked lyric target within the actually playable audio', () => {
  it('allows a preview song lyric line inside its playable duration and returns the offset-adjusted position', () => {
    expect(lyricJumpTarget(12340, 0, 30000)).toEqual({ targetMs: 12340, allowed: true })
    expect(lyricJumpTarget(25820, 0, 30000)).toEqual({ targetMs: 25820, allowed: true })
    expect(lyricJumpTarget(30200, 500, 30000)).toEqual({ targetMs: 29700, allowed: true })
  })
  it('blocks full-song lyric lines outside a shorter playable preview instead of submitting a seek that ends it', () => {
    expect(lyricJumpTarget(31580, 0, 30000)).toEqual({ targetMs: 31580, allowed: false })
    expect(lyricJumpTarget(36980, 0, 30000)).toEqual({ targetMs: 36980, allowed: false })
    expect(lyricJumpTarget(30000, 0, 30000)).toEqual({ targetMs: 30000, allowed: false })
    expect(lyricJumpTarget(30500, 500, 30000)).toEqual({ targetMs: 30000, allowed: false })
  })
  it('keeps normal full-length and unknown-duration playback clickable', () => {
    expect(lyricJumpTarget(58830, 0, 270738)).toEqual({ targetMs: 58830, allowed: true })
    expect(lyricJumpTarget(270000, 0, 270738)).toEqual({ targetMs: 270000, allowed: true })
    expect(lyricJumpTarget(36980, 0, 0)).toEqual({ targetMs: 36980, allowed: true })
    expect(lyricJumpTarget(36980, 0, Number.NaN)).toEqual({ targetMs: 36980, allowed: true })
    expect(lyricJumpTarget(36980, 0, Number.POSITIVE_INFINITY)).toEqual({ targetMs: 36980, allowed: true })
  })
  it('keeps lyric offsets, negative targets and invalid line times safe and finite', () => {
    expect(lyricJumpTarget(500, 1500, 60000)).toEqual({ targetMs: 0, allowed: true })
    expect(lyricJumpTarget(10000, -500, 60000)).toEqual({ targetMs: 10500, allowed: true })
    expect(lyricJumpTarget(Number.NaN, 0, 60000)).toEqual({ targetMs: 0, allowed: true })
    expect(lyricJumpTarget(10000, Number.NaN, 60000)).toEqual({ targetMs: 10000, allowed: true })
    expect(lyricJumpTarget(10000, 0, -1)).toEqual({ targetMs: 10000, allowed: true })
    expect(lyricJumpTarget(10000, 0, 9999)).toEqual({ targetMs: 10000, allowed: false })
  })
})
