import { describe, expect, it } from 'vitest'
import { advertisedTierLabel, biliClarityHeadline, biliClarityReportLines, biliQualityTierLabel, buildBiliStreamDiag, formatBiliFrameRate, formatBiliResolution } from './biliStreamReport'
const advertised = [125, 120, 116, 80, 64, 32, 16]
const acceptDesc = ['真彩 HDR', '超清 4K', '高清 1080P60', '高清 1080P', '高清 720P', '清晰 480P', '流畅 360P']
const tier = (qn: number, width: number, height: number, bandwidth: number, frameRate = '30') => ({ qn, width, height, bandwidth, frameRate })
const anonServed = [tier(80, 1920, 1080, 4111160), tier(64, 1280, 720, 1712863), tier(32, 852, 480, 811648), tier(16, 640, 360, 234003)]
describe('Bilibili stream diagnostics', () => {
  it('labels canonical tiers and prefers server-provided descriptions', () => {
    expect(biliQualityTierLabel(127)).toBe('超高清 8K')
    expect(biliQualityTierLabel(120)).toBe('超清 4K')
    expect(biliQualityTierLabel(999)).toBe('Q999')
    expect(advertisedTierLabel(120, advertised, acceptDesc)).toBe('超清 4K')
    expect(advertisedTierLabel(120, [80], [])).toBe('超清 4K')
    expect(formatBiliFrameRate('30.000000')).toBe('30 FPS')
    expect(formatBiliFrameRate('')).toBe('')
    expect(formatBiliFrameRate('30000/1001')).toBe('29.97 FPS')
    expect(formatBiliFrameRate('60000/1001')).toBe('59.94 FPS')
    expect(formatBiliFrameRate('60/1')).toBe('60 FPS')
    expect(formatBiliFrameRate('0/0')).toBe('')
  })
  it('anonymous 1080P delivery: reports only delivered tiers and blames neither CPU nor the local cap', () => {
    const d = buildBiliStreamDiag({ requestedQn: 127, capQn: 0, advertised, acceptDesc, servedTiers: anonServed, played: null, playedQn: 80, loggedIn: false })
    expect(d.served.map((s) => s.qn)).toEqual([80, 64, 32, 16])
    expect(d.servedMaxQn).toBe(80)
    expect(d.higherAdvertised).toEqual([125, 120, 116])
    expect(d.servedComplete).toBe(true)
    expect(d.playedLabel).toBe('高清 1080P')
    expect(biliClarityHeadline(d)).toBe('本次送达最高：高清 1080P（1920×1080 @ 30 FPS） · 正在播放：高清 1080P（1920×1080 @ 30 FPS）')
    const text = biliClarityReportLines(d).join('\n')
    expect(text).toContain('接口标称：真彩 HDR / 4K / 1080P60 / 1080P / 720P / 480P / 360P')
    expect(text).toContain('本次实际送达 4 个 DASH 档位：1080P / 720P / 480P / 360P；最高 高清 1080P（1920×1080 @ 30 FPS）')
    expect(text).toContain('标称还有 真彩 HDR、超清 4K、高清 1080P60，但本次最高只送达 高清 1080P')
    expect(text).toContain('WPlayer 当前未登录 B 站')
    expect(text).toContain('4K/HDR/8K')
    expect(text).not.toContain('当前的清晰度上限')
    expect(text).not.toContain('已实际取到')
  })
  it('never claims login state when it is unknown, and admits an unknown logged-in session still lacks the tiers', () => {
    const base = { requestedQn: 127, capQn: 0, advertised, acceptDesc, servedTiers: anonServed, played: null, playedQn: 80 }
    const unknown = biliClarityReportLines(buildBiliStreamDiag({ ...base })).join('\n')
    expect(unknown).toContain('尚未确认当前 B 站登录状态')
    const denied = biliClarityReportLines(buildBiliStreamDiag({ ...base, loggedIn: true })).join('\n')
    expect(denied).toContain('已登录 B 站，但本次响应仍未包含这些档位')
    expect(denied).toContain('不会绕过付费或会员限制')
  })
  it('a 4K-and-above delivery is reported as really received, distinct from merely advertised', () => {
    const wide = [tier(127, 7680, 4320, 60_000_000, '30'), tier(120, 3840, 2160, 25_000_000, '60'), ...anonServed]
    // Automatic selection picks the highest delivered tier: 8K is present and is what plays.
    const d = buildBiliStreamDiag({ requestedQn: 127, capQn: 0, advertised: [127, 126, 125, 120, 116, 80, 64, 32, 16], acceptDesc: [], servedTiers: wide, played: null, playedQn: 127, loggedIn: true })
    expect(d.servedMaxQn).toBe(127)
    expect(d.higherAdvertised).toEqual([])
    expect(d.playedWidth).toBe(7680)
    expect(d.playedHeight).toBe(4320)
    expect(biliClarityHeadline(d)).toContain('正在播放：超高清 8K（7680×4320 @ 30 FPS）')
    const text = biliClarityReportLines(d).join('\n')
    expect(text).toContain('本次已实际取到 超高清 8K 档位的流（7680×4320 @ 30 FPS）')
    expect(text).not.toContain('仍未取到')
    expect(text).not.toContain('较低的档位')
    expect(text).not.toContain('不会绕过')
    // A real 4K60 stream handed to the engine keeps its own 3840×2160 @ 60 FPS geometry.
    const four = buildBiliStreamDiag({ requestedQn: 127, capQn: 0, advertised: [127, 120, 80], acceptDesc: [], servedTiers: wide, played: tier(120, 3840, 2160, 25_000_000, '60.000000'), playedQn: 120, loggedIn: true })
    expect(four.playedWidth).toBe(3840)
    expect(four.playedFrameRate).toBe('60 FPS')
    expect(biliClarityHeadline(four)).toContain('正在播放：超清 4K（3840×2160 @ 60 FPS）')
    const manual = biliClarityReportLines(four).join('\n')
    expect(manual).toContain('本次已实际取到 超高清 8K 档位的流')
    expect(manual).toContain('当前正在播放的是较低档位「超清 4K」')
  })
  it('same-tier served representative follows frame-rate-first playback priority', () => {
    const served = [tier(80, 1920, 1080, 9_000_000, '30'), tier(80, 1920, 1080, 4_000_000, '60'), tier(64, 1280, 720, 1_000_000, '30')]
    const d = buildBiliStreamDiag({ requestedQn: 127, capQn: 0, advertised, acceptDesc, servedTiers: served, played: null, playedQn: 80, loggedIn: false })
    const t80 = d.served.find((s) => s.qn === 80)
    expect(t80?.frameRate).toBe('60 FPS')
    expect(t80?.bandwidth).toBe(4_000_000)
    expect(biliClarityHeadline(d)).toContain('1920×1080 @ 60 FPS')
  })
  it('rational frame-rate strings are parsed and compared numerically, not truncated', () => {
    const served = [tier(80, 1920, 1080, 5_000_000, '59.5'), tier(80, 1920, 1080, 4_000_000, '60000/1001'), tier(80, 1920, 1080, 9_000_000, '30000/1001')]
    const d = buildBiliStreamDiag({ requestedQn: 127, capQn: 0, advertised, acceptDesc, servedTiers: served, played: null, playedQn: 80, loggedIn: false })
    expect(d.served[0].frameRate).toBe('59.94 FPS')
    expect(d.served[0].bandwidth).toBe(4_000_000)
  })
  it('active local ceiling is described as a possible limiter without blaming it when only 1080P arrived', () => {
    // With a 4K cap the app sends qn=120; only 1080P/720P/480P/360P arrive. The ceiling did not block any delivered tier.
    const d = buildBiliStreamDiag({ requestedQn: 120, capQn: 120, advertised, acceptDesc, servedTiers: anonServed, played: null, playedQn: 80, loggedIn: true })
    const text = biliClarityReportLines(d).join('\n')
    expect(text).toContain('WPlayer 当前设有清晰度上限「4K（120）」')
    expect(text).toContain('本次实际送达最高为 高清 1080P')
    expect(text).toContain('若账号本可取得更高档位')
    expect(text).not.toContain('被按设置跳过')
    expect(text).not.toContain('已实际取到 超清 4K')
  })
  it('a ceiling that removes already-delivered tiers is reported as the thing being skipped', () => {
    // 4K was really delivered; the ceiling is 1080P so the player opens 1080P instead of the delivered 4K.
    const wide = [tier(120, 3840, 2160, 25_000_000, '60'), ...anonServed]
    const d = buildBiliStreamDiag({ requestedQn: 80, capQn: 80, advertised: [120, 80, 64, 32, 16], acceptDesc: [], servedTiers: wide, played: null, playedQn: 80, loggedIn: true })
    expect(d.servedMaxQn).toBe(120)
    const text = biliClarityReportLines(d).join('\n')
    expect(text).toContain('WPlayer 当前的清晰度上限是「1080P（80）」')
    expect(text).toContain('按设置跳过')
    expect(text).toContain('超清 4K')
    expect(text).toContain('正在播放 高清 1080P')
    // A tier beyond the ceiling must not be advertised as a manual switch that bypasses the chosen cap.
    expect(text).not.toContain('可在清晰度列表中手动切换到更高档位')
  })
  it('manual lower tier at unlimited is reported as manual choice, not as a cap', () => {
    const d = buildBiliStreamDiag({ requestedQn: 32, capQn: 0, advertised, acceptDesc, servedTiers: anonServed, played: null, playedQn: 32, loggedIn: true })
    const text = biliClarityReportLines(d).join('\n')
    expect(text).not.toContain('上限')
    expect(text).toContain('当前正在播放的是较低档位「清晰 480P」')
  })
  it('manual lower-tier playback reports that a higher delivered tier is available in the same response', () => {
    const d = buildBiliStreamDiag({ requestedQn: 32, capQn: 0, advertised, acceptDesc, servedTiers: anonServed, played: tier(32, 852, 480, 811648), playedQn: 32 })
    const text = biliClarityReportLines(d).join('\n')
    expect(text).toContain('当前正在播放的是较低档位「清晰 480P」')
    expect(text).toContain('可在清晰度列表中手动切换到更高档位')
  })
  it('progressive-only response is not presented as a DASH tier measurement', () => {
    const d = buildBiliStreamDiag({ requestedQn: 127, capQn: 0, advertised: [64, 16], acceptDesc: ['高清 720P', '流畅 360P'], servedTiers: [], played: null, playedQn: 0, hasProgressive: true })
    expect(d.progressiveOnly).toBe(true)
    expect(d.playedLabel).toBe('渐进式 MP4')
    expect(biliClarityHeadline(d)).toBe('本次送达最高：渐进式 MP4（未返回 DASH 档位表） · 正在播放：渐进式 MP4')
    expect(biliClarityReportLines(d).join('\n')).toContain('无法据此判断是否送达更高档位')
  })
})

describe('clarity headline with frame-rate-only played stream', () => {
  it('keeps the played frame rate when the served geometry is missing', () => {
    const diag: any = {
      requestedQn: 116, capQn: 0, advertised: [116, 80], advertisedLabels: ['高清 1080P60', '高清 1080P'],
      served: [{ qn: 116, label: '高清 1080P60', width: 1920, height: 1080, bandwidth: 5_000_000, frameRate: '60 FPS' }],
      servedMaxQn: 116, higherAdvertised: [], servedComplete: true, playedQn: 116, playedLabel: '高清 1080P60',
      playedWidth: 0, playedHeight: 0, playedFrameRate: '60 FPS', playedCodecs: 'avc1', progressiveOnly: false, loggedIn: false,
    }
    expect(biliClarityHeadline(diag)).toContain('正在播放：高清 1080P60（60 FPS）')
  })
})

describe('stream report non-finite guards', () => {
  it('rejects non-finite geometry and normalises advertised quality ids', () => {
    expect(formatBiliResolution(NaN, 1080)).toBe('')
    expect(formatBiliResolution(1920.4, 1080.2)).toBe('1920×1080')
    const diag = buildBiliStreamDiag({
      requestedQn: 80, capQn: 0, advertised: [80, NaN, 80, 64], acceptDesc: ['1080P', '', '', '720P'],
      servedTiers: [{ qn: 80, width: 1920, height: 1080, bandwidth: 3_000_000, frameRate: '29.97' }],
      played: null,
    })
    expect(diag.advertised).toEqual([80, 64])
    // Raw desc index 3 ('720P') belongs to raw id 64; labels must stay aligned after dedupe/filtering.
    expect(diag.advertisedLabels).toEqual(['1080P', '720P'])
  })
})

describe('advertised description alignment', () => {
  it('keeps server labels aligned when advertised ids repeat or contain invalid rows', () => {
    const diag = buildBiliStreamDiag({
      requestedQn: 64, capQn: 0, advertised: [80, 80, NaN, 64], acceptDesc: ['高清 1080P', '', '', '高清 720P'],
      servedTiers: [{ qn: 80, width: 1920, height: 1080, bandwidth: 3_000_000, frameRate: '30' }, { qn: 64, width: 1280, height: 720, bandwidth: 1_000_000, frameRate: '30' }],
      played: null,
    })
    expect(diag.advertised).toEqual([80, 64])
    expect(diag.advertisedLabels).toEqual(['高清 1080P', '高清 720P'])
    expect(diag.served.find((s) => s.qn === 64)?.label).toBe('高清 720P')
  })
})
