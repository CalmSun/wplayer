/** Pure state update for the two-click confirmation on settings dangerous actions. */
export interface ConfirmState { pending: boolean }
export function confirmFirstClick(state: ConfirmState): ConfirmState { return { pending: true } }
export function confirmCancel(state: ConfirmState): ConfirmState { return { pending: false } }
/** Reset pending confirmation if the action target disappears (e.g. last bookmark removed elsewhere). */
export function confirmOnTargetCount(state: ConfirmState, count: number): ConfirmState { return count > 0 ? state : { pending: false } }
