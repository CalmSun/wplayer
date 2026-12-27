/** Persisted Bilibili recommendation-autoplay preference and deterministic next-item selection. */
export const BILI_AUTOPLAY_KEY = 'wplayer.biliAutoPlayRecommend'
export interface AutoPlayCandidate { id: string; title?: string; source?: string; kind?: string }
/** Default on; explicitly turning it off stores '0'. */
export function readBiliAutoPlay(storage?: Pick<Storage, 'getItem'> | null): boolean {
  try { return (storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined))?.getItem(BILI_AUTOPLAY_KEY) !== '0' } catch { return true }
}
export function writeBiliAutoPlay(on: boolean, storage?: Pick<Storage, 'setItem'> | null): boolean {
  try { (storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined))?.setItem(BILI_AUTOPLAY_KEY, on ? '1' : '0') } catch { /* storage unavailable */ }
  return !!on
}
/** Pick the first playable recommendation not already on the current Bilibili video or queue duplicates. Related videos are preferred over personalized recommendations so a single video's ending continues with a topically related item. */
export function nextAutoPlayRecommendation<T extends AutoPlayCandidate>(
  currentId: string | null | undefined,
  related: readonly T[],
  recommended: readonly T[],
  queue: readonly AutoPlayCandidate[] = [],
): T | null {
  const current = String(currentId ?? '').trim()
  const seen = new Set<string>()
  if (current) seen.add(current.split('#')[0])
  for (const item of queue) { const id = String(item?.id ?? '').trim(); if (id) seen.add(id.split('#')[0]) }
  // Only the currently playing item is excluded from the queue check: a recommendation already in the queue is still playable.
  // (Queue contains the current video itself plus possibly user-queued videos; for natural end of a single-item queue this
  // leaves all genuine recommendations. For tail-of-queue ending we also exclude earlier queue entries so we never replay the
  // video that just finished.)
  for (const candidate of [...related, ...recommended]) {
    const id = String(candidate?.id ?? '').trim()
    if (!id) continue
    if (candidate.source && candidate.source !== 'bilibili') continue
    if (candidate.kind && candidate.kind !== 'video') continue
    const base = id.split('#')[0]
    if (seen.has(base)) continue
    seen.add(base)
    return candidate
  }
  return null
}
