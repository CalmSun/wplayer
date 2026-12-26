/** Safely map a clicked lyric line to a playback position, bounded by what the current engine audio can actually play. */
export interface LyricJump {
  /** Requested non-negative playback position after manual lyric offset. */
  targetMs: number
  /** False when this target is outside the playable audio (for example a full-song lyric in a 30-second preview). */
  allowed: boolean
}

/**
 * A preview clip (or any shortened stream) may carry the complete song's timed lyrics. Seeking past the
 * engine's actual playable duration clamps to EOF and can auto-advance the queue, throwing away the track.
 * Keep such clicks local with an explanation instead of submitting a seek. When the engine duration is
 * unknown (0/NaN/Infinity), the click keeps its historical behaviour.
 */
export function lyricJumpTarget(lineStartMs: number, lyricOffsetMs: number, playableDurationMs: number): LyricJump {
  const start = Number.isFinite(lineStartMs) ? lineStartMs : 0
  const offset = Number.isFinite(lyricOffsetMs) ? lyricOffsetMs : 0
  const targetMs = Math.max(0, Math.round(start - offset))
  const duration = Number(playableDurationMs)
  const bounded = Number.isFinite(duration) && duration > 0
  return { targetMs, allowed: !bounded || targetMs < duration }
}
