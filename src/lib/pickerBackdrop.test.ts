import { describe, expect, it } from 'vitest'
import { PICKER_BACKDROP_GRACE_MS, backdropDismissAllowed, isOpeningRepeatedClick } from './pickerBackdrop'

describe('playlist picker backdrop grace period', () => {
  it('ignores the second press of a double-click that opened the picker', () => {
    const openedAt = 1200
    expect(backdropDismissAllowed(openedAt, openedAt)).toBe(false)
    expect(backdropDismissAllowed(openedAt, openedAt + 1)).toBe(false)
    expect(backdropDismissAllowed(openedAt, openedAt + PICKER_BACKDROP_GRACE_MS - 0.01)).toBe(false)
  })
  it('restores outside-click dismissal once the grace period has elapsed', () => {
    expect(backdropDismissAllowed(1200, 1200 + PICKER_BACKDROP_GRACE_MS)).toBe(true)
    expect(backdropDismissAllowed(1200, 1701)).toBe(true)
  })
  it('identifies only repeated clicks from an opening gesture inside the grace period', () => {
    const openedAt = 1200
    expect(isOpeningRepeatedClick(2, openedAt, openedAt + 90)).toBe(true)
    expect(isOpeningRepeatedClick(3, openedAt, openedAt + 499.99)).toBe(true)
    expect(isOpeningRepeatedClick(1, openedAt, openedAt + 90)).toBe(false)
    expect(isOpeningRepeatedClick(0, openedAt, openedAt + 90)).toBe(false)
    expect(isOpeningRepeatedClick(2, openedAt, openedAt + PICKER_BACKDROP_GRACE_MS)).toBe(false)
    expect(isOpeningRepeatedClick(2, Number.NaN, openedAt + 90)).toBe(false)
    expect(isOpeningRepeatedClick(2, openedAt, Number.NaN)).toBe(false)
  })
  it('does not treat invalid or backwards timestamps as an immediate dismissal', () => {
    expect(backdropDismissAllowed(Number.NaN, 2000)).toBe(false)
    expect(backdropDismissAllowed(1200, Number.NaN)).toBe(false)
    expect(backdropDismissAllowed(1200, 1199)).toBe(false)
  })
})
