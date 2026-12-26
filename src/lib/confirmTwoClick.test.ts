import { describe, expect, it } from 'vitest'
import { confirmCancel, confirmFirstClick, confirmOnTargetCount } from './confirmTwoClick'
describe('two-click confirmation state', () => {
  it('keeps state immutable and resets when the target list empties', () => {
    const idle = { pending: false }
    const armed = confirmFirstClick(idle)
    expect(armed).toEqual({ pending: true })
    expect(idle.pending).toBe(false)
    expect(confirmOnTargetCount(armed, 3)).toBe(armed)
    expect(confirmOnTargetCount(armed, 0)).toEqual({ pending: false })
    expect(confirmCancel(armed)).toEqual({ pending: false })
  })
})
