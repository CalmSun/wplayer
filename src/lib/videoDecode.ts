/** Hardware-decoding modes exposed to the mpv engine. `auto-copy` is the CPU/GPU compatibility choice:
 *  it keeps GPU-defeated codecs (e.g. 8K H.264) decodable by copying frames back to system memory. */
export type VideoDecodeMode = 'auto-safe' | 'auto' | 'auto-copy' | 'd3d11va' | 'd3d11va-copy' | 'nvdec' | 'nvdec-copy' | 'dxva2' | 'dxva2-copy' | 'no'

export interface VideoDecodeOption { value: VideoDecodeMode; label: string; hint: string }

export const VIDEO_DECODE_MODES: VideoDecodeOption[] = [
  { value: 'auto-safe', label: '自动（推荐）', hint: '由 mpv 自动选择安全的硬件解码后端，不可用时自动回退软解' },
  { value: 'auto', label: '硬件优先（自动尝试全部）', hint: '按 GPU 能力依次尝试所有硬件解码器（含 copy-back）' },
  { value: 'auto-copy', label: '硬件解码并回拷（兼容性最好）', hint: '强制使用 copy-back 硬解，可改善部分 8K/特殊编码的硬解兼容性，帧需回传到内存' },
  { value: 'd3d11va', label: 'D3D11VA（直出显存）', hint: '优先 D3D11VA 零拷贝硬解；不支持的编码会退回软解' },
  { value: 'd3d11va-copy', label: 'D3D11VA copy-back', hint: 'D3D11VA 硬解后回拷到系统内存，兼容滤镜/特殊分辨率' },
  { value: 'nvdec', label: 'NVDEC（NVIDIA 直出显存）', hint: '仅 NVIDIA 显卡可用；需驱动支持 NVDEC' },
  { value: 'nvdec-copy', label: 'NVDEC copy-back', hint: 'NVIDIA 解码后回拷到系统内存' },
  { value: 'dxva2', label: 'DXVA2（旧式 Windows 硬解）', hint: '较旧设备上的兼容硬解后端' },
  { value: 'dxva2-copy', label: 'DXVA2 copy-back', hint: 'DXVA2 解码后回拷到系统内存' },
  { value: 'no', label: '仅 CPU 软解', hint: '完全禁用硬件解码，适合硬解花屏或驱动异常时排查' },
]

export const VIDEO_DECODE_STORAGE_KEY = 'wplayer.videoHwdec'

/** Read a persisted decode mode; invalid/unknown values fall back to `auto-safe`. */
export function readVideoDecodeMode(storage?: Pick<Storage, 'getItem'>): VideoDecodeMode {
  try { const raw = (storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined))?.getItem(VIDEO_DECODE_STORAGE_KEY); return normalizeDecodeMode(raw) } catch { return 'auto-safe' }
}

export function videoDecodeLabel(mode: string | null | undefined): string {
  const text = typeof mode === 'string' ? mode.trim() : ''
  return VIDEO_DECODE_MODES.find((m) => m.value === text)?.label ?? text
}

/** Decode-quality badge text shown in the video stage status line. */
export function decodeBadgeText(hwdec: string): string {
  const mode = typeof hwdec === 'string' ? hwdec.trim() : ''
  if (!mode) return 'GPU 渲染'
  const lower = mode.toLowerCase()
  if (lower === 'no' || lower === 'none') return '软解（未启用硬解）'
  return '硬解 ' + mode
}

/** Normalize user input for saving; only exact known mode values are accepted. */
export function normalizeDecodeMode(value: string | null | undefined): VideoDecodeMode {
  const text = typeof value === 'string' ? value.trim() : ''
  return VIDEO_DECODE_MODES.some((m) => m.value === text) ? (text as VideoDecodeMode) : 'auto-safe'
}
