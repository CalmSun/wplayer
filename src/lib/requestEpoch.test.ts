import { describe, expect, it } from 'vitest'
import { RequestEpoch } from './requestEpoch'
describe('RequestEpoch', () => {
  it('accepts only the latest request token', () => {
    const epoch = new RequestEpoch()
    const a = epoch.next(); const b = epoch.next()
    expect(epoch.isCurrent(b)).toBe(true)
    expect(epoch.isCurrent(a)).toBe(false)
  })
  it('invalidates outstanding tokens on bump', () => {
    const epoch = new RequestEpoch()
    const a = epoch.next()
    epoch.bump()
    expect(epoch.isCurrent(a)).toBe(false)
  })
})
