/** Truthful feedback for a saved decoder preference; separate configuration from the selected runtime backend. */
export type DecodeToastKind = 'info' | 'success' | 'error'
export interface DecodeToast { text: string; kind: DecodeToastKind }
export const isSoftwareHwdec = (hwdec: string): boolean => { const s = typeof hwdec === 'string' ? hwdec.trim().toLowerCase() : ''; return s === 'no' || s === 'none' }
/** Runtime hwdec-current can name the hardware family (for example d3d11va) for a requested copy-back mode. Compare families, never exact spelling alone. */
export function actualDecodeMatches(requestedMode: string, actualHwdec: string): boolean {
  const actual = typeof actualHwdec === 'string' ? actualHwdec.trim().toLowerCase() : ''
  const mode = typeof requestedMode === 'string' ? requestedMode.trim().toLowerCase() : ''
  if (!actual) return false
  if (mode === 'no') return isSoftwareHwdec(actual)
  if (isSoftwareHwdec(actual)) return false
  if (mode === 'auto' || mode === 'auto-safe' || mode === 'auto-copy') return true
  // A copy-back selection is hardware decoding too; mpv may report the family name without the suffix.
  const family = mode.replace(/-copy$/, '')
  return actual === mode || actual === family || (actual.endsWith('-copy') && actual.replace(/-copy$/, '') === family)
}
export function decodeModeOutcomeToast(requestedLabel: string, actualHwdec: string, active: boolean, options: { immediate?: boolean; requestedMode?: string } = {}): DecodeToast | null {
  const actual = typeof actualHwdec === 'string' ? actualHwdec.trim() : ''
  const label = typeof requestedLabel === 'string' && requestedLabel.trim() ? requestedLabel.trim() : '所选解码方式'
  const mode = typeof options.requestedMode === 'string' ? options.requestedMode.trim().toLowerCase() : ''
  if (!active) return { kind: 'success', text: `已保存解码偏好「${label}」；打开视频时生效` }
  if (!actual) return { kind: 'info', text: `已保存解码偏好「${label}」；暂无法确认实际解码器，请以视频状态栏为准` }
  const software = isSoftwareHwdec(actual)
  if (mode === 'no' && software) return { kind: 'success', text: '解码已切换为仅 CPU 软解；当前未启用硬件解码' }
  if (mode === 'no' && !software) return { kind: 'info', text: `已保存解码偏好「${label}」；当前实际仍使用硬解 ${actual}` }
  if (software) return { kind: 'info', text: `已保存解码偏好「${label}」；实际未启用硬解，当前为软解（CPU 解码）` }
  if (mode && !actualDecodeMatches(mode, actual)) return { kind: 'info', text: `已保存解码偏好「${label}」；实际使用硬解 ${actual}，未采用所选后端` }
  return { kind: 'success', text: `解码偏好已${options.immediate ? '立即' : '切换'}生效：实际使用硬解 ${actual}（已选「${label}」）` }
}
/** Bounded readback; polling stops as soon as the requested runtime backend is observed. */
export async function settleDecodeOutcome(mpvActive: () => boolean, read: () => Promise<{ hwdec: string }>, wait: (ms: number) => Promise<void>, delays: readonly number[] = [80, 150, 220, 320, 400, 500, 650], matches: (actual: string) => boolean = actualDecodeMatchesAuto): Promise<{ actualHwdec: string; active: boolean }> {
  if (!mpvActive()) return { actualHwdec: '', active: false }
  let state = { hwdec: '' }
  for (const ms of delays) {
    await wait(ms)
    if (!mpvActive()) return { actualHwdec: '', active: false }
    try { state = await read() } catch { state = { hwdec: '' } }
    if (!mpvActive()) return { actualHwdec: '', active: false }
    const actual = typeof state?.hwdec === 'string' ? state.hwdec.trim() : ''
    if (matches(actual)) return { actualHwdec: actual, active: true }
  }
  return { actualHwdec: typeof state?.hwdec === 'string' ? state.hwdec.trim() : '', active: true }
}
const actualDecodeMatchesAuto = (actual: string): boolean => actualDecodeMatches('auto', actual)
