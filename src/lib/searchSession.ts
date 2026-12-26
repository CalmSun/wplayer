/** A token for one online search. Only the newest token may update the palette. */
export interface SearchToken { generation: number; query: string }

/**
 * Guards asynchronous palette searches against out-of-order responses.
 * Invalidating (input cleared, palette closed, a newer keyword typed) makes every older token stale,
 * so its eventual success or failure cannot update results, loading or error state.
 */
export class LatestSearchGate {
  private generation = 0
  private activeQuery = ''

  begin(query: string): SearchToken {
    this.generation += 1
    this.activeQuery = query
    return { generation: this.generation, query }
  }

  invalidate(): void {
    this.generation += 1
    this.activeQuery = ''
  }

  isCurrent(token: SearchToken): boolean {
    return token.generation === this.generation && token.query === this.activeQuery
  }
}

/** Explain partial or complete online failures without hiding results from available sources. */
export function remoteSearchNotice(songsFailed: boolean, videosFailed: boolean): string {
  if (songsFailed && videosFailed) return '在线搜索暂时不可用，已显示本地结果'
  if (songsFailed) return '网易云音乐搜索失败，仅显示其它可用来源的结果'
  if (videosFailed) return '哔哩哔哩搜索失败，仅显示其它可用来源的结果'
  return ''
}
