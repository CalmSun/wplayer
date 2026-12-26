/** Cache identity for NetEase playback: separate by requested quality and account so a 128 kbps
 *  anonymous file never shadows a later higher-quality or signed-in stream. */
export function neteaseAudioCacheKey(trackId: string, quality: string, uid?: number | null): string {
  const id = String(trackId ?? '').trim()
  if (!id) return ''
  const q = String(quality ?? '').trim().toLowerCase() || 'exhigh'
  const account = Number.isFinite(Number(uid)) && Number(uid) > 0 ? Math.trunc(Number(uid)) : 0
  return `${id}@${q}@u${account}`
}
