import { describe, expect, it } from 'vitest'
import { BILI_AUTOPLAY_KEY, nextAutoPlayRecommendation, readBiliAutoPlay, writeBiliAutoPlay } from './biliAutoPlay'
const v = (id: string, extra: Record<string, unknown> = {}) => ({ id, title: id, source: 'bilibili', kind: 'video', ...extra })
describe('Bilibili recommendation autoplay', () => {
  it('defaults to on and persists the explicit toggle', () => {
    const m = new Map<string, string>(); const storage = { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, value: string) => { m.set(k, value) } }
    expect(readBiliAutoPlay(storage)).toBe(true)
    writeBiliAutoPlay(false, storage); expect(m.get(BILI_AUTOPLAY_KEY)).toBe('0'); expect(readBiliAutoPlay(storage)).toBe(false)
    writeBiliAutoPlay(true, storage); expect(m.get(BILI_AUTOPLAY_KEY)).toBe('1'); expect(readBiliAutoPlay(storage)).toBe(true)
    writeBiliAutoPlay(false, storage); expect(readBiliAutoPlay(storage)).toBe(false)
    expect(readBiliAutoPlay({ getItem: () => { throw new Error('denied') } })).toBe(true)
    writeBiliAutoPlay(true, { setItem: () => { throw new Error('denied') } })
  })
  it('prefers a related video then falls back to personalized recommendations, skipping the current video and duplicates', () => {
    const current = 'bili:BVcur'
    const related = [v('bili:BVcur'), v('bili:BVrel1'), v('bili:BVrel1')]
    const recs = [v('bili:BVrel1'), v('bili:BVrec1'), v('bili:BVrec2')]
    expect(nextAutoPlayRecommendation(current, related, recs, [{ id: current }])?.id).toBe('bili:BVrel1')
    expect(nextAutoPlayRecommendation('bili:BVrel1', [], recs, [{ id: current }])?.id).toBe('bili:BVrec1')
    expect(nextAutoPlayRecommendation('bili:BVrel1', [], recs, [{ id: current }, { id: 'bili:BVrec1', source: 'bilibili', kind: 'video' }])?.id).toBe('bili:BVrec2')
  })
  it('ignores malformed, non-Bilibili and non-video candidates and returns null when nothing new is available', () => {
    expect(nextAutoPlayRecommendation('bili:BVcur', [], [v('bili:BVcur')], [{ id: 'bili:BVcur' }])).toBeNull()
    expect(nextAutoPlayRecommendation('bili:BVcur', [{ id: '', source: 'bilibili' }, { id: 'ne:1', source: 'netease', kind: 'audio' }], [v('bili:BVok')])?.id).toBe('bili:BVok')
    expect(nextAutoPlayRecommendation(null, [], [])).toBeNull()
  })
})
