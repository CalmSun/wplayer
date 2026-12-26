/** Queue search/filter helpers shared by QueuePanel (pure, non-mutating). */
export interface QueueFilterItem { id: string; title: string; subtitle?: string; source?: string; kind?: string; album?: string | null }
export function queueSourceLabel(source?: string): string { return source === 'netease' ? '网易云' : source === 'bilibili' ? 'B站' : source === 'local' ? '本地' : (source || '未知') }

/** Filter queue items by keyword (title, subtitle, album, source label; case-insensitive). Empty query returns every item. */
export function filterQueue<T extends QueueFilterItem>(queue: readonly T[], query: string): { item: T; index: number }[] {
  const q = String(query ?? '').trim().toLowerCase()
  const rows = queue.map((item, index) => ({ item, index }))
  if (!q) return rows
  return rows.filter(({ item }) => [item.title, item.subtitle ?? '', item.album ?? '', queueSourceLabel(item.source)].some((s) => String(s).toLowerCase().includes(q)))
}

/** Move an item to play immediately after the current item (play-next). Returns the new index of the moved item, or -1 when invalid/no-op. */
export function moveAfterCurrent(queue: readonly QueueFilterItem[], index: number, currentIndex: number): number {
  if (index < 0 || index >= queue.length) return -1
  if (currentIndex < 0 || currentIndex >= queue.length || index === currentIndex) return -1
  // Current is the last item: appending after it leaves the order unchanged, so treat as a no-op.
  if (currentIndex >= queue.length - 1) return -1
  // Already immediately after the current item is a no-op for ordering (return its current index).
  if (index === currentIndex + 1) return index
  return currentIndex + 1
}

/** Destination index for the queue panel's "play next" action. Works even before playback starts (no current item -> queue head) and when the current item is last (wrap the chosen item to the queue head so it really becomes next). Returns -1 when no move is needed or possible. */
export function playNextDestination(queueLength: number, index: number, currentIndex: number): number {
  if (!Number.isInteger(queueLength) || !Number.isInteger(index) || queueLength <= 1 || index < 0 || index >= queueLength) return -1
  const cur = Number.isInteger(currentIndex) && currentIndex >= 0 && currentIndex < queueLength ? currentIndex : -1
  if (cur === -1) return index === 0 ? -1 : 0
  if (index === cur) return -1
  if (cur === queueLength - 1) return index === 0 ? -1 : 0
  if (index === cur + 1) return -1
  return cur + 1
}


/** Map a row position in the filtered queue list back to its real index in the full queue. Returns -1 when out of range. */
export function visibleRowToQueueIndex<T extends QueueFilterItem>(filtered: readonly { item: T; index: number }[], visibleRow: number): number {
  if (!Number.isInteger(visibleRow) || visibleRow < 0 || visibleRow >= filtered.length) return -1
  return filtered[visibleRow].index
}

/** Insertion index after the moved item has been removed from `from`; targets after the source shift left by one. */
export function adjustDestinationAfterRemoval(from: number, dest: number): number {
  return from < dest ? dest - 1 : dest
}

/** New index of the playing item after moving queue[from] to queue[to]; keeps the same item selected. */
export function movedCurrentIndex(from: number, to: number, currentIndex: number): number {
  if (from === to || currentIndex < 0) return currentIndex
  if (from === currentIndex) return to
  if (from < currentIndex && to >= currentIndex) return currentIndex - 1
  if (from > currentIndex && to <= currentIndex) return currentIndex + 1
  return currentIndex
}

/** Pure queue move preserving the exact playing item's index even when duplicate media ids appear in the queue. Returns null when the move is invalid or a no-op. */
export function moveQueueItem<T>(queue: readonly T[], from: number, to: number, currentIndex: number): { queue: T[]; currentIndex: number } | null {
  if (!Number.isInteger(from) || !Number.isInteger(to) || from < 0 || to < 0 || from >= queue.length || to >= queue.length || from === to) return null
  const next = [...queue]
  const [it] = next.splice(from, 1)
  next.splice(to, 0, it)
  return { queue: next, currentIndex: movedCurrentIndex(from, to, currentIndex) }
}

/** Pure play-next move built on playNextDestination + adjustDestinationAfterRemoval + movedCurrentIndex; preserves the exact playing item index with duplicate ids. */
export function moveQueueItemToPlayNext<T>(queue: readonly T[], from: number, currentIndex: number): { queue: T[]; currentIndex: number } | null {
  const dest = playNextDestination(queue.length, from, currentIndex)
  if (dest < 0) return null
  const insertAt = adjustDestinationAfterRemoval(from, dest)
  return moveQueueItem(queue, from, insertAt, currentIndex)
}

/** Pure queue removal returning the updated queue and the exact index of the still-playing item. */
export function removeFromQueueIndex<T>(queue: readonly T[], index: number, currentIndex: number): { queue: T[]; currentIndex: number } | null {
  if (!Number.isInteger(index) || index < 0 || index >= queue.length) return null
  const next = [...queue]
  next.splice(index, 1)
  let nextCurrent = currentIndex
  if (index < currentIndex) nextCurrent = currentIndex - 1
  else if (index === currentIndex) nextCurrent = Math.min(currentIndex, next.length - 1)
  return { queue: next, currentIndex: nextCurrent }
}

/** Real queue index of the adjacent visible row under an active filter (direction -1/+1), or -1 when that visible boundary is reached. */
export function visibleStepDestination<T>(filtered: readonly { item: T; index: number }[], visibleRow: number, direction: -1 | 1): number {
  if (!Number.isInteger(visibleRow) || visibleRow < 0 || visibleRow >= filtered.length) return -1
  const target = visibleRow + direction
  return target >= 0 && target < filtered.length ? filtered[target].index : -1
}

/** Real queue destination when dragging a visible filtered row onto another visible row; round-trips through the visible order so hidden rows stay in their relative slots. Returns -1 when the source/target is not a visible row or the move is a no-op. */
export function filteredDragDestination<T>(filtered: readonly { item: T; index: number }[], sourceRow: number, targetRow: number, queueLength = 0): number {
  if (!Number.isInteger(sourceRow) || !Number.isInteger(targetRow) || sourceRow < 0 || targetRow < 0 || sourceRow >= filtered.length || targetRow >= filtered.length || sourceRow === targetRow) return -1
  // `to` is the final index after the source has been removed. A queue of n items becomes n-1 items,
  // whose append slot is index n-1 (not n-2); moveQueueItem accepts that last position.
  const maxRealIndex = Number.isInteger(queueLength) && queueLength > 0 ? queueLength - 1 : Infinity
  const source = filtered[sourceRow].index
  const visible = filtered.map((r) => r.index)
  const [moved] = visible.splice(sourceRow, 1)
  visible.splice(targetRow, 0, moved)
  // After removing `source`, every visible real index greater than `source` shifts left by one.
  // Insert before the first remaining visible row (targetRow=0) or right after the preceding visible row.
  const neighbour = targetRow === 0 ? visible[1] : visible[targetRow - 1]
  if (neighbour === undefined) return -1
  const shifted = neighbour > source ? neighbour - 1 : neighbour
  return Math.max(0, Math.min(targetRow === 0 ? shifted : shifted + 1, maxRealIndex))
}
