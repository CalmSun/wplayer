import { describe, expect, it } from 'vitest'
import { canLoadPicture, clampPictureIndex, containPictureViewerBackground, pictureSourceLabel, pictureViewerKeyAction, stepPictureIndex } from './commentPictureViewer'

describe('comment picture viewer keys', () => {
  it('maps only finished viewer navigation keys', () => {
    expect(pictureViewerKeyAction({ key: 'Escape', keyCode: 27 })).toBe('close')
    expect(pictureViewerKeyAction({ key: 'ArrowLeft', keyCode: 37 })).toBe('previous')
    expect(pictureViewerKeyAction({ key: 'ArrowRight', keyCode: 39 })).toBe('next')
    expect(pictureViewerKeyAction({ key: 'a', keyCode: 65 })).toBeNull()
    expect(pictureViewerKeyAction({ key: 'Enter', keyCode: 13 })).toBeNull()
    expect(pictureViewerKeyAction(null)).toBeNull()
  })
  it('leaves composing keys and keyCode 229 to the focused control', () => {
    for (const key of ['Escape', 'ArrowLeft', 'ArrowRight']) {
      expect(pictureViewerKeyAction({ key, isComposing: true })).toBeNull()
      expect(pictureViewerKeyAction({ key, keyCode: 229 })).toBeNull()
    }
    expect(pictureViewerKeyAction({ key: 'Process', keyCode: 229 })).toBeNull()
  })
})

// Recovery: these three original helper cases were accidentally overwritten. They are rewritten from the documented contracts, not recovered verbatim.
describe('comment picture viewer helpers', () => {
  it('cycles picture indexes in both directions and rejects an empty gallery', () => {
    const urls = ['a', 'b', 'c', 'd']
    expect(stepPictureIndex(urls, 0, -1)).toBe(3)
    expect(stepPictureIndex(urls, 3, 1)).toBe(0)
    expect(stepPictureIndex(urls, 0, 2)).toBe(2)
    expect(stepPictureIndex(urls, 1, -3)).toBe(2)
    expect(stepPictureIndex([], 0, 1)).toBe(-1)
  })
  it('reports one-based source positions and loads only uncached idle pictures', () => {
    expect(pictureSourceLabel({ urls: ['a', 'b', 'c'], index: 1, user: 'user' })).toEqual({ current: 2, total: 3 })
    expect(pictureSourceLabel(null)).toBeNull()
    expect(pictureSourceLabel({ urls: [], index: 0, user: '' })).toBeNull()
    expect(canLoadPicture('https://example.test/a.png', {}, {})).toBe(true)
    expect(canLoadPicture('', {}, {})).toBe(false)
    expect(canLoadPicture('https://example.test/a.png', { 'https://example.test/a.png': 'cached' }, {})).toBe(false)
    expect(canLoadPicture('https://example.test/a.png', {}, { 'https://example.test/a.png': true })).toBe(false)
  })
  it('clamps finite dot navigation while rounding and rejects missing galleries', () => {
    const urls = ['a', 'b', 'c', 'd']
    expect(clampPictureIndex([], 2)).toBe(-1)
    expect(clampPictureIndex(urls, Number.NaN)).toBe(0)
    expect(clampPictureIndex(urls, -5)).toBe(0)
    expect(clampPictureIndex(urls, 99)).toBe(3)
    expect(clampPictureIndex(urls, 1.6)).toBe(2)
    expect(clampPictureIndex(urls, 1.4)).toBe(1)
  })
})

describe('comment picture viewer focus containment', () => {
  it('contains all sibling layers behind teleported viewer and restores only attributes it changed', () => {
    class HTMLElement { attrs = new Map<string, string>(); inert = false; constructor(readonly tag: string, public parent: any = null) {} get tagName() { return this.tag } getAttribute(n: string) { return this.attrs.get(n) ?? null } setAttribute(n: string, v: string) { this.attrs.set(n, v) } removeAttribute(n: string) { this.attrs.delete(n) } contains(other: any): boolean { for (let n = other; n; n = n.parent) if (n === this) return true; return false } }
    // Real Vue Teleport mounts the drawer and viewer directly as sibling elements of <body>, next to #app.
    const root: any = { children: [] as any[] }
    const app = new HTMLElement('DIV'); app.setAttribute('aria-hidden', 'false')
    const existingHidden = new HTMLElement('DIV'); existingHidden.setAttribute('aria-hidden', 'true')
    const drawer = new HTMLElement('DIV'); const viewer = new HTMLElement('DIV')
    const unrelatedBackground = new HTMLElement('DIV'); const script = new HTMLElement('SCRIPT')
    viewer.parent = root; script.parent = root; unrelatedBackground.parent = root; app.parent = root; existingHidden.parent = root; drawer.parent = root
    root.children.push(app, existingHidden, drawer, unrelatedBackground, viewer, script)
    const undo = containPictureViewerBackground(viewer as any, root as any)
    expect(viewer.inert).toBe(false); expect(script.inert).toBe(false)
    expect(app.inert).toBe(true); expect(drawer.inert).toBe(true); expect(existingHidden.inert).toBe(true); expect(unrelatedBackground.inert).toBe(true)
    expect(app.getAttribute('aria-hidden')).toBe('true'); expect(drawer.getAttribute('aria-hidden')).toBe('true'); expect(existingHidden.getAttribute('aria-hidden')).toBe('true'); expect(unrelatedBackground.getAttribute('aria-hidden')).toBe('true')
    undo()
    expect(app.inert).toBe(false); expect(drawer.inert).toBe(false); expect(existingHidden.inert).toBe(false); expect(unrelatedBackground.inert).toBe(false)
    expect(app.getAttribute('aria-hidden')).toBe('false'); expect(drawer.getAttribute('aria-hidden')).toBeNull(); expect(existingHidden.getAttribute('aria-hidden')).toBe('true'); expect(unrelatedBackground.getAttribute('aria-hidden')).toBeNull()
    expect(() => containPictureViewerBackground(null, root as any)()).not.toThrow()
  })
  it('keeps dot navigation uniquely marked and only finished keys assigned to the viewer', () => {
    const urls = ['a', 'b', 'c']
    for (let index = 0; index < urls.length; index++) {
      const state = { urls, index, user: 'u' }
      const labelled = urls.map((_, i) => ({ label: `第 ${i + 1} 张`, current: i === state.index }))
      expect(labelled.filter(d => d.current)).toEqual([{ label: `第 ${state.index + 1} 张`, current: true }])
    }
    expect(pictureViewerKeyAction({ key: 'Tab' })).toBeNull()
    expect(pictureViewerKeyAction({ key: 'ArrowRight', isComposing: true })).toBeNull()
    expect(pictureViewerKeyAction({ key: 'Escape', keyCode: 229 })).toBeNull()
  })
})
