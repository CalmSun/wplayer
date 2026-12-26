/** Accessible labels for the bottom bar's shuffle and repeat mode buttons. Pure, state-driven. */
export type PlaybackRepeat = 'off' | 'all' | 'one'

export interface ShuffleControlState {
  pressed: boolean
  /** Hover tooltip describing the current state and what clicking does next. */
  title: string
  /** Stable accessible name carrying the current on/off state. */
  label: string
}

export interface RepeatControlState {
  pressed: boolean
  title: string
  label: string
}

export function shuffleControlState(on: boolean): ShuffleControlState {
  return on
    ? { pressed: true, title: '随机播放：已开启（点击关闭）', label: '随机播放，已开启' }
    : { pressed: false, title: '随机播放：已关闭（点击开启）', label: '随机播放，已关闭' }
}

/** The three real repeat modes; `off` must never be labelled as if looping were enabled. */
export function repeatControlState(mode: PlaybackRepeat): RepeatControlState {
  if (mode === 'all') return { pressed: true, title: '列表循环：已开启（点击切换为单曲循环）', label: '播放循环，列表循环' }
  if (mode === 'one') return { pressed: true, title: '单曲循环：已开启（点击关闭循环）', label: '播放循环，单曲循环' }
  return { pressed: false, title: '循环播放：已关闭（点击开启列表循环）', label: '播放循环，已关闭' }
}
