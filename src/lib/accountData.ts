/** Guards account-scoped NetEase data (liked songs, daily mix, playlists, profile) against stale responses
 * after an account switch or logout. Each begin(uid) invalidates every earlier request. */
export interface AccountDataToken { generation: number; uid: number }

export class AccountDataGate {
  private generation = 0
  private activeUid = 0

  begin(uid: number): AccountDataToken {
    this.generation += 1
    this.activeUid = uid
    return { generation: this.generation, uid }
  }

  /** Invalidate every in-flight request, e.g. on logout or account switch. */
  invalidate(): void {
    this.generation += 1
    this.activeUid = 0
  }

  isCurrent(token: AccountDataToken, currentUid: number): boolean {
    return Number.isInteger(token.generation) && Number.isInteger(token.uid) && token.uid > 0 && token.generation === this.generation && token.uid === this.activeUid && Number.isInteger(currentUid) && currentUid > 0 && token.uid === currentUid
  }
}

/** True when an account change must discard previously loaded account-scoped lists. */
export function accountChanged(prevUid: number | undefined | null, nextUid: number | undefined | null): boolean {
  return (prevUid || 0) !== (nextUid || 0)
}
