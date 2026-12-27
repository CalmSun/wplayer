import { describe, expect, it } from 'vitest'
import { downloadLabel, formatBytes, shouldOfferUpdate, updateAssetLabel, updatePublishedText, updateSourceLabel, updateStatusDetail, updateStatusTitle } from './updater'
import type { UpdateDownloadStatus, UpdateInfo } from '@/api'
const base: UpdateInfo = { current: '0.1.8', latest: '0.2.0', hasUpdate: true, url: 'https://github.com/CalmSun/wplayer/releases/tag/v0.2.0', assetUrl: 'https://github.com/CalmSun/wplayer/releases/download/v0.2.0/WPlayer_0.2.0_x64-setup.exe', assetName: 'WPlayer_0.2.0_x64-setup.exe', assetSize: 16200000, notes: '更新说明', source: 'atom' }
describe('updater helpers', () => {
  it('formats bytes across units', () => {
    expect(formatBytes(0)).toBe(''); expect(formatBytes(512)).toBe('512 B'); expect(formatBytes(1536)).toBe('1.5 KB'); expect(formatBytes(16200000)).toBe('15.4 MB');
  })
  it('describes available, latest and error states truthfully', () => {
    expect(updateStatusTitle(base, false)).toBe('发现新版本 v0.2.0')
    expect(updateStatusTitle({ ...base, hasUpdate: false }, false)).toBe('已是最新版本 v0.2.0')
    expect(updateStatusTitle({ ...base, latest: '', error: '检查更新失败：timeout' }, false)).toBe('检查更新失败：timeout')
    expect(updateStatusTitle(null, true)).toBe('正在检查更新…')
    expect(updateStatusDetail({ ...base, hasUpdate: false, source: 'api' }, false)).toContain('最新版本')
    expect(updateStatusDetail({ ...base, cached: true }, false)).toContain('缓存')
  })
  it('labels source, asset and published time without inventing missing data', () => {
    expect(updateSourceLabel(base)).toBe('GitHub Releases Atom 回退')
    expect(updateSourceLabel({ ...base, source: 'api' })).toBe('GitHub API')
    expect(updateSourceLabel({ ...base, source: 'page' })).toBe('GitHub Releases 页面回退')
    expect(updateAssetLabel(base)).toBe('WPlayer_0.2.0_x64-setup.exe · 15.4 MB')
    expect(updatePublishedText({ ...base, publishedAt: 'not-a-date' })).toBe('')
    expect(updatePublishedText({ ...base, publishedAt: '2026-12-26T11:33:30Z' })).not.toBe('')
  })
  it('offers update only when a release is newer and has a download URL', () => {
    expect(shouldOfferUpdate(base)).toBe(true)
    expect(shouldOfferUpdate({ ...base, assetUrl: undefined })).toBe(false)
    expect(shouldOfferUpdate({ ...base, hasUpdate: false })).toBe(false)
    expect(shouldOfferUpdate(null)).toBe(false)
  })
  it('renders download progress, done, cancelled and error states', () => {
    const d: UpdateDownloadStatus = { active: true, done: false, cancelled: false, downloaded: 8000000, total: 16200000, percent: 49.4, fileName: 'WPlayer_0.2.0_x64-setup.exe' }
    expect(downloadLabel(d)).toContain('正在下载 49%'); expect(downloadLabel(d)).toContain('7.6 MB / 15.4 MB'); expect(downloadLabel({ ...d, downloaded: 0 })).toBe('正在连接更新服务器…')
    expect(downloadLabel({ ...d, active: false, done: true })).toContain('下载完成'); expect(downloadLabel({ ...d, active: false, cancelled: true })).toBe('已取消下载'); expect(downloadLabel({ ...d, active: false, error: '网络中断' })).toBe('网络中断')
  })
})
