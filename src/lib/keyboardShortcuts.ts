/** Pure keyboard shortcut policy shared by the app shell and the video stage. */
export interface ShortcutKeyEvent {
  key: string
  ctrlKey?: boolean
  metaKey?: boolean
  altKey?: boolean
  shiftKey?: boolean
  isComposing?: boolean
}

/** Letter/space shortcuts apply only as unmodified key presses (Shift is allowed for uppercase keys). */
export function isUnmodifiedShortcut(e: ShortcutKeyEvent): boolean {
  return !e.ctrlKey && !e.metaKey && !e.altKey && !e.isComposing
}

export type VideoStageKeyAction = 'seek-forward' | 'seek-back' | 'volume-up' | 'volume-down' | 'toggle-danmaku'

/**
 * Resolve a stage-wide video shortcut. Shortcuts are live only while the video stage is actually visible;
 * a hidden background video must not react to keys meant for the page the user is browsing. Modified
 * arrows belong to the app-wide 10s seek / track switch shortcuts, so only plain arrows are consumed here.
 */
export function videoStageKeyAction(e: ShortcutKeyEvent, active: boolean): VideoStageKeyAction | null {
  if (!active || !isUnmodifiedShortcut(e)) return null
  switch (e.key) {
    case 'ArrowRight': return e.shiftKey ? null : 'seek-forward'
    case 'ArrowLeft': return e.shiftKey ? null : 'seek-back'
    case 'ArrowUp': return e.shiftKey ? null : 'volume-up'
    case 'ArrowDown': return e.shiftKey ? null : 'volume-down'
    case 'd': case 'D': return 'toggle-danmaku'
    default: return null
  }
}
