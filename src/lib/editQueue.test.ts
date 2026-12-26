import { describe, expect, it } from 'vitest'
import { createEditQueue, saveBelongsToSession } from './editQueue'

const deferred = <T,>() => { let resolve!: (value: T) => void; let reject!: (reason?: unknown) => void; const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej }); return { promise, resolve, reject } }

describe('serialized custom playlist edits', () => {
  it('runs mutations one at a time in call order and returns each result to its caller', async () => {
    const q = createEditQueue(); const first = deferred<string>(); const second = deferred<string>(); const events: string[] = []
    const a = q.run(async () => { events.push('a:start'); const x = await first.promise; events.push('a:end'); return x })
    const b = q.run(async () => { events.push('b:start'); const x = await second.promise; events.push('b:end'); return x })
    expect(q.busy).toBe(true); expect(events).toEqual([])
    // Let the first queued microtask start. The second must wait for it to finish.
    await Promise.resolve(); await Promise.resolve(); expect(events).toEqual(['a:start'])
    first.resolve('one'); expect(await a).toBe('one'); await Promise.resolve(); await Promise.resolve(); expect(events).toEqual(['a:start', 'a:end', 'b:start'])
    second.resolve('two'); expect(await b).toBe('two'); expect(q.busy).toBe(false); expect(events).toEqual(['a:start', 'a:end', 'b:start', 'b:end'])
  })
  it('rolls back a rejected edit without blocking the next edit or producing an unhandled rejection', async () => {
    const q = createEditQueue(); const fail = q.run(async () => { throw new Error('rejected') })
    const next = q.run(async () => 'saved')
    await expect(fail).rejects.toThrow('rejected')
    expect(await next).toBe('saved'); expect(q.busy).toBe(false)
  })
})

describe('picker save session guard', () => {
  it('only lets the save from the currently open picker close it or clear busy state', () => {
    expect(saveBelongsToSession(1, 1, true)).toBe(true)
    // Closed and reopened while the first save was pending: its completion belongs to the old session.
    expect(saveBelongsToSession(1, 2, true)).toBe(false)
    expect(saveBelongsToSession(1, 1, false)).toBe(false)
  })
})
