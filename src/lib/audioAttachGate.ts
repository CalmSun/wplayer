/** Policy for waiting until a freshly opened mpv file can accept an external DASH audio track. */
export interface OpenLoadSnapshot { active: boolean; loadSeq?: number; fileLoaded?: boolean; audioReady?: boolean }
export const AUDIO_ATTACH_READY_WAIT_MS = 1600
export const AUDIO_ATTACH_RETRY_DELAYS_MS = [90, 220] as const
/** True only when engine confirms the same open is active and its audio track is already selected. */
export function selectedTrackReady(s: OpenLoadSnapshot | null | undefined, loadSeq: number): boolean {
  return !!s && s.active && s.loadSeq === loadSeq && s.audioReady === true
}
/** Wait bound until FILE_LOADED for the exact open sequence; callers must recheck request ownership after every await. */
export function openFileReady(s: OpenLoadSnapshot | null | undefined, loadSeq: number): boolean {
  return !!s && s.active && s.loadSeq === loadSeq && s.fileLoaded === true
}
