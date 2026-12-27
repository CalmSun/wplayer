import { describe, expect, it } from 'vitest'
import { firstOpenedItem, openedFilesToast } from './openedFiles'
import type { MediaItem, OpenedMedia, Track, VideoItem } from '@/api'
const video = (id: string): VideoItem => ({ id, title: 'v-' + id, filePath: id + '.mp4', fileSize: 1, durationMs: 0, format: 'MP4', addedAt: 0, playCount: 0 })
const track = (id: string): Track => ({ id, title: 'a-' + id, artist: 'x', album: '', albumArtist: '', genre: '', year: null, trackNo: null, durationMs: 0, format: 'MP3', sampleRate: 0, bitrate: 0, bitDepth: 0, filePath: id + '.mp3', fileSize: 1, cover: null, addedAt: 0, playCount: 0, lastPlayedAt: null })
const asVideo = (v: VideoItem): MediaItem => ({ id: v.id, source: 'local', kind: 'video', title: v.title, subtitle: v.format, durationMs: 0, badges: [], localPath: v.filePath })
const asTrack = (t: Track): MediaItem => ({ id: t.id, source: 'local', kind: 'audio', title: t.title, subtitle: t.artist, durationMs: 0, badges: [], localPath: t.filePath })
describe('openedFiles', () => {
  it('prefers a video over audio even when the audio arrived first', () => {
    const item = firstOpenedItem({ tracks: [track('a')], videos: [video('v')] }, asVideo, asTrack)
    expect(item?.kind).toBe('video'); expect(item?.localPath).toBe('v.mp4')
  })
  it('falls back to audio and returns null when nothing was imported', () => {
    expect(firstOpenedItem({ tracks: [track('a')], videos: [] }, asVideo, asTrack)?.kind).toBe('audio')
    expect(firstOpenedItem({ tracks: [], videos: [] }, asVideo, asTrack)).toBeNull()
  })
  it('reports errors and multi-file hints without claiming success', () => {
    expect(openedFilesToast({ tracks: [], videos: [] }).kind).toBe('error')
    expect(openedFilesToast({ tracks: [track('a')], videos: [video('v')] })).toEqual({ text: '已打开 2 个媒体文件，先播放第 1 个', kind: 'info' })
    expect(openedFilesToast({ tracks: [], videos: [video('v')] }).text).toBe('')
  })
})
