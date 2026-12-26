/** Pure helpers for the comment picture viewer navigation and state. */
export interface PictureViewerState { urls: string[]; index: number; user: string }
export interface PictureViewerKeyLike { key: string; isComposing?: boolean; keyCode?: number }
/** The viewer consumes only its own finished navigation keys; IME candidates and other controls keep their events. */
export function pictureViewerKeyAction(e: PictureViewerKeyLike | null | undefined): 'close' | 'previous' | 'next' | null {
  if (!e || e.isComposing || e.keyCode === 229) return null
  if (e.key === 'Escape') return 'close'
  if (e.key === 'ArrowLeft') return 'previous'
  if (e.key === 'ArrowRight') return 'next'
  return null
}
/** Make the currently shadowed DOM siblings unreachable by focus and assistive technologies; restore only the elements changed here. */
export function containPictureViewerBackground(viewerRoot: HTMLElement | null, root: ParentNode | null = typeof document !== 'undefined' ? document.body : null): () => void {
  if (!viewerRoot || !root) return () => {}
  const touched: { el: HTMLElement; prevAriaHidden: string | null }[] = []
  const mark = (el: Element) => {
    if (!el || typeof el !== 'object' || !['getAttribute', 'setAttribute', 'removeAttribute'].every(fn => typeof (el as any)[fn] === 'function') || !('inert' in el)) return
    const node = el as unknown as HTMLElement
    if (node === viewerRoot || typeof viewerRoot.contains === 'function' && viewerRoot.contains(node) || ['SCRIPT', 'STYLE', 'LINK'].includes(node.tagName)) return
    touched.push({ el: node, prevAriaHidden: node.getAttribute('aria-hidden') })
    node.inert = true; node.setAttribute('aria-hidden', 'true')
  }
  // Vue Teleport inserts the live viewer directly into <body> alongside #app and the outer drawer. Walk that target's element children, not document.children (only <html>).
  for (const child of Array.from(root.children ?? [])) {
    if (child === viewerRoot || typeof child.contains === 'function' && child.contains(viewerRoot)) continue
    mark(child)
  }
  return () => { for (const { el, prevAriaHidden } of touched) { el.inert = false; if (prevAriaHidden === null) el.removeAttribute('aria-hidden'); else el.setAttribute('aria-hidden', prevAriaHidden) } }
}
export function stepPictureIndex(urls: readonly string[], index: number, delta: number): number {
  if (!urls.length) return -1
  const n = urls.length
  return ((index + delta) % n + n) % n
}
export function pictureSourceLabel(state: Pick<PictureViewerState, 'urls' | 'index' | 'user'> | null): { current: number; total: number } | null {
  if (!state || !state.urls.length) return null
  return { current: state.index + 1, total: state.urls.length }
}
export function canLoadPicture(url: string, cache: Record<string, string>, busy: Record<string, boolean>): boolean {
  return !!url && !cache[url] && !busy[url]
}

/** Clamp an arbitrary viewer index into the valid range, or -1 when there are no images. */
export function clampPictureIndex(urls: readonly string[], index: number): number {
  if (!urls.length) return -1
  if (!Number.isFinite(index)) return 0
  return Math.min(urls.length - 1, Math.max(0, Math.round(index)))
}
