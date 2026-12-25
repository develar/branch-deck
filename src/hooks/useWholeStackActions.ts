import { withExits } from "@/hooks/exits"
import type { ActionSubject } from "@/hooks/subjectActions"
import {
  actionsOf,
  asStackItem,
  cancelWaitItems,
  copyMenuItem,
  copyNameItems,
  dryRunItem,
  getRequestReviewItemNow,
  landingStartItem,
  openPullRequestItemOf,
  patronusMenuItem,
  present,
  pullRequestSlotItems,
  startItem,
  withoutReviewItem,
} from "@/hooks/subjectActions"
import { getPushWithChildrenItem } from "@/hooks/useBranchContextActions"
import { getBranchNextStep, getRobotItems } from "@/hooks/useBranchNextStep"
import { EXIT_STARTS } from "@/hooks/useSafePush"
import type { StackNextStep } from "@/hooks/useStackNextStep"
import { getCreateStackPullRequestItem, getStackNextStep, wholeStackRestOf } from "@/hooks/useStackNextStep"
import type { ActionId, ActionState, PatronusPushMode, PullRequest } from "@/lib/bindings"
import { formatBranchCount } from "@/lib/branch"
import type { MenuItem, MenuItemGroups } from "@/lib/menu"
import { describeStart } from "@/lib/patronus"
import { describePushToBaseline, formatPushToBaselineLabel } from "@/lib/push-to-baseline"
import { openBranchReviewWindow, openWholeStackReviewWindow } from "@/lib/review-window"
import { describeOrphanedStackPullRequest, describeWholeStackLanding, formatWholeStack, stackReadinessKey } from "@/lib/whole-stack"
import type { ActionItem } from "@/presenters/actions"
import { presentStackAction } from "@/presenters/actions"
import { NO_NEXT_STEP } from "@/presenters/next-step"
import type { OperationWords } from "@/presenters/operations"
import { branchSyncStore, getLandedState, getStackBranch, isForkingRoot, mainLineOf } from "@/stores/branch-sync"
import { requestReveal } from "@/stores/commit-move"
import { getOperationWords } from "@/stores/indicators"
import { openInline } from "@/stores/inline-row-action"
import { getStackRobot } from "@/stores/patronus"
import { getStackPullRequest } from "@/stores/pull-requests"
import { requestRemoteCommits } from "@/stores/remote-commits"
import { getFullStackBranchName } from "@/stores/repository"
import { getReadinessTarget } from "@/stores/review-readiness"

/** Where the actions of the whole stack render */
export interface WholeStackMenuOptions {
  /**
   * Push with Children of the root (`getPushWithChildrenItem`): in the "⋯" of the island; the root's own menu has it
   * beside its push
   */
  readonly withPush: boolean
  /**
   * The Safe Push of the last branch of the main line while the sync didn't build the stack branch, so the stack lands in
   * pieces (`getStackNotBuilt`): in the "⋯" of the island, at its header; the root's menu has the branches' rows
   */
  readonly landInPieces?: boolean
}

/** The whole stack of `root` as the menus build the actions it has as a branch does (`ActionSubject`) */
function stackSubject(root: string, next: StackNextStep | null = getStackNextStep(root)): ActionSubject {
  const key = stackReadinessKey(root)
  return {
    key,
    approvalsOf: next?.leaf ?? key,
    step: next?.step ?? NO_NEXT_STEP,
    pullRequest: getStackPullRequest(root),
    item: (id, item, step) => stackItem(root, id, item, step),
  }
}

/**
 * The actions of the whole stack of `root`, one list for every surface that shows them (the "⋯" of the stack island,
 * the "Whole Stack" section of the menu of each of its branches, so their previews too), in groups:
 * - its landing: "Safe Push Whole Stack" and "Dry Run Whole Stack" (`getWholeStackStartItems`), in the island while the
 *   stack branch is not built the Safe Push of the main line (`landInPieces`), what cancels a wait, "Patronus ›" with
 *   the rarer starts of a branch;
 * - its pull request: "Open Pull Request #12" and, while it is open, "Request Review…" of it (the code owners of the
 *   whole stack, its stack branch pushed first; the popover at the header of the island, else at the root's row), or
 *   "Create Pull Request of the Stack…" (its stack branch `{prefix}/stack/<root>` into the baseline; disabled with the
 *   reason while the sync didn't build it); one that no longer matches the stack (`describeOrphanedStackPullRequest`) says
 *   so and offers "Close Pull Request #12…", asked in the root's row, never closed by itself; Push with Children of the
 *   root (`withPush`); "Review Whole Stack": the review window of the stack branch; of a straight chain, which has none,
 *   the review of its last branch from the root; the actions of the robot of the whole stack (`getRobotActions`: restart,
 *   cancel, the prompt, Patronus, its pull request unless it is the stack's);
 * - "Copy ›": the names of the stack branch and the link of its pull request.
 * Empty for a branch that heads no stack.
 */
export function getWholeStackMenu(root: string, options: WholeStackMenuOptions): MenuItemGroups {
  const next = getStackNextStep(root)
  const subject = stackSubject(root, next)
  const { pullRequest } = subject
  const landing = present(
    ...getWholeStackStartItems(root, next),
    options.landInPieces === true ? getLandInPiecesItem(root) : null,
    ...cancelWaitItems(subject),
    patronusMenuItem(subject, []),
  )

  const orphaned = describeOrphanedStackPullRequest(root, pullRequest, actionsOf(subject.key), getLandedState(root))
  // the code owners of the whole stack, its stack branch pushed first: the step of the whole stack when it is the one (it
  // says whose approval is missing, or that nobody of a group can approve); one that no longer matches the stack is closed
  const stepItem = next?.leaf === null && next.step.kind === "requestReview" ? next.step.item : null
  const requestReview = orphaned === null ? (stepItem ?? getRequestReviewItemNow(subject.key)) : null
  const review = present(
    ...pullRequestSlotItems(orphaned === null ? getCreateStackPullRequestItem(root) : null, getOpenStackPullRequestItem(root, pullRequest, orphaned)),
    requestReview,
    orphaned === null || pullRequest === undefined ? null : getCloseStackPullRequestItem(root, pullRequest.number, orphaned),
    options.withPush ? getPushWithChildrenItem(root) : null,
    stackItem(root, "review-remote-commits", {
      description: `The remote branch of ${formatWholeStack(root)} has commits the stack lacks: shows them, with the push that replaces them`,
      onSelect: () => requestRemoteCommits({ key: subject.key }),
    }),
    getWholeStackReviewItem(root),
  )
  const robot = getStackRobot(root)
  if (robot !== undefined) {
    // its pull request is the stack's one, which "Open Pull Request #12" already opens
    review.push(...getRobotItems(robot).filter(item => item.id !== "open-robot-pull-request" || robot.pullRequest?.url !== pullRequest?.url))
  }

  const groups = [landing, review, present(getCopyStackItem(root, pullRequest))].map(group => group.map(asStackItem)).filter(group => group.length > 0)
  return withExits(groups, subject.key, EXIT_STARTS)
}

/** `getWholeStackMenu` as one list, for a surface that groups them itself */
export function getWholeStackMenuItems(root: string, options: WholeStackMenuOptions): MenuItem[] {
  return getWholeStackMenu(root, options).flat()
}

/** "Open Pull Request #12" of the whole stack, its hover what it is of, or why it no longer matches the stack (`orphaned`) */
function getOpenStackPullRequestItem(root: string, pullRequest: PullRequest | undefined, orphaned: string | null): MenuItem | null {
  if (pullRequest === undefined) {
    return null
  }
  const open = openPullRequestItemOf(pullRequest)
  const words = pullRequest.state === "merged" ? `#${pullRequest.number} is merged` : `The pull request of ${formatWholeStack(root)}`
  return stackItem(root, "open-pull-request", { label: open.label, description: orphaned ?? open.description ?? words, onSelect: open.onSelect })
}

/**
 * "Copy ›" of the whole stack: the names of its stack branch, `user/stack/air` and `stack/air`, disabled with why while
 * no sync built it yet, and the link of its pull request; null for a straight chain, whose last branch is the stack
 */
function getCopyStackItem(root: string, pullRequest: PullRequest | undefined): MenuItem | null {
  const stack = getStackBranch(root)
  if (stack === undefined || !isForkingRoot(branchSyncStore.getState(), root)) {
    return copyMenuItem([], pullRequest)
  }
  const names = copyNameItems({ full: getFullStackBranchName(root), short: `stack/${root}` })
  const missing = stack.tip === null ? `No sync built the stack branch of ${formatWholeStack(root)} yet` : null
  return copyMenuItem(missing === null ? names : names.map(item => ({ ...item, disabled: true, description: missing })), pullRequest)
}

/** "Safe Push Without Review…" of the whole stack (`withoutReviewItem`) for the footer of its pull request dialog; a component passes the step it subscribed to */
export function getStackSafePushWithoutReviewItem(root: string, next?: StackNextStep | null): MenuItem | null {
  return withoutReviewItem(stackSubject(root, next))
}

/** The action of the close of a stack's pull request, whose words name the operation it runs as (`useOperationWords`) */
export const CLOSE_STACK_PULL_REQUEST: readonly ActionId[] = ["close-stack-pull-request"]

/**
 * "Close Pull Request #12…" of the pull request `number` of the whole stack of `root` that no longer matches the stack
 * (`orphaned`, its words, `describeOrphanedStackPullRequest`): the confirmation opens in the root's row (`before` closes
 * an open preview first), the pull request is never closed by itself. Offered and disabled as Rust decides it
 * (`close-stack-pull-request`: on the frame of an earlier run it waits for the first sync, a close that runs holds it);
 * null while Rust doesn't offer it. The menus of the whole stack and the buttons of the island header and of the root's
 * preview render it (a component passes the actions and the words of the operations it subscribed to, `useRowPart`,
 * `useOperationWords`)
 */
export function getCloseStackPullRequestItem(
  root: string,
  number: number,
  orphaned: string,
  actions: readonly ActionState[] | undefined = actionsOf(stackReadinessKey(root)),
  words: OperationWords = getOperationWords(),
  before?: () => void,
): MenuItem | null {
  const onSelect = () => {
    before?.()
    requestReveal({ branchName: root, commitIds: [] })
    openInline("close-stack-pull-request", root)
  }
  return presentStackAction(actions, "close-stack-pull-request", { label: `Close Pull Request #${number}…`, description: orphaned, onSelect }, { ...words, subject: root })
}

/** The item of the action `id` of the whole stack of `root` as Rust offers it; null while it doesn't */
function stackItem(root: string, id: ActionId, item: ActionItem, step?: string | null): MenuItem | null {
  return presentStackAction(actionsOf(stackReadinessKey(root)), id, item, { ...getOperationWords(), subject: root, ...(step !== undefined && { step }) })
}

/**
 * "Safe Push Whole Stack" and "Dry Run Whole Stack": the start of the whole stack (`requestSafePush` of its key,
 * `stackReadinessKey`), from its stack branch while the stack forks, of the last branch of a straight chain otherwise;
 * at the header of its island, else at the root's row. Offered as Rust decides them of the whole stack (none off Patronus),
 * disabled with the reasons of the next step of the whole stack (`next`, `getStackNextStep`: its stack branch not built,
 * a robot of a branch of it, its approvals). The menus of the whole stack and the Safe Push popover of a branch of it
 * render them (a component passes the step it subscribed to, `useStackNextStep`).
 */
export function getWholeStackStartItems(root: string, next: StackNextStep | null = getStackNextStep(root)): MenuItem[] {
  const leaf = next?.leaf ?? null
  const target = getReadinessTarget()
  const rest = leaf === null ? wholeStackRestOf(root) : null
  const count = rest?.members.length ?? mainLineOf(branchSyncStore.getState(), root).length
  // of a straight chain its last branch lands the whole stack
  const lands = (mode: PatronusPushMode): string =>
    rest === null ? describeStart(mode, leaf ?? root, count, target) : describeWholeStackLanding(rest.members, rest.commitCount, target, mode, rest.landed)
  const subject = stackSubject(root, next)
  return present(
    landingStartItem(subject, {
      safePush: { description: lands("rebaseAutosquash") },
      pushToBaseline: {
        label: formatPushToBaselineLabel(target, count),
        description:
          rest === null
            ? describePushToBaseline(leaf ?? root, count, target)
            : describeWholeStackLanding(rest.members, rest.commitCount, target, "rebaseAutosquash", rest.landed, true),
      },
    }),
    dryRunItem(subject, { description: lands("dryRun") }),
  )
}

/**
 * "Safe Push deploy": while the sync didn't build the stack branch of a stack that forks, the stack lands in pieces, the
 * Safe Push of the last branch of its main line the first, its popover at the island's header; as Rust offers it,
 * disabled with the reason of the next step of that branch; null otherwise
 */
function getLandInPiecesItem(root: string): MenuItem | null {
  const stack = getStackBranch(root)
  const mainLine = mainLineOf(branchSyncStore.getState(), root)
  const leaf = mainLine.at(-1)
  if (stack === undefined || leaf === undefined) {
    return null
  }
  const piece: ActionSubject = { ...stackSubject(root), key: leaf }
  return startItem(
    piece,
    "safe-push-main-line",
    { placement: "stack-header" },
    {
      label: `Safe Push ${leaf}`,
      description: `Lands the stack in pieces, its main line first: ${mainLine.length} of ${formatBranchCount(stack.members.length)} into ${getReadinessTarget()} in one Safe Push`,
    },
    (getBranchNextStep(leaf) ?? NO_NEXT_STEP).safePushBlocker,
  )
}

/**
 * "Review Whole Stack", as Rust offers it of the whole stack: the review window of the stack branch of a stack that forks
 * (one part, every commit of the stack), disabled while the sync didn't build it; of a straight chain, the review of its
 * last branch from the root (`range: "all"`), which holds them all, disabled as that branch's review; null for a branch
 * that heads no stack
 */
function getWholeStackReviewItem(root: string): MenuItem | null {
  const mainLine = mainLineOf(branchSyncStore.getState(), root)
  const leaf = mainLine.at(-1) ?? root
  const forks = isForkingRoot(branchSyncStore.getState(), root)
  return stackItem(root, "review-changes", {
    description: forks
      ? `The diff of every commit of ${formatWholeStack(root)}, in a window`
      : `The diff of ${formatBranchCount(mainLine.length)} from ${root} to ${leaf}, the files of each code owner, in a window`,
    onSelect: () => void (forks ? openWholeStackReviewWindow(root) : openBranchReviewWindow(leaf, { range: "all" })),
  })
}
