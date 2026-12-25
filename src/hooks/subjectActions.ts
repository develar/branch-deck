import { CopyIcon, LinkIcon, ShieldEllipsisIcon } from "lucide-react"
import type { SafePushRequest } from "@/hooks/useSafePush"
import { requestSafePush } from "@/hooks/useSafePush"
import { cancelAutoMerge } from "@/lib/auto-merge-news"
import type { ActionId, ActionState, PullRequest } from "@/lib/bindings"
import { copyText } from "@/lib/clipboard"
import type { MenuItem } from "@/lib/menu"
import { stackItemId } from "@/lib/menu"
import { openPullRequest } from "@/lib/pull-request"
import { cancelSafePushWhenApproved } from "@/lib/safe-push-when-approved"
import { getRowPart } from "@/model/store"
import type { ActionItem } from "@/presenters/actions"
import { ACTION_LOOKS } from "@/presenters/actions"
import type { BranchNextStep } from "@/presenters/next-step"
import { getRequestReviewItem } from "@/presenters/review"
import { getOpenPullRequest } from "@/stores/branch-sync"
import { closeCreatePullRequestDialog } from "@/stores/create-pull-request-dialog"
import { getOperationWords } from "@/stores/indicators"
import { getSelectedRepositoryPath } from "@/stores/repository"
import { openRequestReview } from "@/stores/request-review-popover"
import { recheckReviewReadiness } from "@/stores/review-readiness"

/*
 * The actions a branch and a whole stack both have (`ActionId`, one id of both): the starts of its landing, its pull
 * request, the review of it and the copies. Their menus (`getBranchContextMenuItems`, `getWholeStackMenuItems`) give the
 * subject and the words that differ, so an action added here is in both; a test asserts that a menu shows every action
 * Rust offers its subject (`subjectActions.test.ts`).
 */

/** A branch or a whole stack, as its menu builds the actions both have */
export interface ActionSubject {
  /** Its key in the view, of its start and of its popovers: the branch, or `stack:<root>` (`stackReadinessKey`) */
  readonly key: string
  /** The subject whose approvals its start counts: the last branch of a straight chain, itself otherwise */
  readonly approvalsOf: string
  readonly step: BranchNextStep
  readonly pullRequest: PullRequest | undefined
  /** The item of an action as Rust offers it, null while it doesn't; `step` the words of a reason of its next step */
  readonly item: (id: ActionId, item: ActionItem, step?: string | null) => MenuItem | null
}

/** The actions Rust offers of the subject `key` now (`RepositoryView.actions`: a branch, `stack:<root>`, `robot:<id>`) */
export function actionsOf(key: string): readonly ActionState[] | undefined {
  return getRowPart(key, "actions")
}

/** The items that are there, in order */
export function present(...items: (MenuItem | null)[]): MenuItem[] {
  return items.filter(item => item !== null)
}

/**
 * A start of the next step of a subject (Safe Push, Dry Run, its rarer forms): Rust's availability, and what runs on the
 * row over it, which the presented step's reason says already (`step`, `presentNextStep`)
 */
function withStepReason(item: MenuItem | null, step: string | null): MenuItem | null {
  return item === null || step === null || item.disabled === true ? item : { ...item, disabled: true, description: step }
}

/** The start `id` of `subject`, asked as `request`, disabled with `blocker`, the reason of its next step */
export function startItem(subject: ActionSubject, id: ActionId, request: Partial<SafePushRequest>, item: Omit<ActionItem, "onSelect">, blocker: string | null): MenuItem | null {
  const onSelect = () => void requestSafePush(subject.key, { mode: "rebaseAutosquash", via: "click", ...request })
  return withStepReason(subject.item(id, { ...item, onSelect }, blocker), blocker)
}

/** The words of the start of a subject on the route of a push and of a robot; a merge is named as its step names it */
export interface StartWords {
  readonly safePush: Omit<ActionItem, "onSelect">
  readonly pushToBaseline: Omit<ActionItem, "onSelect">
}

/**
 * The start of the landing of a subject by the route of the repository, which Rust offers one of: "Push to master" where
 * the copy is pushed into the target, "Merge #7" where GitHub merges the pull request, "Safe Push" of the robot
 */
export function landingStartItem(subject: ActionSubject, words: StartWords): MenuItem | null {
  const blocker = subject.step.safePushBlocker
  const merge = subject.step.item?.id === "merge-pull-request" ? subject.step.item : null
  return (
    startItem(subject, "push-to-baseline", {}, words.pushToBaseline, blocker) ??
    startItem(
      subject,
      "merge-pull-request",
      {},
      { label: merge?.label ?? ACTION_LOOKS["merge-pull-request"].label, ...(merge?.description !== undefined && { description: merge.description }) },
      blocker,
    ) ??
    startItem(subject, "safe-push", {}, words.safePush, blocker)
  )
}

/** "Dry Run" of a subject, disabled with the reason of its next step */
export function dryRunItem(subject: ActionSubject, words: Omit<ActionItem, "onSelect">): MenuItem | null {
  return startItem(subject, "dry-run", { mode: "dryRun" }, words, subject.step.dryRunBlocker)
}

/**
 * What a subject waits for without a robot, taken back: Cancel Auto-Merge while GitHub merges its pull request once the
 * checks pass, Cancel Safe Push When Approved of a marked one, while Rust offers them
 */
export function cancelWaitItems(subject: ActionSubject): MenuItem[] {
  const { key, pullRequest } = subject
  if (pullRequest === undefined) {
    return []
  }
  const { number } = pullRequest
  return present(
    subject.item("cancel-auto-merge", { onSelect: () => void cancelAutoMerge(getSelectedRepositoryPath(), number, key) }),
    subject.item("cancel-safe-push-when-approved", {
      description: `An approval of #${number} starts no Safe Push by itself any more`,
      onSelect: () => void cancelSafePushWhenApproved(getSelectedRepositoryPath(), number, key),
    }),
  )
}

/**
 * "Safe Push Without Review…" of a subject whose approvals are missing (rows 7 to 10, beside an open pull request
 * through the API, and 11 while GitHub doesn't list the pull requests): the popover of its Safe Push with a merge profile
 * that skips the code-owner review, as Rust offers it, from the footer of the pull request dialog (which it closes) and
 * from "Patronus ›" of the menu; null on any other step
 */
export function withoutReviewItem(subject: ActionSubject): MenuItem | null {
  const blocker = subject.step.withoutReview?.blocker ?? null
  const item = subject.item(
    "safe-push-without-review",
    {
      description: "Starts the Safe Push with a merge profile that skips the code-owner review, such as Broad Change",
      onSelect: () => {
        closeCreatePullRequestDialog()
        void requestSafePush(subject.key, { mode: "rebaseAutosquash", via: "click", bypassReview: true })
      },
    },
    blocker,
  )
  return withStepReason(item, blocker)
}

/**
 * "Patronus ›", the rarer starts beside "Safe Push" (S), each as Rust offers it (`domain_policy::actions`, the reasons of
 * the next step): "Safe Push With Profile…" always opens the popover at the slot, its profile to choose (beside an open
 * pull request a profile starts through the API, the default checks from its comment; while the Safe Push runs on the
 * commit another profile replaces it, cancels it first); while the approvals are missing "Safe Push Without Review…", the
 * way out of the disabled one, and the opt-in Safe Push When Approved; `own`, the items only this subject has; "Check
 * Approvals Again" asks for the approvals that count anew. None off Patronus
 */
export function patronusMenuItem(subject: ActionSubject, own: readonly (MenuItem | null)[]): MenuItem | null {
  const { step } = subject
  // the Safe Push running on the commit holds no profile back: one the user chooses replaces it, as Rust offers it
  const replaces = step.runsOnCommit !== null
  const children = present(
    startItem(
      subject,
      "safe-push-with-profile",
      { via: "key", choosesProfile: true },
      {
        description: replaces
          ? "Restarts the running Safe Push with another merge profile: cancels it first"
          : "Chooses the merge profile of the Safe Push, which decides its checks",
      },
      replaces ? null : step.safePushBlocker,
    ),
    withoutReviewItem(subject),
    // the opt-in of another team's approval: the app starts the Safe Push once a new approval arrives, whoever gives it
    startItem(
      subject,
      "safe-push-when-approved",
      { whenApproved: true },
      { description: "Opens the pull request (or marks the open one): the Safe Push starts by itself once its approvals arrive" },
      null,
    ),
    ...own,
    subject.item("check-approvals", {
      description: "Reads the reviews of the pull request from GitHub and asks Patronus whose approvals count",
      onSelect: () => void recheckReviewReadiness(subject.approvalsOf),
    }),
  )
  return children.length === 0 ? null : { id: "patronus", label: "Patronus", icon: ShieldEllipsisIcon, onSelect: () => {}, children }
}

/** The place "Create Pull Request…" and "Open Pull Request #7" of a live one share in a menu (`MenuItem.slot`) */
const PULL_REQUEST_SLOT = "pull-request"

/**
 * The slot of the pull request of a subject: Create where Rust offers it, then Open of the one it has. A live pull
 * request takes the place of Create, so the items below keep theirs as the listing comes, also in an open menu; a closed
 * one, or a merged one that didn't land the subject, keeps Create, Open after it
 */
export function pullRequestSlotItems(create: MenuItem | null, open: MenuItem | null): MenuItem[] {
  return present(create === null ? null : { ...create, slot: PULL_REQUEST_SLOT }, open === null ? null : { ...open, ...(create === null && { slot: PULL_REQUEST_SLOT }) })
}

/**
 * "Open Pull Request #1593" with the key of the focused row and of the branch preview, one item for every surface (the
 * menu of the row, the footer of the preview, the title bar of the review): the number says which one it opens; a
 * closed one says so, beside the Create Pull Request… a branch with only a closed one gets
 */
export function openPullRequestItemOf(pullRequest: PullRequest): MenuItem {
  const look = ACTION_LOOKS["open-pull-request"]
  return {
    id: "open-pull-request",
    label: `${look.label} #${pullRequest.number}`,
    icon: look.icon,
    kbds: [...look.kbds],
    ...(pullRequest.state === "closed" && { description: `#${pullRequest.number} is closed` }),
    onSelect: () => openPullRequest(pullRequest),
  }
}

/**
 * "Request Review…" of the open pull request of the subject `key` (a branch, `stack:<root>`) as the stores are now
 * (`getRequestReviewItem`), for a menu built on open
 */
export function getRequestReviewItemNow(key: string): MenuItem | null {
  return getRequestReviewItem({ pullRequest: getOpenPullRequest(key), actions: actionsOf(key), open: () => openRequestReview(key) }, { ...getOperationWords(), subject: key })
}

/** The git names a subject is copied by: `user/virtual/auth` and `auth`, `user/stack/auth` and `stack/auth` */
export interface CopiedNames {
  readonly full: string
  readonly short: string
}

/** "Copy Full Branch Name" (⌘C on the focused row of a branch table) and "Copy Branch Name" */
export function copyNameItems({ full, short }: CopiedNames): MenuItem[] {
  return [
    { id: "copy-full-branch-name", label: "Copy Full Branch Name", icon: CopyIcon, menuIcon: false, kbds: ["mod", "c"], onSelect: () => void copyText(full) },
    { id: "copy-branch-name", label: "Copy Branch Name", icon: CopyIcon, menuIcon: false, onSelect: () => void copyText(short) },
  ]
}

/** "Copy ›" of a subject: its names, the link of its pull request, then `own`, what only this subject copies */
export function copyMenuItem(names: readonly MenuItem[], pullRequest: PullRequest | undefined, own: readonly MenuItem[] = []): MenuItem | null {
  const link: MenuItem[] =
    pullRequest === undefined
      ? []
      : [{ id: "copy-pull-request-link", label: "Copy Pull Request Link", icon: LinkIcon, menuIcon: false, onSelect: () => void copyText(pullRequest.url) }]
  const children = [...names, ...link, ...own]
  return children.length === 0 ? null : { id: "copy", label: "Copy", icon: CopyIcon, onSelect: () => {}, children }
}

/**
 * The items of a whole stack in the menu it shares with a branch: their ids say whose they are (`stackItemId`), and they
 * hint no key, as the keys of a row are the row's
 */
export function asStackItem(item: MenuItem): MenuItem {
  const { kbds: _kbds, ...rest } = item
  const id = item.id === undefined || item.id.startsWith("stack:") ? item.id : stackItemId(item.id)
  return { ...rest, ...(id !== undefined && { id }), ...(item.children !== undefined && { children: item.children.map(asStackItem) }) }
}
