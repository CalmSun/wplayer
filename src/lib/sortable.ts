import { computed, onBeforeUnmount, ref } from 'vue'
import { Play } from 'lucide-vue-next'
import type { MediaItem } from '@/api'

/**
 * Final index for moving `source` when the pointer targets `target` before/after its midpoint.
 * The slot is first measured against the original rows, then shifted left when the source sat before it.
 * Returns null for an invalid coordinate or a drop that leaves the item where it started.
 */
export function sortableDropIndex(source: number, target: number, afterTarget: boolean): number | null {
  if (!Number.isInteger(source) || !Number.isInteger(target) || source < 0 || target < 0) return null
  const slot = target + (afterTarget ? 1 : 0)
  const destination = slot > source ? slot - 1 : slot
  return destination === source ? null : destination
}

// UI-only state; persisted by the playlist backend on reorder.
export function createSortable<T>(options: { count: () => number; move: (from: number, to: number) => void; itemKey?: (item: T) => string }) {
  const dragging = ref(-1), over = ref(-1), overAfter = ref(false)
  let pointer: number | null = null
  let from = -1, target = -1, after = false
  const list = ref<HTMLElement | null>(null)
  function rows() { return Array.from(list.value?.querySelectorAll<HTMLElement>('[data-sort-row]') ?? []) }
  function findAt(y: number): number {
    const bounds = rows().map((r) => r.getBoundingClientRect())
    for (let i = 0; i < bounds.length; i++) if (y >= bounds[i].top && y <= bounds[i].bottom) return i
    let near = -1, dist = Infinity; bounds.forEach((r, i) => { const d = y < r.top ? r.top - y : y - r.bottom; if (d < dist) { near = i; dist = d } })
    return near
  }
  function moveEvent(e: PointerEvent) {
    if (pointer !== e.pointerId || from < 0) return
    const r = rows()[from]?.getBoundingClientRect()
    if (!r) return
    const to = findAt(e.clientY)
    if (to < 0) return
    const rTo = rows()[to]?.getBoundingClientRect()
    if (!rTo) return
    // The lower half of the hovered row always means insert-after, regardless of drag direction.
    const putsAfter = e.clientY > rTo.top + rTo.height / 2
    over.value = to; overAfter.value = putsAfter
    const l = list.value
    if (l) { const lr = l.getBoundingClientRect(); if (e.clientY < lr.top + 46) l.scrollTop -= 10; else if (e.clientY > lr.bottom - 46) l.scrollTop += 10 }
  }
  function finish(e?: PointerEvent, commit = true) {
    if (e && pointer !== e.pointerId) return
    const fromIdx = from; let toIdx = over.value
    const source = fromIdx, dest = toIdx
    if (commit && source >= 0 && dest >= 0) {
      const finalIndex = sortableDropIndex(source, dest, overAfter.value)
      if (finalIndex !== null) options.move(source, finalIndex)
    }
    pointer = null; from = -1; target = -1; dragging.value = -1; over.value = -1; overAfter.value = false
    window.removeEventListener('pointermove', moveEvent); window.removeEventListener('pointerup', onUp); window.removeEventListener('pointercancel', onCancel)
  }
  function onUp(e: PointerEvent) { finish(e, true) }
  function onCancel(e: PointerEvent) { finish(e, false) }
  function start(i: number, e: PointerEvent) {
    if (e.button !== 0 || from >= 0) return
    e.preventDefault(); e.stopPropagation(); pointer = e.pointerId; from = i; target = i
    dragging.value = i; over.value = i; overAfter.value = false
    window.addEventListener('pointermove', moveEvent, { passive: true }); window.addEventListener('pointerup', onUp); window.addEventListener('pointercancel', onCancel)
  }
  onBeforeUnmount(() => finish(undefined, false))
  // Programmatic moves (e.g. the up/down buttons) can end an active pointer drag cleanly.
  return { dragging, over, overAfter, list, start, finish: () => finish(undefined, false) }
}
