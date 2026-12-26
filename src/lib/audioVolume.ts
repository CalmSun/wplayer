/** Effective native audio volume: muting forces 0 so a newly loaded track stays silent while muted. */
export function effectiveAudioVolume(volume: number, muted: boolean): number {
  if (muted) return 0
  const v = Number(volume)
  return Number.isFinite(v) ? Math.min(1, Math.max(0, v)) : 0
}

/** Read a saved master volume, returning null when it is absent/blank/non-finite so startup can tell it apart from a real zero. */
export function readSavedVolume(raw: string | null | undefined): number | null {
  if (raw === null || raw === undefined || raw.trim() === '') return null
  const v = Number(raw)
  if (!Number.isFinite(v)) return null
  return Math.min(1, Math.max(0, v))
}

/** Read the persisted master volume; missing or non-finite values fall back to the default, others clamp to 0..1. */
export function readPersistedVolume(raw: string | null | undefined, fallback = 0.85): number {
  return readSavedVolume(raw) ?? fallback
}
