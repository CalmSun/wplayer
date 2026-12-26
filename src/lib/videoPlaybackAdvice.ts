/**
 * Turn native playback telemetry into one short, actionable hint for the video status line.
 * Pure and conservative: only speaks up when there is a real signal (decode/display drops or low fps);
 * never invents causes it cannot observe (network, CDN, display hardware).
 */
export interface PlaybackTelemetry { mpvActive: boolean; hwdec: string; displaySync: boolean; fps: number; dropped: number; voDropped: number; width: number; height: number; syncMode: string; decodeMode: string; /** Display refresh rate reported by mpv (Hz); 0/undefined when unknown. */ displayFps?: number }
export interface PlaybackAdvice { level: 'warn' | 'info'; short: string; detail: string }

function isSoftwareDecode(hwdec: string): boolean { const h = (hwdec || '').trim().toLowerCase(); return !h || h === 'no' || h === 'none' }

export function playbackAdvice(t: PlaybackTelemetry): PlaybackAdvice | null {
  if (!t || !t.mpvActive) return null
  if (!(t.width > 0) || !(t.fps > 0)) return null
  const dropped = Math.max(0, Math.round(t.dropped || 0))
  const vo = Math.max(0, Math.round(t.voDropped || 0))
  const fps = Math.round(t.fps * 100) / 100
  if (dropped > 0) {
    const uhd = t.width >= 3840 || t.height >= 2160
    const resHint = uhd ? '（当前为 4K 及以上分辨率，软解更容易出现 CPU 瓶颈）' : ''
    if (isSoftwareDecode(t.hwdec)) return { level: 'warn', short: '解码掉帧 ' + dropped + ' · 建议开启硬件解码', detail: '原生引擎报告解码丢帧 ' + dropped + '，当前为软件解码' + resHint + '。可在清晰度面板的硬件解码选项中选择 auto-safe 或 d3d11va（取决于设备支持），或降低清晰度档位。' }
    return { level: 'warn', short: '解码掉帧 ' + dropped + ' · 可切换硬解方式', detail: '原生引擎报告解码丢帧 ' + dropped + '，当前硬解为 ' + t.hwdec + resHint + '。可尝试在清晰度面板切换其他硬件解码方式（如 auto-safe / d3d11va / auto-copy），或降低清晰度档位。' }
  }
  if (vo > 0) {
    const hz = Number.isFinite(t.displayFps) ? Math.round(Number(t.displayFps) * 100) / 100 : 0
    if (hz > 0 && hz + 1 < fps) return { level: 'info', short: '片源 ' + fps + ' FPS 高于显示器约 ' + hz + ' Hz', detail: '原生引擎报告 ' + fps + ' FPS，显示刷新率约 ' + hz + ' Hz，并已有显示丢帧 ' + vo + '。在低于片源帧率的显示器上，部分帧无法逐帧呈现，这属于刷新率上限而非解码故障；可将系统显示刷新率调高、降低清晰度/帧率档位，或开启显示同步让帧步调更均匀。' }
    if (fps >= 50 && !t.displaySync) return { level: 'warn', short: '高帧率 ' + fps + ' FPS 未启用显示同步', detail: '原生引擎报告显示丢帧 ' + vo + '，当前 ' + fps + ' FPS 且显示同步未生效。可在清晰度面板将显示同步设为「显示同步重采样」；若显示器刷新率低于片源帧率，显示丢帧可能无法完全避免。' }
    if (t.displaySync) return { level: 'info', short: '显示端少量丢帧 ' + vo, detail: '原生引擎报告显示丢帧 ' + vo + '，显示同步已启用。切流、暂停恢复或窗口切换瞬间可能出现少量显示丢帧；若持续增长可尝试切换到「音频为主」或降低清晰度档位。' }
    return { level: 'warn', short: '显示丢帧 ' + vo + ' · 可尝试开启显示同步', detail: '原生引擎报告显示丢帧 ' + vo + ' 且显示同步未生效。可在清晰度面板将显示同步设为「显示同步重采样」，或检查显示器刷新率与片源帧率是否匹配。' }
  }
  if (fps < 24) return { level: 'info', short: '原生帧率 ' + fps + ' FPS 偏低', detail: '原生引擎当前报告 ' + fps + ' FPS。若片源本身是低帧率（如 15/24 fps 以下）这是正常现象；若画面同时卡顿，可在清晰度面板检查硬件解码与显示同步设置。' }
  // Selected decode mode asks for hardware decoding but the engine is actually decoding on the CPU.
  // Only a direct request can be called a mismatch: `auto` and `auto-safe` explicitly allow software
  // fallback, whereas `auto-copy` forces copy-back hardware decoding just like a named backend.
  const mode = (t.decodeMode || '').trim().toLowerCase()
  const directHardware = !!mode && mode !== 'no' && mode !== 'auto' && mode !== 'auto-safe'
  if (directHardware && isSoftwareDecode(t.hwdec)) return { level: 'info', short: '已选硬解但当前为软解', detail: '清晰度面板选择的解码方式为 ' + mode + '，但原生引擎当前实际使用软件解码（' + (t.hwdec || '未报告') + '）。该编码或分辨率可能不受所选后端支持；可尝试「自动（推荐）」、其他硬件解码方式或 copy-back，若仍回退到软解则只能降低分辨率档位或接受 CPU 解码。' }
  return null
}
