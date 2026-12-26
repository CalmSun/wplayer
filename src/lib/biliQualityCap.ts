export interface BiliQualityCapOption { v: number; l: string }
/** Current key. The previous key (`wplayer.biliMaxQn`) was written by test sessions that shared the
 *  real WebView2 profile before per-run isolation existed, so a stale low ceiling could silently keep
 *  the user's Bilibili playback below the best tier the server actually delivered. The versioned key
 *  starts unlimited without deleting the old value; choices made from this build onward persist here. */
export const BILI_QUALITY_CAP_KEY = 'wplayer.biliMaxQn.v2'
/** Legacy key kept only for documentation/tests; never read as an active preference. */
export const LEGACY_BILI_QUALITY_CAP_KEY = 'wplayer.biliMaxQn'
/** Quality ceilings for automatic selection and manual quality switching. 0 means no ceiling (auto highest served). */
export const BILI_QUALITY_CAPS: BiliQualityCapOption[] = [
  { v: 0, l: '不限制（自动最高）' }, { v: 127, l: '8K' }, { v: 126, l: '杜比视界' }, { v: 125, l: 'HDR' }, { v: 120, l: '4K' },
  { v: 116, l: '1080P 60帧' }, { v: 112, l: '1080P 高码率' }, { v: 80, l: '1080P' }, { v: 64, l: '720P' }, { v: 32, l: '480P' }, { v: 16, l: '360P' },
]

/** Read the persisted Bilibili cap from the current key; absent/unknown values mean unlimited. */
export function readBiliQualityCap(storage?: Pick<Storage, 'getItem'>): number {
  try {
    const raw = Number((storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined))?.getItem(BILI_QUALITY_CAP_KEY) || '0')
    return BILI_QUALITY_CAPS.some((c) => c.v === raw) ? raw : 0
  } catch { return 0 }
}

/** Normalize a user-selected cap before storing it. */
export function normalizeBiliQualityCap(v: number): number { return BILI_QUALITY_CAPS.some((c) => c.v === v) ? v : 0 }

/** Normalize and persist a new cap under the current key (0 = unlimited). Returns the stored value. */
export function writeBiliQualityCap(v: number, storage?: Pick<Storage, 'setItem'>): number {
  const next = normalizeBiliQualityCap(v)
  try { (storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined))?.setItem(BILI_QUALITY_CAP_KEY, String(next)) } catch { /* storage may be unavailable */ }
  return next
}

export function biliQualityCapLabel(v: number): string { return BILI_QUALITY_CAPS.find((c) => c.v === v)?.l ?? String(v) }

/** True when a quality id exceeds the user's ceiling; 0 means unlimited. */
export function exceedsBiliQualityCap(qn: number, cap: number): boolean { return cap > 0 && qn > cap }

/** Highest served tier that stays within `cap` (or `null` when every served tier is above the cap). */
export function bestServedWithinCap(served: number[], cap: number): number | null {
  const allowed = served.filter((q) => q > 0 && !exceedsBiliQualityCap(q, cap))
  return allowed.length ? Math.max(...allowed) : null
}
