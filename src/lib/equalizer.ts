/** Ten-band equalizer bounds matching the native RBJ filter chain. */
export const EQ_BAND_COUNT = 10
export const EQ_GAIN_MIN_DB = -12
export const EQ_GAIN_MAX_DB = 12
export const EQ_PREAMP_MIN_DB = -12
export const EQ_PREAMP_MAX_DB = 6
function clampDb(value: unknown, min: number, max: number, fallback: number): number {
  const n = Number(value)
  if (!Number.isFinite(n)) return fallback
  return Math.min(max, Math.max(min, Math.round(n * 10) / 10))
}
/** Normalise persisted or externally supplied band gains to ten finite values within ±12 dB. */
export function normalizeEqGains(raw: unknown): number[] {
  const list = Array.isArray(raw) ? raw : []
  return Array.from({ length: EQ_BAND_COUNT }, (_, i) => clampDb(list[i], EQ_GAIN_MIN_DB, EQ_GAIN_MAX_DB, 0))
}
/** Normalise a preamp value to the native −12..+6 dB range. */
export function normalizeEqPreamp(raw: unknown): number {
  return clampDb(raw, EQ_PREAMP_MIN_DB, EQ_PREAMP_MAX_DB, 0)
}
