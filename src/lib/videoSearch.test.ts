import { describe, expect, it } from 'vitest'
import type { MediaItem } from '@/api'
import { mergeVideoResults } from './videoSearch'

const video = (id: string): MediaItem => ({ id: 'bili:' + id, source: 'bilibili', kind: 'video', title: id, subtitle: 'up', durationMs: 1000, badges: [] })

describe('Bilibili paged video search merging', () => {
  it('keeps page order and appends only unseen videos', () => {
    const first = [video('A'), video('B')]
    const result = mergeVideoResults(first, [video('B'), video('C'), video('D')])
    expect(result.map((item) => item.id)).toEqual(['bili:A', 'bili:B', 'bili:C', 'bili:D'])
    expect(first.map((item) => item.id)).toEqual(['bili:A', 'bili:B'])
  })
  it('does not mutate input pages and skips duplicate or missing IDs inside a page', () => {
    const existing = [video('A')]
    const incoming = [video(''), video('A'), video('E'), video('E')]
    const result = mergeVideoResults(existing, incoming)
    expect(result.map((item) => item.id)).toEqual(['bili:A', 'bili:E'])
    expect(incoming).toHaveLength(4)
    expect(mergeVideoResults([], [])).toEqual([])
  })
})

describe('video result merge edge cases', () => {
  it('skips padded or truncated ids and does not mutate inputs', () => {
    const existing: any[] = [{ id: 'bili:BV1', title: 'a' }, { id: '   ', title: 'blank' }]
    const incoming: any[] = [{ id: ' bili:BV1 ', title: 'dup' }, { id: 'bili:', title: 'trunc' }, { id: 'bili:BV2', title: 'b' }]
    const out = mergeVideoResults(existing, incoming)
    expect(out.map((x) => x.id)).toEqual(['bili:BV1', 'bili:BV2'])
    expect(existing).toHaveLength(2)
    expect(incoming).toHaveLength(3)
  })
})
