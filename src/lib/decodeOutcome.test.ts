import { describe, expect, it } from 'vitest'
import { actualDecodeMatches, decodeModeOutcomeToast, settleDecodeOutcome } from './decodeOutcome'

describe('decoder preference reports the observed outcome', () => {
  it('uses success only when the selected hardware preference has a real hardware backend', () => {
    expect(decodeModeOutcomeToast('D3D11VA（直出显存）', 'd3d11va', true, { immediate: true })).toEqual({ kind: 'success', text: '解码偏好已立即生效：实际使用硬解 d3d11va（已选「D3D11VA（直出显存）」）' })
    expect(decodeModeOutcomeToast('DXVA2（旧式 Windows 硬解）', 'dxva2', true, { immediate: true })?.kind).toBe('success')
    expect(decodeModeOutcomeToast('D3D11VA copy-back', 'd3d11va-copy', true, { immediate: true })?.text).toContain('d3d11va-copy')
  })
  it('distinguishes a forbidden NVDEC outcome from truthfully enabled hardware without hiding the CPU fallback', () => {
    const failed = decodeModeOutcomeToast('NVDEC（NVIDIA 直出显存）', 'no', true, { immediate: true })
    expect(failed).not.toBeNull()
    if (!failed) throw new Error('expected fallback notice')
    expect(failed.kind).toBe('info')
    expect(failed?.text).toContain('已保存解码偏好')
    expect(failed?.text).toContain('未启用硬解')
    expect(failed?.text).toContain('软解（CPU 解码）')
    expect(failed?.text).not.toContain('立即生效')
    expect(failed?.text).toContain('NVDEC（NVIDIA 直出显存）')
  })
  it('handles CPU-only choice and inactive/unknown readback without inventing a backend', () => {
    expect(decodeModeOutcomeToast('仅 CPU 软解', 'no', true, { immediate: true, requestedMode: 'no' })).toEqual({ kind: 'success', text: '解码已切换为仅 CPU 软解；当前未启用硬件解码' })
    expect(decodeModeOutcomeToast('D3D11VA（直出显存）', 'dxva2', true, { immediate: true, requestedMode: 'd3d11va' })?.kind).toBe('info')
    expect(decodeModeOutcomeToast('D3D11VA（直出显存）', 'dxva2', true, { immediate: true, requestedMode: 'd3d11va' })?.text).toContain('未采用所选后端')
    expect(decodeModeOutcomeToast('D3D11VA copy-back', 'd3d11va', true, { immediate: true, requestedMode: 'd3d11va-copy' })?.kind).toBe('success')
    expect(decodeModeOutcomeToast('D3D11VA（直出显存）', '', true, { immediate: true })?.kind).toBe('info')
    expect(decodeModeOutcomeToast('D3D11VA（直出显存）', '', true, { immediate: true })?.text).not.toContain('立即生效')
    const saved = decodeModeOutcomeToast('DXVA2（旧式 Windows 硬解）', 'dxva2', false)
    expect(saved?.kind).toBe('success')
    expect(saved?.text).toContain('打开视频时生效')
  })
})

describe('explicit backend matching', () => {
  it('does not count a different or still-loading backend as the requested explicit backend', () => {
    expect(actualDecodeMatches('nvdec','no')).toBe(false)
    expect(actualDecodeMatches('nvdec','d3d11va')).toBe(false)
    expect(actualDecodeMatches('dxva2','dxva2')).toBe(true)
    expect(actualDecodeMatches('auto-safe','dxva2')).toBe(true)
    expect(actualDecodeMatches('auto','')).toBe(false)
    // mpv may expose the runtime hardware family rather than a requested copy-back suffix.
    expect(actualDecodeMatches('d3d11va-copy','d3d11va')).toBe(true)
    expect(actualDecodeMatches('dxva2-copy','dxva2')).toBe(true)
    expect(actualDecodeMatches('nvdec-copy','d3d11va')).toBe(false)
    expect(actualDecodeMatches('auto-copy','d3d11va')).toBe(true)
    expect(actualDecodeMatches('d3d11va-copy','no')).toBe(false)
  })
})

describe('bounded native decode outcome sampling', () => {
  it('stops as soon as hardware becomes active and returns the real backend', async () => {
    let reads=0; const waited=[] as number[]
    const result=await settleDecodeOutcome(()=>true, async()=>{reads++; return {hwdec:reads<3?'no':'dxva2'}}, async(ms)=>{waited.push(ms)}, [80,150,220])
    expect(result).toEqual({actualHwdec:'dxva2',active:true})
    expect(reads).toBe(3)
    expect(waited).toEqual([80,150,220])
  })
  it('reports software after exhausting a bounded fallback budget, without an unbounded retry or invented backend', async () => {
    let reads=0; const result=await settleDecodeOutcome(()=>true,async()=>{reads++;return {hwdec:'no'}},async()=>{}, [1,2,1,3])
    expect(reads).toBe(4)
    expect(result).toEqual({actualHwdec:'no',active:true})
  })
  it('swallows a transient readback error and keeps sampling, returning empty when no backend is ever reported', async () => {
    let reads=0
    const result=await settleDecodeOutcome(()=>true,async()=>{reads++;if(reads===1)throw new Error('busy');return {hwdec:''}},async()=>{}, [1,2])
    expect(reads).toBe(2)
    expect(result).toEqual({actualHwdec:'',active:true})
  })
  it('does not read or emit a result after playback has become inactive or changed while awaiting', async () => {
    let active=false; let reads=0
    const closed=await settleDecodeOutcome(()=>active,async()=>{reads++;return {hwdec:'no'}},async()=>{}, [0])
    expect(closed).toEqual({actualHwdec:'',active:false}); expect(reads).toBe(0)
    active=true; let waiting=true
    const switched=await settleDecodeOutcome(()=>active,async()=>{reads++;return {hwdec:'dxva2'}},async()=>{waiting=false;active=false}, [1])
    expect(waiting).toBe(false); expect(reads).toBe(0); expect(switched).toEqual({actualHwdec:'',active:false})
  })
})
