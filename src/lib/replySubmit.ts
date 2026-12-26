export interface ReplyKeyLike { key: string; isComposing?: boolean; keyCode?: number }

/** Enter confirms a form action only after IME composition has finished. keyCode 229 also marks IME processing. */
export function isPlainEnterSubmit(e: ReplyKeyLike | null | undefined): boolean {
  if (!e || e.key !== 'Enter' || e.isComposing || e.keyCode === 229) return false
  return true
}

/** Reply-specific name kept for the comment composer, backed by the same finished-IME Enter check. */
export const isReplySubmitKey = isPlainEnterSubmit

export interface ReplySendState { sending: boolean; draft: string; loggedIn: boolean; provider: string }

/** Classify a reply attempt so composition/in-flight retries never issue a second request. */
export function replySendDecision(state: ReplySendState): 'send' | 'login' | 'ignore' {
  if (state.sending || state.provider !== 'bilibili' || !state.draft.trim()) return 'ignore'
  return state.loggedIn ? 'send' : 'login'
}
