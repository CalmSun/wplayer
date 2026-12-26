import { describe, expect, it } from 'vitest'
import { sortableDropIndex } from './sortable'

describe('sortableDropIndex maps hovered row halves to final playlist order', () => {
  it('treats the upper half as before and the lower half as after when dragging downward', () => {
    expect(sortableDropIndex(0, 1, false)).toBeNull() // already immediately before row 1
    expect(sortableDropIndex(0, 1, true)).toBe(1)
    expect(sortableDropIndex(0, 2, false)).toBe(1) // between original rows 1 and 2
    expect(sortableDropIndex(0, 2, true)).toBe(2)
    expect(sortableDropIndex(1, 4, false)).toBe(3)
    expect(sortableDropIndex(1, 4, true)).toBe(4) // appending at the end is valid
  })
  it('treats the upper half as before and the lower half as after when dragging upward', () => {
    expect(sortableDropIndex(2, 0, false)).toBe(0)
    expect(sortableDropIndex(2, 0, true)).toBe(1)
    expect(sortableDropIndex(3, 1, false)).toBe(1)
    expect(sortableDropIndex(3, 1, true)).toBe(2)
    expect(sortableDropIndex(3, 2, false)).toBe(2)
    expect(sortableDropIndex(3, 2, true)).toBeNull() // already immediately after row 2
  })
  it('returns null for no-op drops on the source row or invalid coordinates', () => {
    for (const after of [false, true]) expect(sortableDropIndex(2, 2, after)).toBeNull()
    expect(sortableDropIndex(-1, 0, false)).toBeNull()
    expect(sortableDropIndex(0, -1, true)).toBeNull()
    expect(sortableDropIndex(0.5, 2, false)).toBeNull()
    expect(sortableDropIndex(0, 2.5, true)).toBeNull()
  })
})
