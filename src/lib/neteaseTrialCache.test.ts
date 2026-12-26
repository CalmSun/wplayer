import { describe, expect, it } from 'vitest'
import { isRememberedTrialAudio, isRememberedTrialAudioInStorage, NETEASE_TRIAL_CACHE_STORAGE_KEY, parseNeteaseTrialCacheKeys, rememberTrialAudio, rememberTrialAudioInStorage } from './neteaseTrialCache'
const scope = 'ne:536622304@exhigh@u0'
describe('NetEase cached trial audio identity', () => {
  it('parses only string cache keys, removes duplicates and recovers from malformed or missing storage', () => {
    expect(parseNeteaseTrialCacheKeys(null)).toEqual([])
    expect(parseNeteaseTrialCacheKeys('not-json')).toEqual([])
    expect(parseNeteaseTrialCacheKeys('{ "bad": true }')).toEqual([])
    expect(parseNeteaseTrialCacheKeys(JSON.stringify([scope, 12, null, '', ' ', scope, 'ne:2@exhigh@u0']))).toEqual([scope, 'ne:2@exhigh@u0'])
  })
  it('remembers a successful trial per quality/account key and never confuses a full stream with a preview', () => {
    const trial = rememberTrialAudio(null, scope, true)!
    expect(trial).toBe(JSON.stringify([scope]))
    expect(isRememberedTrialAudio(trial, scope)).toBe(true)
    expect(isRememberedTrialAudio(trial, 'ne:536622304@lossless@u0')).toBe(false)
    expect(isRememberedTrialAudio(trial, 'ne:536622304@exhigh@u42')).toBe(false)
    expect(isRememberedTrialAudio(rememberTrialAudio(trial, scope, false), scope)).toBe(false)
    expect(rememberTrialAudio(trial, 'ne:536622304@lossless@u0', false)).toBe(trial)
  })
  it('does not flag an empty cache key and keeps the latest 200 trial keys', () => {
    expect(rememberTrialAudio(null, '', true)).toBeNull()
    expect(rememberTrialAudio(trialOfOne(), '', false)).toBeNull()
    let raw: string | null = null
    for (let i = 0; i < 205; i++) raw = rememberTrialAudio(raw, `ne:${i}@exhigh@u0`, true)
    const keys = parseNeteaseTrialCacheKeys(raw)
    expect(keys).toHaveLength(200)
    expect(keys[0]).toBe('ne:5@exhigh@u0')
    expect(keys.at(-1)).toBe('ne:204@exhigh@u0')
  })
  it('reads and updates the player-private storage without throwing when it is unavailable', () => {
    const map = new Map<string, string>()
    const storage = { getItem: (k: string) => map.get(k) ?? null, setItem: (k: string, v: string) => { map.set(k, v) } }
    expect(isRememberedTrialAudioInStorage(storage, scope)).toBe(false)
    rememberTrialAudioInStorage(storage, scope, true)
    expect(isRememberedTrialAudioInStorage(storage, scope)).toBe(true)
    expect(map.get(NETEASE_TRIAL_CACHE_STORAGE_KEY)).toBe(JSON.stringify([scope]))
    rememberTrialAudioInStorage(storage, scope, false)
    expect(isRememberedTrialAudioInStorage(storage, scope)).toBe(false)
    rememberTrialAudioInStorage({ getItem: () => { throw new Error('denied') }, setItem: () => { throw new Error('denied') } }, scope, true)
    expect(isRememberedTrialAudioInStorage({ getItem: () => { throw new Error('denied') } }, scope)).toBe(false)
    expect(isRememberedTrialAudioInStorage(undefined, scope)).toBe(false)
    rememberTrialAudioInStorage(undefined, scope, true)
  })
})
function trialOfOne() { return rememberTrialAudio(null, scope, true) }
