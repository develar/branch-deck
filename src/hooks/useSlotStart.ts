import type { MenuItem } from "@/lib/menu"
import { stackReadinessKey } from "@/lib/whole-stack"
import type { BranchNextStep } from "@/presenters/next-step"
import { useLandRun } from "@/stores/safe-push"

/** The start of a subject of a slot that runs, which takes the slot whatever its step: of the whole stack of `wholeStack`, or of the branch */
export type SlotStart = { readonly wholeStack?: string } | null

/**
 * Which start of the subjects of a slot runs (`useLandRun`, `SlotAction`): of the whole stack of the root `root` first,
 * else of the branch `name`; "" leaves a subject out
 */
export function useSlotStart(name: string, root: string): SlotStart {
  const stack = useLandRun(root === "" ? "" : stackReadinessKey(root)) !== null
  const own = useLandRun(name) !== null
  return stack ? { wholeStack: root } : own ? {} : null
}

/** What a slot shows of its step: the item of its button, and the Request Review… whose popover holds its button */
export interface SlotItems {
  readonly button: MenuItem | null
  readonly requestReview: MenuItem | null
}

/**
 * The items of the slot of `step` (none: Patronus doesn't answer, `hidden`) while `running` runs: none of a wait, a
 * state the Status cell or the header says; Request Review… only while no start runs, which takes the slot
 */
export function slotItems(step: BranchNextStep | null, running: SlotStart): SlotItems {
  const item = step?.wait === null ? step.item : null
  const requestReview = running === null && step?.kind === "requestReview" && item?.disabled !== true ? item : null
  return { button: requestReview === null ? item : null, requestReview }
}
