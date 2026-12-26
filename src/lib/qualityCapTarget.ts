/** Pure helper for choosing a quality target when the user lowers the Bilibili ceiling. */
export interface QualityOptionLike { qn: number }
/** Returns the best already-known tier within `cap`, or `cap` itself so the backend can clamp to the highest served tier when the probe list is empty/higher. Returns null when no downgrade is needed. */
export function chooseQualityCapTarget<T extends QualityOptionLike>(options: readonly T[], cap: number, currentQn: number): number | null {
  if (!Number.isFinite(cap) || cap <= 0 || !Number.isFinite(currentQn) || currentQn <= cap) return null
  const allowed = options.filter((q) => Number.isFinite(q.qn) && q.qn > 0 && q.qn <= cap).map((q) => q.qn)
  return allowed.length ? Math.max(...allowed) : cap
}

/** A finite cap below the current tier may need a downgrade; clearing/raising a cap never does. */
export function mayRequireQualityDowngrade(cap: number, currentQn: number): boolean {
  return Number.isFinite(cap) && cap > 0 && Number.isFinite(currentQn) && currentQn > cap
}
/** Whether the loaded menu already proves the exact target for the requested finite cap. */
export function hasKnownQualityCapTarget<T extends QualityOptionLike>(options: readonly T[], cap: number, currentQn: number): boolean {
  // A finite-cap placeholder returned by chooseQualityCapTarget is not an already-known menu tier.
  return options.some((q) => Number.isFinite(q.qn) && q.qn > 0 && q.qn <= cap && q.qn < currentQn)
}
/** Choose active live-video follow-up for a settings cap change; lowering follows the cap, clearing/raising only unlocks future choice. */
export function chooseQualityCapChangeTarget<T extends QualityOptionLike & { qn: number; label?: string }>(options: readonly T[], cap: number, currentQn: number): { qn: number; label?: string } | null {
  const target = chooseQualityCapTarget(options, cap, currentQn)
  if (target === null) return null
  return { qn: target, label: options.find((q) => Number.isFinite(q.qn) && q.qn === target)?.label }
}

/** User-facing feedback for a quality-cap edit when a live Bilibili video is active (or its automatic follow-up owns the surface). It follows the same rule as the store: only a lower ceiling that actually needs a downgrade announces a switch; raising/clearing only unlocks later manual choices and never promises an automatic upgrade. */
export interface QualityCapFeedbackInput {
  previousCap: number
  nextCap: number
  currentQn: number
  /** True when the loaded tier menu already contains a target below the current tier for a lowered ceiling. */
  targetKnown: boolean
  /** Result of normalizeBiliQualityCap, already applied to the store before feedback. */
  savedLabel: string
}
export function qualityCapFeedback(input: QualityCapFeedbackInput): { text: string; kind: 'success' | 'info' } {
  const { previousCap, nextCap, currentQn, targetKnown, savedLabel } = input
  const lowered = Number.isFinite(nextCap) && nextCap > 0 && Number.isFinite(currentQn) && currentQn > nextCap
  if (lowered) {
    if (targetKnown) return { text: `清晰度上限已设为 ${savedLabel}，正在切换到上限内的清晰度…`, kind: 'success' }
    return { text: `清晰度上限已保存为 ${savedLabel}；正在按上限检查当前视频…`, kind: 'info' }
  }
  if (!nextCap) return { text: '已取消清晰度上限；当前流不变，下一次手动选档或重新开播可按实际送达最高档选择', kind: 'success' }
  if (nextCap > previousCap) return { text: `清晰度上限已保存为 ${savedLabel}；当前档位不受影响，手动选档时生效`, kind: 'success' }
  // Same ceiling or a limit that still permits the current tier: nothing about the stream changes.
  return { text: `清晰度上限已保存为 ${savedLabel}；当前清晰度不变，下一次会按新上限选择`, kind: 'success' }
}
