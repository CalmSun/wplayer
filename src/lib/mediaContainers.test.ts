import { describe, expect, it } from 'vitest'
import { isNeteasePlaylistContainer } from './mediaContainers'
import { dlSelectable } from '@/stores/downloadSelection'
import type { MediaItem } from '@/api'
const item = (over: Partial<MediaItem>): MediaItem => ({ id: 'ne:1', source: 'netease', kind: 'audio', title: '样本', subtitle: '', coverUrl: null, durationMs: 0, badges: [], ...over })

describe('NetEase playlist containers are never handled as songs', () => {
  it('recognises only NetEase ne:pl ids as containers', () => {
    expect(isNeteasePlaylistContainer(item({ id: 'ne:pl:3778678', nativeId: '3778678' }))).toBe(true)
    expect(isNeteasePlaylistContainer(item({ id: 'ne:pl:0' }))).toBe(true)
    expect(isNeteasePlaylistContainer(item({ id: 'ne:123456', nativeId: '123456' }))).toBe(false)
    expect(isNeteasePlaylistContainer(item({ id: 'local:abc', source: 'local' }))).toBe(false)
    expect(isNeteasePlaylistContainer(item({ id: 'bili:BV123', source: 'bilibili', kind: 'video' }))).toBe(false)
    expect(isNeteasePlaylistContainer(null)).toBe(false)
    expect(isNeteasePlaylistContainer(undefined)).toBe(false)
  })
  it('keeps containers out of the shared download selection while still accepting real NetEase songs', () => {
    expect(dlSelectable(item({ id: 'ne:pl:3778678', nativeId: '3778678' }))).toBe(false)
    expect(dlSelectable(item({ id: 'ne:123456', nativeId: '123456' }))).toBe(true)
  })
})
