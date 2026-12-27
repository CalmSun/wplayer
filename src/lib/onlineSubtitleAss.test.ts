import { describe, expect, it } from 'vitest'
import { buildDanmakuAndCaptionsAss, buildOnlineSubtitleAss, assTime } from './danmaku'
describe('native ASS online subtitles', () => {
  it('writes bottom-centred timed captions as native ASS dialogue lines', () => {
    const ass = buildOnlineSubtitleAss([{ startMs: 0, endMs: 1200, text: '你好' }, { startMs: 1234, endMs: 3500, text: '世界' }], 16 / 9)
    expect(ass).toContain('ScriptType: v4.00+')
    expect(ass).toContain('Style: Caption,Microsoft YaHei UI')
    expect((ass.match(/^Dialogue:/gm) || []).length).toBe(2)
    expect(ass).toContain('Dialogue: 0,' + assTime(0) + ',' + assTime(1200) + ',Caption,,0,0,0,,你好')
    expect(ass).toContain('Dialogue: 0,' + assTime(1234) + ',' + assTime(3500) + ',Caption,,0,0,0,,世界')
  })
  it('keeps multiline captions readable, strips override braces and handles missing times safely', () => {
    const ass = buildOnlineSubtitleAss([{ startMs: -10, endMs: null, text: ' 第一行\N第二行 {ignored} ' }, { startMs: NaN as any, endMs: undefined, text: '   ' }, { startMs: 5000, endMs: 6000, text: 'line 3' }])
    expect((ass.match(/^Dialogue:/gm) || []).length).toBe(2)
    expect(ass).toContain('0,' + assTime(0) + ',' + assTime(3500) + ',Caption,,0,0,0,,')
    expect(ass).toMatch(/Dialogue: 0,0:00:00\.00,0:00:03\.50,Caption,,0,0,0,,第一行.*第二行 ignored/)
    expect(ass).toContain('Dialogue: 0,' + assTime(5000) + ',' + assTime(6000) + ',Caption,,0,0,0,,line 3')
  })
  it('returns an empty script when there are no valid caption rows and scales lower for 4:3 videos', () => {
    const empty = buildOnlineSubtitleAss([], 16 / 9)
    expect(empty).not.toContain('Dialogue:')
    expect(buildOnlineSubtitleAss([{ startMs: 100, text: '测试' }], 4 / 3)).toContain('PlayResX: 1440')
  })
  it('merges captions into the same generated ASS as danmaku so mpv has one selected subtitle track', () => {
    const dan = [{ timeMs: 1000, mode: 1, color: 0xffffff, fontSize: 25, text: '弹幕测试' }]
    const merged = buildDanmakuAndCaptionsAss(dan, { area: 0.5, opacity: 0.9, speed: 1, density: 1, blockScroll: false, blockTop: false, blockBottom: false, blockKeywords: [], scale: 1 }, [{ startMs: 1000, endMs: 4000, text: '在线字幕' }])
    expect(merged).toContain('Style: Caption,Microsoft YaHei UI')
    expect((merged.match(/^Style: /gm) || []).length).toBe(3)
    expect(merged).toContain('弹幕测试')
    expect(merged).toContain('在线字幕')
    expect((merged.match(/^Dialogue:/gm) || []).length).toBe(2)
    // Disabling danmaku still keeps chosen captions in the generated ASS.
    const capsOnly = buildDanmakuAndCaptionsAss([], { area: 0.5, opacity: 0.9, speed: 1, density: 1, blockScroll: false, blockTop: false, blockBottom: false, blockKeywords: [], scale: 1 }, [{ startMs: 1000, endMs: 4000, text: '仅有字幕' }])
    expect(capsOnly).toContain('仅有字幕'); expect((capsOnly.match(/^Dialogue:/gm) || []).length).toBe(1)
    expect(buildDanmakuAndCaptionsAss(dan, {}, [])).not.toContain('Style: Caption')
  })
  it('strips markup/override fragments and control characters from online captions', () => {
    const ass = buildOnlineSubtitleAss([{ startMs: 1000, endMs: 3000, text: ' 你好 {\\i1}<font color="red">世界</font> ' }, { startMs: 5000, endMs: 5000, text: '   ' }])
    expect(ass).toContain('你好 世界');
    expect(ass).not.toContain('\\i1');
    expect(ass).not.toContain('<font');
    const ds = ass.split('\n').filter((l) => l.startsWith('Dialogue:'))
    expect(ds.length).toBe(1)
  })

})