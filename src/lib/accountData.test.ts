import { describe, expect, it } from 'vitest'
import { AccountDataGate, accountChanged } from './accountData'
describe('NetEase account-scoped data gate', () => {
  it('accepts only the newest account request', () => {
    const gate = new AccountDataGate()
    const a = gate.begin(1001)
    expect(gate.isCurrent(a, 1001)).toBe(true)
    const b = gate.begin(1002)
    expect(gate.isCurrent(b, 1002)).toBe(true)
    expect(gate.isCurrent(a, 1002)).toBe(false)
    expect(gate.isCurrent(b, 1001)).toBe(false)
  })
  it('invalidates in-flight requests on logout and rejects uid 0', () => {
    const gate = new AccountDataGate()
    const a = gate.begin(1001)
    gate.invalidate()
    expect(gate.isCurrent(a, 1001)).toBe(false)
    const zero = gate.begin(0)
    expect(gate.isCurrent(zero, 0)).toBe(false)
  })
  it('detects account switches and logout transitions', () => {
    expect(accountChanged(1001, 1002)).toBe(true)
    expect(accountChanged(1001, 0)).toBe(true)
    expect(accountChanged(undefined, 1001)).toBe(true)
    expect(accountChanged(1001, 1001)).toBe(false)
    expect(accountChanged(0, undefined)).toBe(false)
  })
})

describe('account data gate numeric guards', () => {
  it('rejects non-integer or non-positive uids and generations', () => {
    const gate = new AccountDataGate()
    const token = gate.begin(42)
    expect(gate.isCurrent(token, 42)).toBe(true)
    expect(gate.isCurrent(token, 42.5)).toBe(false)
    expect(gate.isCurrent(token, NaN)).toBe(false)
    expect(gate.isCurrent({ generation: token.generation, uid: NaN }, 42)).toBe(false)
    const nanToken = gate.begin(NaN)
    expect(gate.isCurrent(nanToken, NaN)).toBe(false)
  })
})
