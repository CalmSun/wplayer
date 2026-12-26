/** Tiny synchronous serializer for UI mutations on one custom playlist. */
export interface EditQueue {
  /** Run after all previously queued edits settle. Rejections are returned to the caller, never left unhandled. */
  run<T>(work: () => Promise<T>): Promise<T>
  readonly busy: boolean
}

export function createEditQueue(): EditQueue {
  let tail: Promise<void> = Promise.resolve()
  let pending = 0
  return {
    get busy() { return pending > 0 },
    run<T>(work: () => Promise<T>): Promise<T> {
      pending += 1
      // Count completion on the caller-facing chain so busy is already false when its await resumes.
      // Run on a settled chain too, even when a prior edit rejects: one failure must not poison the queue.
      const result = tail.then(work).finally(() => { pending -= 1 })
      tail = result.then(() => undefined, () => undefined)
      return result
    },
  }
}

/**
 * Decide how a picker add should settle relative to the picker instance that started it.
 * A save started for an earlier open must not clear the busy flag of a newer open or close it.
 */
export function saveBelongsToSession(startSession: number, currentSession: number, pickerOpen: boolean): boolean {
  return pickerOpen && startSession === currentSession
}
