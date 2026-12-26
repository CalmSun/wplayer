import { describe, expect, it } from 'vitest'
import { isUnmodifiedShortcut, videoStageKeyAction, type ShortcutKeyEvent } from './keyboardShortcuts'
const key = (name: string, mods: Partial<ShortcutKeyEvent> = {}): ShortcutKeyEvent => ({ key: name, ...mods })

describe('global letter shortcut modifiers', () => {
  it('allows plain and shifted letters or space, but rejects command/option/control and IME composition', () => {
    for (const k of ['m', 'M', 'f', 'F', ' ', 'd']) {
      expect(isUnmodifiedShortcut(key(k))).toBe(true)
      expect(isUnmodifiedShortcut(key(k, { shiftKey: true }))).toBe(true)
      for (const mod of [{ ctrlKey: true }, { metaKey: true }, { altKey: true }, { isComposing: true }]) {
        expect(isUnmodifiedShortcut(key(k, mod))).toBe(false)
      }
    }
    expect(isUnmodifiedShortcut(key('m', { ctrlKey: true, shiftKey: true }))).toBe(false)
  })
})

describe('video stage shortcut policy', () => {
  it('maps plain arrows and D only while the stage is active', () => {
    expect(videoStageKeyAction(key('ArrowRight'), true)).toBe('seek-forward')
    expect(videoStageKeyAction(key('ArrowLeft'), true)).toBe('seek-back')
    expect(videoStageKeyAction(key('ArrowUp'), true)).toBe('volume-up')
    expect(videoStageKeyAction(key('ArrowDown'), true)).toBe('volume-down')
    expect(videoStageKeyAction(key('d'), true)).toBe('toggle-danmaku')
    expect(videoStageKeyAction(key('D', { shiftKey: true }), true)).toBe('toggle-danmaku')
    for (const k of ['ArrowRight', 'ArrowLeft', 'ArrowUp', 'ArrowDown', 'd', 'D']) {
      expect(videoStageKeyAction(key(k, k === 'D' ? { shiftKey: true } : {}), false)).toBeNull()
    }
  })
  it('leaves modified arrows to the app-wide shortcuts and ignores modified D', () => {
    for (const name of ['ArrowRight', 'ArrowLeft', 'ArrowUp', 'ArrowDown']) {
      expect(videoStageKeyAction(key(name, { ctrlKey: true }), true)).toBeNull()
      expect(videoStageKeyAction(key(name, { metaKey: true }), true)).toBeNull()
      expect(videoStageKeyAction(key(name, { altKey: true }), true)).toBeNull()
      expect(videoStageKeyAction(key(name, { shiftKey: true }), true)).toBeNull()
    }
    for (const mod of [{ ctrlKey: true }, { metaKey: true }, { altKey: true }]) {
      expect(videoStageKeyAction(key('d', mod), true)).toBeNull()
      expect(videoStageKeyAction(key('D', { ...mod, shiftKey: true }), true)).toBeNull()
    }
  })
  it('ignores IME composition, unrelated keys and modified/plain letters other than D', () => {
    for (const k of ['ArrowRight', 'ArrowUp', 'd']) expect(videoStageKeyAction(key(k, { isComposing: true }), true)).toBeNull()
    for (const k of ['m', 'f', ' ', 'Escape', 'PageUp', 'ArrowUpLeft', 'dd']) expect(videoStageKeyAction(key(k), true)).toBeNull()
  })
})
