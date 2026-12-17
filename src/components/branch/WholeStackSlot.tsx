import { GaplessAnchors, RequestReviewSlot, StepSlotFrame } from "@/components/branch/NextStepSlot"
import { slotItems, useSlotStart } from "@/hooks/useSlotStart"
import { useStackNextStep } from "@/hooks/useStackNextStep"
import { stackReadinessKey } from "@/lib/whole-stack"
import { useBranch, useStackBranch } from "@/stores/branch-sync"
import { useStackPullRequest } from "@/stores/pull-requests"
import { useSafePushAsk } from "@/stores/safe-push"

export interface WholeStackSlotProps {
  /** The root of the island's stack, which forks: its whole stack is its stack branch */
  root: string
  /** The last branch of its main line: while the stack lands in pieces, its Safe Push opens its popover here too */
  leaf: string
}

/**
 * The Safe Push slot of the header of a stack island whose stack forks: the next step of the whole stack
 * (`useStackNextStep`, the step of its stack branch `{prefix}/stack/<root>`), as the slot of a row renders a branch's:
 * "Safe Push · 7" (one robot lands every branch of it, side branches too; the hover says what), the restart of its
 * robot, "Create Pull Request of the Stack…", Request Review… of its pull request; a wait in it is a state, which the
 * header says beside the pull request of the stack (`StackWaitStatus`), never this slot; while its start runs, its steps
 * and Cancel whatever the step (`SlotAction`). Disabled with the
 * reason while its stack branch is not built ("The stack branch conflicts at …: the stack lands in pieces"). The popover
 * of its start opens here (`stack-header`), and so does the one of the Safe Push of the main line, which lands the stack
 * in pieces.
 */
export function WholeStackSlot({ root, leaf }: WholeStackSlotProps) {
  const next = useStackNextStep(root)
  const key = stackReadinessKey(root)
  const stackAsk = useSafePushAsk(key, "stack-header")
  const pieceAsk = useSafePushAsk(leaf, "stack-header")
  // a start of the whole stack runs: its steps show here, whatever the step
  const running = useSlotStart("", root)
  const rootBranch = useBranch(root)
  const stack = useStackBranch(root)
  const pullRequest = useStackPullRequest(root)
  const step = next?.leaf === null ? next.step : null
  if (rootBranch === undefined || (step === null && running === null)) {
    return null
  }
  const owner = { name: key, remoteStatus: stack?.remoteStatus ?? null }
  if (step?.kind === "hidden" && running === null) {
    // no step where Patronus doesn't answer; Request Review… of its pull request asks GitHub, from the "⋯": its anchor
    return pullRequest?.state !== "open" ? null : (
      <GaplessAnchors>
        <RequestReviewSlot owner={owner} pullRequest={pullRequest} step={null} />
      </GaplessAnchors>
    )
  }
  const shown = step?.kind === "hidden" ? null : step
  const { button, requestReview } = slotItems(shown, running)
  return (
    <StepSlotFrame branch={rootBranch} wholeStack={root} step={shown} running={running} button={button} placement="stack-header" showKeys={false} asks={[stackAsk ?? pieceAsk]}>
      <RequestReviewSlot owner={owner} pullRequest={pullRequest} step={requestReview} />
    </StepSlotFrame>
  )
}
