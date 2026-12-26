/** Runtime account-session guards for the shared library store. */
export class RequestEpoch {
  private seq = 0
  /** Start a new request and return its token; all older tokens become stale. */
  next(): number { this.seq += 1; return this.seq }
  /** Invalidate every outstanding request without starting a new one. */
  bump(): void { this.seq += 1 }
  isCurrent(token: number): boolean { return token === this.seq }
}
