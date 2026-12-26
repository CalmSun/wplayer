/** Danmaku keyword/text blocking rules shared by the Canvas renderer and the libmpv/libass ASS builder. */

/** Maximum number of block rules kept (older/extra entries are ignored beyond this). */
export const MAX_DANMAKU_BLOCK_RULES = 64
/** Maximum length of a single rule in characters (longer input is trimmed). */
export const MAX_DANMAKU_BLOCK_RULE_LENGTH = 40

/** Parse user input (one rule per line, also accepts comma/semicolon/Chinese comma/semicolon separators),
 *  trim whitespace, drop empty entries, de-duplicate case-insensitively and cap the count/length. */
export function parseDanmakuBlockRules(input: string | string[] | null | undefined): string[] {
  const raw = Array.isArray(input) ? input.filter((x): x is string => typeof x === 'string').join('\n') : (typeof input === 'string' ? input : '')
  const parts = raw.split(/[\n\r,，;；]+/)
  const out: string[] = []; const seen = new Set<string>()
  for (const p of parts) {
    const t = p.trim().slice(0, MAX_DANMAKU_BLOCK_RULE_LENGTH)
    if (!t) continue
    const k = t.toLowerCase()
    if (seen.has(k)) continue
    seen.add(k); out.push(t)
    if (out.length >= MAX_DANMAKU_BLOCK_RULES) break
  }
  return out
}

/** True when the danmaku text matches any block rule (case-insensitive substring match). */
export function isDanmakuBlocked(text: string, rules: readonly string[] | undefined | null): boolean {
  if (!rules || !rules.length) return false
  const lc = String(text ?? '').toLowerCase()
  for (const r of rules) { if (typeof r === 'string') { const k = r.trim().toLowerCase(); if (k && lc.includes(k)) return true } }
  return false
}

/** Count how many entries in a list would be hidden by the given rules (for status display in tests/UI). */
export function countBlockedDanmaku<T extends { text: string }>(list: readonly T[], rules: readonly string[] | undefined | null): number {
  if (!rules || !rules.length) return 0
  let n = 0; for (const d of list) if (isDanmakuBlocked(d.text, rules)) n++
  return n
}

/** Remove one exact rule (case-insensitive) while keeping the remaining order and duplicates-free input. */
export function removeDanmakuBlockRule(rules: readonly string[], rule: string): string[] {
  const target = typeof rule === 'string' ? rule.trim().toLowerCase() : ''
  if (!target) return [...rules]
  return rules.filter((r) => typeof r === 'string' && r.trim().toLowerCase() !== target)
}

/** One-click disable all rules without discarding the user's saved rule list. */
export function suspendDanmakuBlockRules(rules: readonly string[]): { active: string[]; suspended: string[] } {
  return { active: [], suspended: [...rules] }
}

/** Restore previously suspended rules, still capped/deduplicated by the shared parser. */
export function restoreDanmakuBlockRules(suspended: readonly string[], current: readonly string[] = []): string[] {
  return parseDanmakuBlockRules([...suspended, ...current])
}

/** Storage key for temporarily suspended keyword rules so they survive switching videos or reopening the stage. */
export const DANMAKU_SUSPENDED_RULES_KEY = 'wplayer.danmakuSuspendedRules.v1'

/** Parse persisted suspended rules; anything malformed or oversized is sanitised through the shared parser. */
export function parseSuspendedDanmakuRules(raw: unknown): string[] {
  const onlyStrings = (list: unknown[]): string[] => parseDanmakuBlockRules(list.filter((x): x is string => typeof x === 'string'))
  if (Array.isArray(raw)) return onlyStrings(raw)
  if (typeof raw === 'string') {
    try { const parsed = JSON.parse(raw); return Array.isArray(parsed) ? onlyStrings(parsed) : [] } catch { return [] }
  }
  return []
}

/** Read suspended rules from localStorage safely; missing/corrupt data yields an empty list. */
export function readSuspendedDanmakuRules(storage?: Pick<Storage, 'getItem'>): string[] {
  try { return parseSuspendedDanmakuRules((storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined))?.getItem(DANMAKU_SUSPENDED_RULES_KEY)) } catch { return [] }
}

/** Persist suspended rules; an empty list removes the stored key so no stale rules linger. */
export function saveSuspendedDanmakuRules(rules: readonly string[], storage?: Pick<Storage, 'setItem' | 'removeItem'>): void {
  const store = storage ?? (typeof localStorage !== 'undefined' ? localStorage : undefined)
  if (!store) return
  try {
    const clean = parseDanmakuBlockRules([...rules])
    if (!clean.length) { store.removeItem(DANMAKU_SUSPENDED_RULES_KEY); return }
    store.setItem(DANMAKU_SUSPENDED_RULES_KEY, JSON.stringify(clean))
  } catch { /* quota or unavailable storage: in-memory state still works */ }
}
