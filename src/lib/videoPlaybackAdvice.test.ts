import { describe, expect, it } from 'vitest'
import { playbackAdvice, type PlaybackTelemetry } from './videoPlaybackAdvice'
const base: PlaybackTelemetry = { mpvActive: true, hwdec: 'd3d11va', displaySync: true, fps: 29.97, dropped: 0, voDropped: 0, width: 1920, height: 1080, syncMode: 'display-resample', decodeMode: 'auto-safe' }
describe('video playback advice', () => {
  it('stays silent for healthy native playback and non-native or unready states', () => {
    expect(playbackAdvice(base)).toBeNull()
    expect(playbackAdvice({ ...base, mpvActive: false, dropped: 50, voDropped: 80 })).toBeNull()
    expect(playbackAdvice({ ...base, width: 0, fps: 0, dropped: 5 })).toBeNull()
    expect(playbackAdvice({ ...base, fps: 0 })).toBeNull()
  })
  it('recommends hardware decoding when software decode drops frames', () => {
    const a = playbackAdvice({ ...base, hwdec: '', dropped: 12 })
    expect(a?.level).toBe('warn')
    expect(a?.short).toContain('解码掉帧 12')
    expect(a?.short).toContain('硬件解码')
    expect(playbackAdvice({ ...base, hwdec: 'no', dropped: 3 })?.short).toContain('硬件解码')
    const b = playbackAdvice({ ...base, hwdec: 'd3d11va', dropped: 4, voDropped: 20 })
    expect(b?.level).toBe('warn')
    expect(b?.short).toContain('可切换硬解方式')
    expect(b?.detail).toContain('d3d11va')
  })
  it('explains display drops with fps and display-sync state', () => {
    const high = playbackAdvice({ ...base, fps: 59.94, displaySync: false, voDropped: 7 })
    expect(high?.level).toBe('warn')
    expect(high?.short).toContain('59.94 FPS 未启用显示同步')
    expect(high?.detail).toContain('显示同步重采样')
    const synced = playbackAdvice({ ...base, voDropped: 2 })
    expect(synced?.level).toBe('info')
    expect(synced?.short).toContain('显示端少量丢帧 2')
    const low = playbackAdvice({ ...base, fps: 30, displaySync: false, voDropped: 9 })
    expect(low?.level).toBe('warn')
    expect(low?.short).toContain('可尝试开启显示同步')
  })
  it('explains display drops when the display refresh rate is below the source frame rate', () => {
    // 60 fps source on an approximately 50 Hz display with display drops: refresh-rate ceiling, not a decoder fault.
    const low = playbackAdvice({ ...base, fps: 60, displaySync: true, voDropped: 5, displayFps: 50 })
    expect(low?.level).toBe('info')
    expect(low?.short).toBe('片源 60 FPS 高于显示器约 50 Hz')
    expect(low?.detail).toContain('而非解码故障')
    expect(low?.detail).toContain('这属于刷新率上限')
    // 59.94 fps on a 60 Hz display is not treated as exceeding the panel.
    const fine = playbackAdvice({ ...base, fps: 59.94, displaySync: true, voDropped: 1, displayFps: 60 })
    expect(fine?.level).toBe('info')
    expect(fine?.short).toBe('显示端少量丢帧 1')
    // Equal nominal rates stay in the generic info branch (1 Hz tolerance absorbs fractional rounding).
    const exact = playbackAdvice({ ...base, fps: 59.94, displaySync: true, voDropped: 1, displayFps: 59.94 })
    expect(exact?.short).toBe('显示端少量丢帧 1')
    // 120 fps on a 60 Hz panel is reported as a refresh-rate ceiling rather than a missing display-sync warning.
    const high = playbackAdvice({ ...base, fps: 120, displaySync: false, voDropped: 3, displayFps: 59.94 })
    expect(high?.level).toBe('info')
    expect(high?.short).toContain('120 FPS')
    expect(high?.short).toContain('59.94 Hz')
    // Unknown display refresh keeps previous behavior.
    expect(playbackAdvice({ ...base, fps: 60, displaySync: false, voDropped: 3, displayFps: 0 })?.short).toContain('未启用显示同步')
    expect(playbackAdvice({ ...base, fps: 60, displaySync: false, voDropped: 3 })?.short).toContain('未启用显示同步')
    // Healthy 60 fps on 60 Hz stays silent.
    expect(playbackAdvice({ ...base, fps: 60, displaySync: true, voDropped: 0, displayFps: 60 })).toBeNull()
  })
  it('notes a direct hardware request that actually fell back to software decoding', () => {
    const fb = playbackAdvice({ ...base, hwdec: 'no', decodeMode: 'd3d11va' })
    expect(fb?.level).toBe('info')
    expect(fb?.short).toBe('已选硬解但当前为软解')
    expect(fb?.detail).toContain('d3d11va')
    expect(fb?.detail).toContain('自动（推荐）')
    // auto-copy forces copy-back hardware decoding, so a CPU fallback is also a mismatch worth reporting.
    const copy = playbackAdvice({ ...base, hwdec: 'no', decodeMode: 'auto-copy' })
    expect(copy?.level).toBe('info')
    expect(copy?.short).toBe('已选硬解但当前为软解')
    expect(copy?.detail).toContain('auto-copy')
    expect(playbackAdvice({ ...base, hwdec: 'd3d11va-copy', decodeMode: 'auto-copy' })).toBeNull()
    expect(playbackAdvice({ ...base, hwdec: 'no', decodeMode: 'no' })).toBeNull()
    expect(playbackAdvice({ ...base, hwdec: 'no', decodeMode: 'auto-safe' })).toBeNull()
    expect(playbackAdvice({ ...base, hwdec: 'no', decodeMode: 'auto' })).toBeNull()
    expect(playbackAdvice({ ...base, hwdec: 'd3d11va', decodeMode: 'd3d11va' })).toBeNull()
    // Decode drops still take precedence over the fallback notice.
    expect(playbackAdvice({ ...base, hwdec: 'no', decodeMode: 'd3d11va', dropped: 2 })?.short).toContain('解码掉帧 2')
  })
  it('mentions low reported fps without asserting the cause', () => {
    const a = playbackAdvice({ ...base, fps: 15.5 })
    expect(a?.level).toBe('info')
    expect(a?.short).toContain('15.5 FPS')
    expect(a?.detail).toContain('若片源本身是低帧率')
    expect(a?.detail).toContain('若画面同时卡顿')
  })
})

describe('high-resolution decode advice', () => {
  it('mentions the 4K CPU bottleneck only for 4K+ software decode drops', () => {
    const base = { mpvActive: true, hwdec: 'no', displaySync: false, fps: 29.97, dropped: 12, voDropped: 0, syncMode: '', decodeMode: 'auto' }
    expect(playbackAdvice({ ...base, width: 3840, height: 2160 })?.detail).toContain('4K 及以上分辨率')
    expect(playbackAdvice({ ...base, width: 1920, height: 1080 })?.detail).not.toContain('4K 及以上分辨率')
    expect(playbackAdvice({ ...base, hwdec: 'd3d11va', width: 3840, height: 2160 })?.detail).toContain('4K 及以上分辨率')
  })
})
