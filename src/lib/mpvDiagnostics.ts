export interface MpvDiagInfo { lines: string[]; hwdec: string; videoSync: string; hwdecCurrent: string; vo: string; displaySync: boolean; videoW: number; videoH: number; fps: number; decoderDrops: number; voDrops: number; active: boolean }

const RELEVANT = /\b(hwdec|vd|vt|vo|gpu|vaapi|d3d11va|nvdec|dxva2|cuda|could not|failed|fallback|error|warning|display-sync|video-sync|videotoolbox|d3d11|decoding|hardware|hwdec-current|not supported)\b/i

/** Pick the diagnostic lines a user cares about (decode backend selection, GPU/VO warnings, failures) from recent mpv logs. */
export function summarizeDiagLines(lines: string[], maxLines = 40): string[] {
  const limit = Number.isFinite(Number(maxLines)) ? Math.max(0, Math.trunc(Number(maxLines))) : 40
  if (limit === 0) return []
  const picked = (Array.isArray(lines) ? lines : []).filter((l): l is string => typeof l === 'string' && RELEVANT.test(l))
  // Return the newest lines (mpv appends at the end) while keeping at most `maxLines`.
  return picked.slice(Math.max(0, picked.length - limit))
}

/** Human summary of the active decode path, e.g. “d3d11va-copy · 3840×2160 @ 60 FPS · 显示同步开启”. */
export function diagHeadline(d: Pick<MpvDiagInfo, 'hwdecCurrent' | 'hwdec' | 'videoW' | 'videoH' | 'fps' | 'displaySync'>): string {
  const rawBackend = typeof d.hwdecCurrent === 'string' ? d.hwdecCurrent.trim() : ''
  const backend = !rawBackend || rawBackend === 'no' || rawBackend.toLowerCase() === 'none' ? 'CPU 软解' : rawBackend
  const w = Number(d.videoW), h = Number(d.videoH)
  const res = Number.isFinite(w) && Number.isFinite(h) && w > 0 && h > 0 ? `${Math.round(w)}×${Math.round(h)}` : '未知分辨率'
  const rate = Number(d.fps)
  const fps = Number.isFinite(rate) && rate > 0 ? ` @ ${Math.round(rate * 100) / 100} FPS` : ''
  return `${backend} · ${res}${fps} · ${d.displaySync ? '显示同步开启' : '显示同步关闭'}`
}
