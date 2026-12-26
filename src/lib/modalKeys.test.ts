import { describe, expect, it } from 'vitest'
import { isEditableKeyTarget, isTextEntryTarget, modalEscapeAction, videoStageEscapeAction } from './modalKeys'
describe('modal keyboard helpers', () => {
  it('closes on plain Escape only, ignoring composition and already-handled events', () => {
    expect(modalEscapeAction({ key: 'Escape' })).toBe('close')
    expect(modalEscapeAction({ key: 'Escape', isComposing: true })).toBe('ignore')
    expect(modalEscapeAction({ key: 'Escape', defaultPrevented: true })).toBe('ignore')
    expect(modalEscapeAction({ key: 'Enter' })).toBe('ignore')
    expect(modalEscapeAction({ key: 'Esc' })).toBe('ignore')
  })
  it('keeps IME Escape away from modal dismissal while still allowing a finished Escape', () => {
    expect(modalEscapeAction({ key: 'Escape', isComposing: false, keyCode: 229 })).toBe('ignore')
    expect(modalEscapeAction({ key: 'Escape', isComposing: false, keyCode: 27 })).toBe('close')
    expect(modalEscapeAction({ key: 'Escape', isComposing: true, keyCode: 27 })).toBe('ignore')
    expect(modalEscapeAction(null)).toBe('ignore')
  })
  it('recognises editable targets that must not trigger global player shortcuts', () => {
    expect(isEditableKeyTarget({ tagName: 'INPUT' })).toBe(true)
    expect(isEditableKeyTarget({ tagName: 'textarea' })).toBe(true)
    expect(isEditableKeyTarget({ tagName: 'SELECT' })).toBe(true)
    expect(isEditableKeyTarget({ tagName: 'DIV', isContentEditable: true })).toBe(true)
    expect(isEditableKeyTarget({ tagName: 'BUTTON' })).toBe(false)
    expect(isEditableKeyTarget({ tagName: 'DIV' })).toBe(false)
    expect(isEditableKeyTarget(null)).toBe(false)
    expect(isEditableKeyTarget(undefined)).toBe(false)
  })
  it('does not treat a native range slider as a typing target, while text-like inputs still block shortcuts', () => {
    expect(isEditableKeyTarget({ tagName: 'INPUT', type: 'range' })).toBe(false)
    expect(isEditableKeyTarget({ tagName: 'input', type: 'RANGE' })).toBe(false)
    for (const type of ['text', 'search', 'number', 'password', 'email', 'tel', 'url', 'checkbox']) expect(isEditableKeyTarget({ tagName: 'INPUT', type })).toBe(true)
  })
  it('keeps native activation keys on non-text controls but lets letter shortcuts pass through', () => {
    for (const type of ['checkbox', 'radio', 'color', 'file', 'button', 'submit']) {
      const el = { tagName: 'INPUT', type }
      expect(isEditableKeyTarget(el, 'm')).toBe(false)
      expect(isEditableKeyTarget(el, 'F')).toBe(false)
      expect(isEditableKeyTarget(el, ' ')).toBe(true)
      expect(isEditableKeyTarget(el, 'Enter')).toBe(true)
      expect(isEditableKeyTarget(el, 'Escape')).toBe(true)
      expect(isEditableKeyTarget(el)).toBe(true) // callers without a key keep the conservative classification
    }
    expect(isEditableKeyTarget({ tagName: 'INPUT', type: 'radio' }, 'ArrowRight')).toBe(true)
    expect(isEditableKeyTarget({ tagName: 'INPUT', type: 'checkbox' }, 'ArrowRight')).toBe(false)
    for (const type of ['text', 'number', 'password', 'search']) expect(isEditableKeyTarget({ tagName: 'INPUT', type }, 'm')).toBe(true)
    expect(isEditableKeyTarget({ tagName: 'TEXTAREA' }, 'm')).toBe(true)
    expect(isEditableKeyTarget({ tagName: 'SELECT' }, 'm')).toBe(true)
  })
  it('treats only text-entry controls as blocking Escape-to-dismiss: checkboxes, range sliders and buttons are non-text even when they keep their native Space/arrows behavior', () => {
    expect(isTextEntryTarget({ tagName: 'TEXTAREA' })).toBe(true)
    expect(isTextEntryTarget({ tagName: 'SELECT' })).toBe(true)
    expect(isTextEntryTarget({ tagName: 'DIV', isContentEditable: true })).toBe(true)
    for (const type of ['text', 'search', 'number', 'password', 'email', 'tel', 'url']) expect(isTextEntryTarget({ tagName: 'INPUT', type })).toBe(true)
    for (const type of ['checkbox', 'radio', 'range', 'button', 'submit', 'reset', 'file', 'color']) expect(isTextEntryTarget({ tagName: 'INPUT', type })).toBe(false)
    expect(isTextEntryTarget({ tagName: 'INPUT', type: 'RANGE' })).toBe(false)
    expect(isTextEntryTarget({ tagName: 'input', type: 'CHECKBOX' })).toBe(false)
    expect(isTextEntryTarget({ tagName: 'INPUT' })).toBe(true)
    expect(isTextEntryTarget({ tagName: 'DIV', isContentEditable: true })).toBe(true)
    expect(isTextEntryTarget({ tagName: 'DIV' })).toBe(false)
    expect(isTextEntryTarget({ tagName: 'BUTTON' })).toBe(false)
    expect(isTextEntryTarget(null)).toBe(false)
    // The broader shortcut policy is unchanged: a focused checkbox still owns Space/Enter and its own Escape blur, while a slider keeps arrow keys and lets letter shortcuts through.
    expect(isEditableKeyTarget({ tagName: 'INPUT', type: 'checkbox' }, ' ')).toBe(true)
    expect(isEditableKeyTarget({ tagName: 'INPUT', type: 'checkbox' }, 'Enter')).toBe(true)
    expect(isEditableKeyTarget({ tagName: 'INPUT', type: 'checkbox' }, 'Escape')).toBe(true)
    expect(isEditableKeyTarget({ tagName: 'INPUT', type: 'checkbox' }, 'm')).toBe(false)
    expect(isEditableKeyTarget({ tagName: 'INPUT', type: 'range' }, ' ')).toBe(false)
    expect(isEditableKeyTarget({ tagName: 'INPUT', type: 'range' }, 'm')).toBe(false)
    expect(isEditableKeyTarget({ tagName: 'INPUT', type: 'range' }, 'Escape')).toBe(false)
  })
  it('video stage Escape priority: a local popover consumes plain Escape so it cannot also leave the stage', () => {
    expect(videoStageEscapeAction({ key: 'Escape' }, true)).toBe('close-panel')
    expect(videoStageEscapeAction({ key: 'Escape' }, false)).toBeNull()
    expect(videoStageEscapeAction({ key: 'Escape', isComposing: true }, true)).toBeNull()
    expect(videoStageEscapeAction({ key: 'Escape', keyCode: 229 }, true)).toBeNull()
    expect(videoStageEscapeAction({ key: 'Escape', defaultPrevented: true }, true)).toBeNull()
    expect(videoStageEscapeAction({ key: 'Enter' }, true)).toBeNull()
    expect(videoStageEscapeAction(null, true)).toBeNull()
    // A higher overlay (comments, login, command palette, queue, equalizer) must get Escape first; it defers even with a local video panel.
    expect(videoStageEscapeAction({ key: 'Escape' }, true, true)).toBeNull()
    expect(videoStageEscapeAction({ key: 'Escape' }, true, false)).toBe('close-panel')
  })
})
