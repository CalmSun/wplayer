import { describe, expect, it } from 'vitest'
import { buildDanmakuHeatCurve, extractHighlights, HEAT_CURVE_BUCKETS, heatCurvePath, safeHighlightImageUrl, topHeatBuckets } from './videoHeat'
import type { BiliViewPoint } from '../api'
const pt = (kind: number, fromSec: number, toSec: number, content: string): BiliViewPoint => ({ kind, fromSec, toSec, content, imgUrl: '' })
const dm = (timeMs: number) => ({ timeMs })
describe('local high-energy danmaku curve', () => {
  it('returns null for unusable data instead of drawing a misleading flat line', () => {
    expect(buildDanmakuHeatCurve([], 100_000)).toBeNull()
    expect(buildDanmakuHeatCurve([dm(1000), dm(2000)], 0)).toBeNull()
    // One empty trajectory: 3 msgs packed in the first bucket, nothing anywhere else -> only 1 non-empty bucket, null.
    expect(buildDanmakuHeatCurve([dm(1000), dm(1100), dm(1200)], 100_000)).toBeNull() // all in one bucket: no meaningful shape
    expect(buildDanmakuHeatCurve([dm(-5), dm(100_001), dm(100_000)], 100_000)).toBeNull() // out of range ignored, one valid left
    expect(buildDanmakuHeatCurve([dm(NaN), dm(Infinity)], 100_000)).toBeNull()
    // 200 messages spread over 10,000 s: every bucket has only ~3 at peak, under 2% of the total; normalising that to 1.0 exaggerates noise.
    expect(buildDanmakuHeatCurve(Array.from({ length: 200 }, (_, i) => dm(25_000 + i * 50_000)), 10_000_000)).toBeNull()
  })
  it('buckets valid danmaku across the whole duration with a peak normalised to 1', () => {
    const msgs = [dm(0), dm(1_000), dm(2_000), dm(50_000), dm(51_000), dm(52_000), dm(53_000), dm(54_000), dm(99_999), dm(100_000), dm(-1)]
    const c = buildDanmakuHeatCurve(msgs, 100_000, 4)!
    expect(c.bucketCount).toBe(4)
    expect(c.points.map((p) => p.count)).toEqual([3, 0, 5, 1])
    expect(c.maxCount).toBe(5)
    expect(c.points.map((p) => p.y)).toEqual([0.6, 0, 1, 0.2])
    expect(c.points.map((p) => p.x)).toEqual([0, 1 / 3, 2 / 3, 1])
    expect(c.totalValid).toBe(9) // 100_000 is exactly the end (excluded), -1 ignored
    expect(c.bucketMs).toBe(25_000)
  })
  it('uses 72 buckets by default and clamps extreme bucket requests', () => {
    expect(HEAT_CURVE_BUCKETS).toBe(72)
    const c = buildDanmakuHeatCurve([dm(0), dm(50_000)], 100_000)!
    expect(c.points).toHaveLength(72)
    expect(c.points[0].count).toBe(1)
    expect(c.points[36].count).toBe(1)
    expect(buildDanmakuHeatCurve([dm(0), dm(50_000)], 100_000, 1)!.points).toHaveLength(2)
    expect(buildDanmakuHeatCurve([dm(0), dm(50_000)], 100_000, 9999)!.points).toHaveLength(240)
    expect(buildDanmakuHeatCurve([dm(0), dm(50_000)], 100_000, NaN)!.points).toHaveLength(72)
  })
  it('builds a closed SVG path and lists the strongest non-empty buckets chronologically', () => {
    expect(heatCurvePath(null)).toBe('')
    const c = buildDanmakuHeatCurve([dm(0), dm(1_000), dm(2_000), dm(50_000), dm(51_000), dm(52_000), dm(53_000), dm(54_000), dm(99_999)], 100_000, 4)!
    const p = heatCurvePath(c, 100, 20)
    expect(p.startsWith('M0 20 L')).toBe(true)
    expect(p.endsWith('L100 20 Z')).toBe(true)
    expect(p).toBe('M0 20 L0.00 8.00 L33.33 20.00 L66.67 0.00 L100.00 16.00 L100 20 Z')
    const top = topHeatBuckets(c, 2)
    expect(top.map((t) => [t.atMs, t.count])).toEqual([[0, 3], [50_000, 5]])
    expect(topHeatBuckets(null)).toEqual([])
  })
})
describe('server-curated highlights (view_points kind 1)', () => {
  it('keeps only type 1 rows, sorted, with valid ranges and never mixes in chapters', () => {
    const points = [pt(2, 0, 62, '章节A'), pt(1, 120, 135, '名场面'), pt(1, 10, 25, '开场高能'), pt(1, 10, 10, '零时长'), pt(1, -1, 4, '负数'), pt(1, 30, 40, '   '), pt(1, 400, 450, '超出时长')]
    expect(extractHighlights(points).map((h) => [h.fromSec, h.toSec, h.content])).toEqual([[10, 25, '开场高能'], [120, 135, '名场面'], [400, 450, '超出时长']])
    expect(extractHighlights(points, 130_000).map((h) => [h.fromSec, h.toSec, h.content])).toEqual([[10, 25, '开场高能'], [120, 130, '名场面']])
    expect(extractHighlights(points, 125_000).map((h) => h.content)).toEqual(['开场高能', '名场面'])
    expect(extractHighlights([])).toEqual([])
  })
})

describe('highlight thumbnail URL safety', () => {
  it('upgrades protocol-relative and http image URLs to https, rejects anything else', () => {
    expect(safeHighlightImageUrl('//i0.hdslb.com/bfs/archive/a.jpg')).toBe('https://i0.hdslb.com/bfs/archive/a.jpg')
    expect(safeHighlightImageUrl('http://i0.hdslb.com/a.jpg')).toBe('https://i0.hdslb.com/a.jpg')
    expect(safeHighlightImageUrl('  https://i0.hdslb.com/a.jpg  ')).toBe('https://i0.hdslb.com/a.jpg')
    expect(safeHighlightImageUrl('javascript:alert(1)')).toBe('')
    expect(safeHighlightImageUrl('data:image/png;base64,AAAA')).toBe('')
    expect(safeHighlightImageUrl('/relative/path.jpg')).toBe('')
    expect(safeHighlightImageUrl('')).toBe('')
    expect(safeHighlightImageUrl(undefined)).toBe('')
    expect(safeHighlightImageUrl('https://evil.example/a b.jpg')).toBe('')
  })
  it('extractHighlights carries the sanitised thumbnail without leaking it into chapter fields', () => {
    const p1: BiliViewPoint = { kind: 1, fromSec: 4, toSec: 9, content: ' 高能 ', imgUrl: '//i0.hdslb.com/x.jpg' }
    const p2: BiliViewPoint = { kind: 1, fromSec: 20, toSec: 30, content: '无图', imgUrl: 'javascript:bad()' }
    const rows = extractHighlights([p1, p2])
    expect(rows.map((r) => [r.fromSec, r.content, r.imgUrl])).toEqual([[4, '高能', 'https://i0.hdslb.com/x.jpg'], [20, '无图', '']])
  })
})

describe('highlight extraction non-finite guards', () => {
  it('drops highlights with non-finite times and ignores non-finite durations', () => {
    const pts: any[] = [
      { kind: 1, fromSec: 0, toSec: NaN, content: 'bad', imgUrl: '' },
      { kind: 1, fromSec: Infinity, toSec: 20, content: 'bad2', imgUrl: '' },
      { kind: 1, fromSec: 5, toSec: 15, content: 'ok', imgUrl: '' },
    ]
    expect(extractHighlights(pts, NaN).map((h) => h.content)).toEqual(['ok'])
    expect(extractHighlights(pts, 10000)[0].toSec).toBe(10)
  })
})
