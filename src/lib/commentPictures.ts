/** Client-side guard for comment image URLs (defence in depth on top of Rust's sanitisation). */
export function commentPictures(item: { pictures?: unknown } | null | undefined): string[] {
  const raw = item?.pictures
  if (!Array.isArray(raw)) return []
  const out: string[] = []
  for (const v of raw) {
    if (typeof v !== 'string') continue
    const s = v.trim()
    if (!/^https:\/\/[^\s"'<>]+$/i.test(s)) continue
    if (!out.includes(s)) out.push(s)
  }
  return out.slice(0, 9)
}

/** Format a dimension label for attachments, e.g. 1920 × 1080 when available. */
export function fmtPictureDimensions(p: { width?: number; height?: number } | null | undefined): string {
  const w = Number(p?.width), h = Number(p?.height)
  return Number.isFinite(w) && Number.isFinite(h) && w > 0 && h > 0 ? `${Math.round(w)} × ${Math.round(h)}` : ''
}
