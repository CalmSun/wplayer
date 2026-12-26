/** Decide how a modal should react to a keydown before global shortcuts see it. Pure for unit tests. */
export interface ModalKeyContext { key: string; isComposing?: boolean; keyCode?: number; defaultPrevented?: boolean }
/** True for a plain Escape that is not confirming or cancelling an IME composition. keyCode 229 also marks IME processing. */
export function isPlainEscapeKey(e: ModalKeyContext | null | undefined): boolean {
  if (!e || e.key !== 'Escape' || e.isComposing || e.keyCode === 229) return false
  return true
}
export function modalEscapeAction(e: ModalKeyContext | null | undefined): 'close' | 'ignore' {
  if (!isPlainEscapeKey(e) || !e || e.defaultPrevented) return 'ignore'
  return 'close'
}

/**
 * Escape priority inside the video stage. A plain Escape with an open in-stage popover is consumed by
 * that popover (or the danmaku rule textarea), and must not also bubble into the app-level Escape handler
 * that leaves the whole video stage. With no local popover open, return null so the app-level handler can
 * close higher overlays or leave the stage as before. Composition/IME and already-handled events are never stolen.
 */
export function videoStageEscapeAction(e: ModalKeyContext | null | undefined, hasOpenPanel: boolean, blockedByUpperOverlay = false): 'close-panel' | null {
  if (blockedByUpperOverlay || !isPlainEscapeKey(e) || !e || e.defaultPrevented) return null
  return hasOpenPanel ? 'close-panel' : null
}

const NON_TEXT_INPUT_TYPES = new Set(['button', 'checkbox', 'color', 'file', 'hidden', 'image', 'radio', 'reset', 'submit'])

/**
 * True only for controls that own typed text (or a native dropdown): text-like inputs, textarea,
 * contenteditable regions and select. Non-text buttons, checkboxes, radio and range sliders still
 * accept keyboard input natively, but Escape on them must be allowed to dismiss their containing
 * staged popover rather than being mistaken for text editing. Other key routing uses isEditableKeyTarget.
 */
export function isTextEntryTarget(target: unknown): boolean {
  const el = target as { tagName?: string; type?: string; isContentEditable?: boolean } | null
  if (!el || typeof el !== 'object') return false
  const tag = String(el.tagName || '').toUpperCase()
  if (tag === 'INPUT') {
    const type = String(el.type || 'text').toLowerCase()
    if (type === 'range') return false
    if (NON_TEXT_INPUT_TYPES.has(type)) return false
    return true
  }
  return tag === 'TEXTAREA' || tag === 'SELECT' || !!el.isContentEditable
}

/** True when a keydown target (and optional key) must keep ownership instead of triggering a global player shortcut. */
export function isEditableKeyTarget(target: unknown, key?: string): boolean {
  const el = target as { tagName?: string; type?: string; isContentEditable?: boolean } | null
  if (!el || typeof el !== 'object') return false
  const tag = String(el.tagName || '').toUpperCase()
  // A range slider is not a text field: it handles its own arrow/Home/End keys, but letters such as
  // M/F and Space are global player shortcuts and must keep working while the slider still has focus.
  if (tag === 'INPUT') {
    const type = String(el.type || 'text').toLowerCase()
    if (type === 'range') return false
    // Buttons/checkboxes/radios/color/file pickers only need to keep their native activation keys (and
    // radio arrow navigation). Letter shortcuts such as M/F must still work after clicking a checkbox.
    if (key && NON_TEXT_INPUT_TYPES.has(type)) {
      if (key === ' ' || key === 'Enter' || key === 'Escape') return true
      return type === 'radio' && key.startsWith('Arrow')
    }
    return true
  }
  return tag === 'TEXTAREA' || tag === 'SELECT' || !!el.isContentEditable
}
