/**
 * The actions of a subject as Rust decides them (`RepositoryView.actions`, `domain_policy::actions`) in the page's look
 * and words: each action by its stable id has one look (`ACTION_LOOKS`: its label where no fact names it, its icon, its
 * key), and a blocker one sentence (`formatActionBlocker`). Every surface builds its items here (`presentAction`): the
 * "⋯" and right-click menus, the row's keys, the branch preview, the review window, the stack island and the command
 * palette, so an action is offered, named and refused alike everywhere. What runs is Rust's too (`with_operations`): an
 * item whose intent runs or waits in the session is running ("Unstacking oauth…"), a rewrite whose start waits behind it
 * says so ("Waits for Unstacking oauth…"), a remote action whose resource an operation holds is disabled
 * with it ("Pushing login…"); the page words the operation (`operationBusyOf`, the busy state its window gave it).
 */
import type { LucideIcon } from "lucide-react"
import {
  ArchiveRestoreIcon,
  ArchiveXIcon,
  BotIcon,
  CheckCheckIcon,
  CheckIcon,
  CirclePauseIcon,
  CirclePlayIcon,
  CircleSlashIcon,
  ClockIcon,
  ClipboardCopyIcon,
  ClipboardListIcon,
  CombineIcon,
  DownloadIcon,
  EraserIcon,
  ExternalLinkIcon,
  FileDiffIcon,
  FlaskConicalIcon,
  FolderInputIcon,
  GitBranchIcon,
  GitMergeIcon,
  GitPullRequestArrowIcon,
  GitPullRequestClosedIcon,
  GitPullRequestCreateIcon,
  GitPullRequestIcon,
  Layers2Icon,
  SquareArrowOutUpLeftIcon,
  LayersIcon,
  ListOrderedIcon,
  ListXIcon,
  MessageSquareDiffIcon,
  PenLineIcon,
  PencilIcon,
  RefreshCwIcon,
  RotateCcwIcon,
  ShieldCheckIcon,
  ShieldOffIcon,
  SlidersHorizontalIcon,
  StampIcon,
  TagIcon,
  Trash2Icon,
  UngroupIcon,
  UploadIcon,
  UserCheckIcon,
  UserPlusIcon,
} from "lucide-react"
import type {
  ActionBlocker,
  ActionId,
  ActionState,
  Availability,
  NothingBeyond,
  OperationId,
  PatronusPushMode,
  PatronusRobot,
  PullRequestAvailability,
  RunningOperation,
} from "@/lib/bindings"
import { formatShortHash } from "@/lib/hash"
import type { MenuItem } from "@/lib/menu"
import { stackItemId } from "@/lib/menu"
import { formatPushMode, formatRobotRestartLabel, formatRobotSubject, openRobot } from "@/lib/patronus"
import { formatAvailabilityHint, openPullRequestUrl } from "@/lib/pull-request"
import { copyRobotFullPrompt, copyRobotPrompt, startRobotInAir } from "@/lib/robot-prompt-copy"
import { cancelRobot, cancelStart, forgetStart, openUnknownStart, restartRobot } from "@/lib/robot-run"
import { formatAskFirst } from "@/lib/stack"
import { formatWholeStackStart, stackRootOfReadinessKey } from "@/lib/whole-stack"
import { formatPendingFact, formatProblemsFailure, formatStepBlocker } from "@/presenters/next-step"
import type { OperationWords } from "@/presenters/operations"
import { presentOperationBusy, presentOperationLabel } from "@/presenters/operations"
import { formatLanded, formatReason, formatRobotsLanded, formatStackHold } from "@/presenters/reasons"

/** How an action looks on every surface: its label where no fact names it ("Push Branch (2)" does), its icon, its key */
export interface ActionLook {
  readonly label: string
  readonly icon: LucideIcon
  readonly kbds?: readonly string[]
  /** Shows `icon` inside context and dropdown menus of the IDE look; omitted hides it there, so only landmark actions carry icons */
  readonly menuIcon?: boolean
}

/** The look of every action Rust offers, by id */
export const ACTION_LOOKS = {
  "safe-push": { label: "Safe Push", icon: ShieldCheckIcon, kbds: ["s"], menuIcon: true },
  "safe-push-with-profile": { label: "Safe Push With Profile…", icon: SlidersHorizontalIcon },
  "dry-run": { label: "Dry Run", icon: FlaskConicalIcon },
  "check-approvals": { label: "Check Approvals Again", icon: RefreshCwIcon },
  "safe-push-without-review": { label: "Safe Push Without Review…", icon: ShieldOffIcon },
  "safe-push-request-review": { label: "Safe Push and Request Review…", icon: ShieldCheckIcon },
  push: { label: "Push Branch", icon: UploadIcon, kbds: ["p"], menuIcon: true },
  "push-with-children": { label: "Push with Children", icon: UploadIcon },
  "pick-remote-commits": { label: "Pick Remote Commits…", icon: DownloadIcon },
  "review-remote-commits": { label: "Review Remote Commits…", icon: DownloadIcon },
  // its label names the target of the baseline ("Push to main"), each surface by the facts
  "push-to-baseline": { label: "Push to master", icon: GitMergeIcon, kbds: ["s"], menuIcon: true },
  // its label names the pull request ("Merge #7", "Auto-Merge #7"), each surface by the facts
  "merge-pull-request": { label: "Merge", icon: GitMergeIcon, kbds: ["s"], menuIcon: true },
  "cancel-auto-merge": { label: "Cancel Auto-Merge", icon: CircleSlashIcon },
  "safe-push-when-approved": { label: "Safe Push When Approved", icon: ClockIcon },
  "cancel-safe-push-when-approved": { label: "Cancel Safe Push When Approved", icon: CircleSlashIcon },
  "review-changes": { label: "Review Changes", icon: FileDiffIcon, kbds: ["d"], menuIcon: true },
  "open-pull-request": { label: "Open Pull Request", icon: GitPullRequestIcon, kbds: ["o"], menuIcon: true },
  "request-review": { label: "Request Review…", icon: UserPlusIcon },
  "retarget-pull-request": { label: "Retarget", icon: GitPullRequestArrowIcon },
  "link-github-stack": { label: "Link GitHub Stack", icon: LayersIcon },
  "create-pull-request": { label: "Create Pull Request…", icon: GitPullRequestCreateIcon, menuIcon: true },
  "request-shown-review": { label: "Request Review…", icon: UserPlusIcon },
  "close-shown-review": { label: "Close Review…", icon: GitPullRequestClosedIcon },
  "mark-shown-review": { label: "Request Review After Landing…", icon: UserPlusIcon },
  "cancel-shown-review": { label: "Cancel Review After Landing…", icon: CircleSlashIcon },
  rename: { label: "Rename…", icon: PencilIcon },
  "move-to": { label: "Move to…", icon: FolderInputIcon, kbds: ["m"] },
  "stack-on": { label: "Stack On…", icon: LayersIcon },
  unstack: { label: "Unstack", icon: Layers2Icon },
  "take-out": { label: "Take Out of Stack", icon: SquareArrowOutUpLeftIcon },
  ungroup: { label: "Ungroup", icon: UngroupIcon },
  "amend-changes": { label: "Amend Changes…", icon: PenLineIcon },
  "add-issue-reference": { label: "Add Issue Reference…", icon: TagIcon },
  "squash-fixups": { label: "Squash Fixups", icon: CombineIcon },
  unapply: { label: "Unapply…", icon: ArchiveXIcon, menuIcon: true },
  park: { label: "Park Branch…", icon: CirclePauseIcon },
  unpark: { label: "Unpark Branch", icon: CirclePlayIcon },
  "add-need": { label: "Add Need…", icon: ListOrderedIcon },
  // one item per need ("Remove Need: docs"), or a submenu of them, each surface by the facts
  "remove-need": { label: "Remove Need", icon: ListXIcon },
  reapply: { label: "Reapply", icon: ArchiveRestoreIcon, menuIcon: true },
  // its label names where the branch is kept ("Delete Unapplied Branch…"), each surface by the facts
  "delete-kept-branch": { label: "Delete Branch…", icon: Trash2Icon, menuIcon: true },
  "safe-push-main-line": { label: "Safe Push", icon: ShieldCheckIcon, menuIcon: true },
  "close-stack-pull-request": { label: "Close Pull Request…", icon: GitPullRequestClosedIcon },
  "restart-robot": { label: "Restart Safe Push", icon: RotateCcwIcon },
  "push-and-restart-robot": { label: "Restart Safe Push", icon: RotateCcwIcon },
  "cancel-robot": { label: "Cancel Safe Push", icon: ShieldOffIcon },
  "copy-robot-prompt": { label: "Copy Prompt for Agent", icon: ClipboardCopyIcon },
  "copy-robot-full-prompt": { label: "Copy Prompt with CI Details", icon: ClipboardListIcon },
  "start-robot-in-air": { label: "Start in Air", icon: BotIcon, menuIcon: true },
  "open-robot": { label: "Open in Patronus", icon: ExternalLinkIcon },
  "open-robot-pull-request": { label: "Open Pull Request", icon: GitPullRequestIcon },
  review: { label: "Review", icon: UserCheckIcon, menuIcon: true },
  approve: { label: "Approve", icon: CheckIcon, menuIcon: true },
  "formal-approve": { label: "Formal Approve", icon: StampIcon },
  "safe-push-pull-request": { label: "Approve and Safe Push…", icon: GitMergeIcon, menuIcon: true },
  "request-changes": { label: "Request Changes…", icon: MessageSquareDiffIcon },
  "approve-stack": { label: "Approve Pull Requests", icon: CheckCheckIcon },
  "show-branch": { label: "Show Branch", icon: GitBranchIcon },
  "remove-from-reviews": { label: "Remove from Reviews", icon: ListXIcon },
  "open-unknown-start": { label: "Open in Patronus", icon: ExternalLinkIcon },
  "forget-start": { label: "Forget This Start", icon: EraserIcon },
  // beside the spinner of the start it cancels, which names it
  "cancel-start": { label: "Cancel", icon: CircleSlashIcon },
} as const satisfies Record<ActionId, ActionLook>

/** The labels of the actions of a whole stack where the menu it shares with a branch must say whose they are; the look's otherwise */
export const STACK_LABELS = {
  "safe-push": "Safe Push Whole Stack",
  "dry-run": "Dry Run Whole Stack",
  "create-pull-request": "Create Pull Request of the Stack…",
  "review-changes": "Review Whole Stack",
} as const satisfies Partial<Record<ActionId, string>>

/**
 * The item of the action `id` of a whole stack: `presentAction` with its own id (`stackItemId`) and label
 * (`STACK_LABELS`), and no key unless the surface gives one: the keys of a menu are of the row it is of
 */
export function presentStackAction(actions: readonly ActionState[] | undefined, id: ActionId, item: ActionItem, words: BlockerWords): MenuItem | null {
  const labels: Partial<Record<ActionId, string>> = STACK_LABELS
  const label = item.label ?? labels[id]
  const presented = presentAction(actions, id, { ...item, ...(label !== undefined && { label }), kbds: item.kbds ?? null }, words)
  return presented === null ? null : { ...presented, id: stackItemId(id) }
}

/**
 * What the words of a blocker read beside it, of the page: the subject it refuses, what the page shows of it, and the
 * operations an item runs as, waits for or is busy behind (`OperationWords`)
 */
export interface BlockerWords extends OperationWords {
  /** The branch the action acts on (of a whole stack its root) */
  readonly subject: string
  /** The status text of the row of the branch (`Branch.statusText`): why its sync failed */
  readonly statusText?: string
  /**
   * The words of a reason of the next step of the subject (`BranchNextStep.safePushBlocker`, `dryRunBlocker`, the
   * blocker of its start without review): the step words its own reasons by its kind
   */
  readonly step?: string | null
}

/** Why Push with Children of `name` pushes nothing beyond the branch itself */
function nothingBeyondWords(name: string, why: NothingBeyond): string {
  switch (why.kind) {
    case "askFirst":
      return formatAskFirst(why.names)
    case "onlyBranch":
      return `Only ${name} has commits to push: its own push sends them`
    case "landed":
      return `${formatRobotsLanded(why.by, why.own, why.target)}: nothing of ${name} and its children is left to push`
    case "stackBranch":
      switch (why.along.kind) {
        case "notBuilt":
          return `The branches of the stack are on the remote. ${formatReason(why.along.reason)}`
        case "held":
          return `The branches of the stack are on the remote. ${formatStackHold(why.along.reason)}`
        case "dropsRemote":
          return "The branches of the stack are on the remote. The whole stack branch stays: its push would drop remote commits, which Review Remote Commits… shows"
        default:
          return "The branches of the stack are on the remote. Its stack branch goes there with the pull request or the Safe Push of the whole stack"
      }
    case "onRemote":
      return "Nothing to push: the stack is on the remote"
  }
}

/** Why the branch failed to sync, as the action `id` says it: the push names the status of its row, a rewrite its stack problem */
function syncFailedWords(id: ActionId, problem: string | null, words: BlockerWords): string {
  if (id === "push") {
    const status = words.statusText ?? ""
    return status === "" ? "The branch failed to sync" : `The branch failed to sync: ${status}`
  }
  return problem ?? "The branch failed to sync"
}

/** "The branch has no commits", as the action `id` says it */
function noCommitsWords(id: ActionId): string {
  switch (id) {
    case "push":
      return "No commits to push"
    case "review-changes":
      return "No commits to review"
    default:
      return "The branch has no commits"
  }
}

/** The words of a sync that rebuilds the branch, whose push waits for the build */
const SYNC_WAIT = "Wait for the sync to finish"

/** The words of a remote action on the cached frame of an earlier run, which waits for the first sync of this one */
const FIRST_SYNC_WAIT = "Waits for the first sync"

/** The name of the operation `op` among the `operations` of `words` as an item that waits for it says it (`presentOperationLabel`) */
function operationLabel(op: OperationId, words: OperationWords): string {
  const operation = words.operations[op]
  return operation === undefined ? "Another operation" : presentOperationLabel(operation, words.named)
}

/**
 * Why Request Review… asks nobody while GitHub lists no open pull request of the subject (a branch, or a whole stack by
 * its key): what creates the one whose review it asks, or why GitHub can't list them, which leaves them unknown
 */
function noOpenPullRequestWords(subject: string, unlisted: PullRequestAvailability | null): string {
  const root = stackRootOfReadinessKey(subject)
  const [named, create] = root === null ? [subject, ACTION_LOOKS["create-pull-request"].label] : [formatWholeStackStart(root), STACK_LABELS["create-pull-request"]]
  return formatAvailabilityHint(unlisted) ?? `${named} has no open pull request: ${create} asks for a review as it opens one`
}

/** Why nobody is asked to review a draft (`PullRequestView.draft`) */
export function formatDraftReason(number: number): string {
  return `#${number} is a draft: mark it ready for review on GitHub first`
}

type BlockerFormatters = {
  readonly [C in ActionBlocker["code"]]: (blocker: Extract<ActionBlocker, { code: C }>, id: ActionId, words: BlockerWords) => string
}

const BLOCKERS = {
  rule: ({ reason }, _id, words) => formatReason(reason, () => words.statusText ?? ""),
  step: ({ blocker }, _id, words) => words.step ?? formatStepBlocker(blocker),
  pending: ({ fact }) => formatPendingFact(fact),
  problemsFailed: ({ message }) => formatProblemsFailure(message),
  syncing: () => SYNC_WAIT,
  cached: () => FIRST_SYNC_WAIT,
  syncFailed: ({ problem }, id, words) => syncFailedWords(id, problem, words),
  noCommits: (_blocker, id) => noCommitsWords(id),
  upToDate: () => "The remote branch is up to date",
  draft: ({ number }) => formatDraftReason(number),
  noOpenPullRequest: ({ unlisted }, _id, words) => noOpenPullRequestWords(words.subject, unlisted),
  allReferenced: () => "Every commit of the branch has an issue reference",
  parkHeld: ({ reason }) => `${formatReason(reason)}: it lands whatever a park says`,
  nothingBeyond: ({ why }, _id, words) => nothingBeyondWords(words.subject, why),
  landed: ({ landed }) => formatLanded(landed),
  ownPullRequest: () => "Your own pull request: GitHub takes no review of its author",
  pullRequestClosed: ({ number, merged }) => `Pull request #${number} is ${merged ? "merged" : "closed"}`,
  approved: ({ commit }) => `You approved ${formatShortHash(commit)}`,
  stackApproved: () => "You approved every pull request of the stack on the commits it shows",
  targetUnread: () => "Reading the branch Patronus pushes into…",
  noTarget: () => "Patronus pushes into a branch of origin: the baseline is none",
  otherBase: ({ number, base, target }) => `Patronus starts a Safe Push only from a pull request into ${target}: #${number} goes into ${base}`,
  shown: ({ number }) => `#${number} is a review after landing: its change is in master already, so there is nothing to Safe Push`,
  busy: ({ op }, _id, words) => `${operationLabel(op, words)}…`,
} satisfies BlockerFormatters as BlockerFormatters

/** The page's words of why the action `id` can't run now */
export function formatActionBlocker(id: ActionId, blocker: ActionBlocker, words: BlockerWords): string {
  return (BLOCKERS[blocker.code] as (blocker: ActionBlocker, id: ActionId, words: BlockerWords) => string)(blocker, id, words)
}

/** The state of the action `id` among `actions` (a subject's, `RepositoryView.actions`); undefined while it isn't offered */
export function findAction(actions: readonly ActionState[] | undefined, id: ActionId): ActionState | undefined {
  return actions?.find(action => action.id === id)
}

/** Whether a start of an action of `availability` goes to the session: it can run, or it waits behind another operation there */
export function isStartable(availability: Availability): availability is Extract<Availability, { kind: "enabled" | "waits" }> {
  return availability.kind === "enabled" || availability.kind === "waits"
}

/**
 * Why the action `id` can't start now, in the page's words: why it is disabled, or that it runs ("Unstacking oauth…");
 * null while a start goes to the session (one that waits behind another operation too), undefined while the subject
 * doesn't offer it
 */
export function actionBlocker(actions: readonly ActionState[] | undefined, id: ActionId, words: BlockerWords): string | null | undefined {
  const action = findAction(actions, id)
  if (action === undefined) {
    return undefined
  }
  const { availability } = action
  return isStartable(availability) ? null : availability.kind === "disabled" ? formatActionBlocker(id, availability.reason, words) : runningWords(availability, words)
}

/** The subject offers the action `id` and a start of it goes to the session now */
export function isActionEnabled(actions: readonly ActionState[] | undefined, id: ActionId): boolean {
  const action = findAction(actions, id)
  return action !== undefined && isStartable(action.availability)
}

/**
 * The words of an item whose intent runs or waits in the session: the busy state of its operation as the "⋯" of its
 * row says it (`presentOperationBusy`: whom it waits for while another holder has the repository lock, the operation it
 * waits behind, that it waits for the sync), the operation named by `running` where the surface names it ("Restarting
 * the Safe Push")
 */
function runningWords(availability: Extract<Availability, { kind: "running" | "queued" }>, words: OperationWords, running?: string): string {
  const operation = words.operations[availability.op]
  return `${operation === undefined ? (running ?? "Another operation") : presentOperationBusy(operation, words, running)}…`
}

/** What a surface gives an action beside its look: what it runs, and what the facts name of it */
export interface ActionItem {
  readonly onSelect: MenuItem["onSelect"]
  /** The label the facts name ("Push Branch (2)", "Unstack from auth"); the look's otherwise */
  readonly label?: string
  /** What it does, shown while it can run */
  readonly description?: string
  /** The keys of the surface; the look's otherwise, none where the key doesn't work there */
  readonly kbds?: readonly string[] | null
  readonly children?: MenuItem[]
  readonly compactLabel?: string
  /** What the item says while its intent runs in the session ("Restarting the Safe Push"): the busy state of its operation otherwise */
  readonly running?: string
}

/**
 * The item of the action `id` of a subject (`actions`): its look, what the surface gives, disabled with the words of why
 * it can't run; running with the words of its operation while its intent runs or waits in the session (a start joins
 * it); enabled with what its start waits behind while another operation holds HEAD; null while the subject doesn't
 * offer it
 */
export function presentAction(actions: readonly ActionState[] | undefined, id: ActionId, item: ActionItem, words: BlockerWords): MenuItem | null {
  const action = findAction(actions, id)
  if (action === undefined) {
    return null
  }
  const { availability } = action
  const look: ActionLook = ACTION_LOOKS[id]
  const kbds = item.kbds === null ? undefined : (item.kbds ?? look.kbds)
  const runs = availability.kind === "running" || availability.kind === "queued"
  const description =
    availability.kind === "disabled"
      ? formatActionBlocker(id, availability.reason, words)
      : runs
        ? runningWords(availability, words, item.running)
        : availability.kind === "waits"
          ? `Waits for ${operationLabel(availability.op, words)}…`
          : item.description
  return {
    id,
    label: item.label ?? look.label,
    icon: look.icon,
    ...(look.menuIcon !== true && { menuIcon: false }),
    onSelect: item.onSelect,
    ...(kbds !== undefined && { kbds: [...kbds] }),
    ...(runs && { running: true }),
    ...((runs || availability.kind === "disabled") && { disabled: true }),
    ...(action.exits !== undefined && action.exits.length > 0 && { exits: action.exits }),
    ...(description !== undefined && { description }),
    ...(item.children !== undefined && { children: item.children }),
    ...(item.compactLabel !== undefined && { compactLabel: item.compactLabel }),
  }
}

/** An action of a robot (`getRobotActionItems`), named by its `id` */
export interface RobotAction extends MenuItem {
  id: "restart-robot" | "push-and-restart-robot" | "cancel-robot" | "copy-robot-prompt" | "copy-robot-full-prompt" | "start-robot-in-air" | "open-robot" | "open-robot-pull-request"
}

/** "the run", of a robot someone else started "the run Jane Doe started": what a cancel of it stops */
function runWords(robot: PatronusRobot): string {
  return robot.startedBy == null ? "the run" : `the run ${robot.startedBy} started`
}

/**
 * "Cancels the Safe Push of auth running on abc1234.", of a robot someone else started "Cancels the Safe Push of auth
 * that Jane Doe started, running on abc1234.": what a start that replaces the running robot of its subject cancels
 */
export function formatReplacedRobot(mode: PatronusPushMode, subject: string, replaces: PatronusRobot): string {
  const startedBy = replaces.startedBy == null ? "" : ` that ${replaces.startedBy} started,`
  return `Cancels the ${formatPushMode(mode)} of ${subject}${startedBy} running on ${formatShortHash(replaces.sourceRevision ?? "")}.`
}

/** What each action of a robot runs and how the facts of the robot name it */
function robotActionItem(robot: PatronusRobot, id: RobotAction["id"]): ActionItem {
  const mode = formatPushMode(robot.pushMode)
  const run = runWords(robot)
  switch (id) {
    case "restart-robot":
      return {
        label: formatRobotRestartLabel(robot),
        // Rust offers the restart of a running robot only once a required check of it failed: it cancels it first
        ...(robot.status === "running" && {
          description:
            robot.sourceRevision === null
              ? `Cancels ${run} and starts it again on the remote branch`
              : `Cancels ${run} on ${formatShortHash(robot.sourceRevision)} and starts it again on the remote branch`,
        }),
        running: `Restarting the ${mode}`,
        onSelect: () => void restartRobot(robot),
      }
    case "push-and-restart-robot": {
      // a running robot tests a commit the branch moved past: the restart cancels it first, the one push into its
      // branch; the push is part of the restart (its plan in Rust), its name is the restart's
      const pushed = robot.branchName ?? formatRobotSubject(robot)
      const runs = robot.status === "running" && robot.sourceRevision !== null
      return {
        label: formatRobotRestartLabel(robot),
        description: runs
          ? `Cancels ${run} on ${formatShortHash(robot.sourceRevision!)}, pushes ${pushed} and starts it again on the pushed commit`
          : `Pushes ${pushed} and starts it again on the pushed commit`,
        running: `Restarting the ${mode}`,
        onSelect: () => void restartRobot(robot),
      }
    }
    case "cancel-robot":
      return {
        label: `Cancel ${mode}`,
        ...(robot.startedBy != null && { description: `Started by ${robot.startedBy}` }),
        running: `Canceling the ${mode}`,
        onSelect: () => void cancelRobot(robot),
      }
    case "copy-robot-prompt":
      return { onSelect: () => void copyRobotPrompt(robot) }
    case "copy-robot-full-prompt":
      return { onSelect: () => void copyRobotFullPrompt(robot) }
    case "start-robot-in-air":
      return { onSelect: () => void startRobotInAir(robot) }
    case "open-robot":
      return { onSelect: () => openRobot(robot) }
    case "open-robot-pull-request": {
      const pullRequest = robot.pullRequest
      return { label: `Open Pull Request #${pullRequest?.number ?? ""}`, kbds: null, onSelect: () => pullRequest != null && openPullRequestUrl(pullRequest.url) }
    }
  }
}

/** What the items of the actions of a robot read beside the robot: the operations of the session among them */
export interface RobotItemsOf extends OperationWords {
  /** Why the step of its branch holds a restart back (the words of that step: approvals it misses) */
  readonly stepReason?: string | null
  /** The actions of the robot as the caller selected them (`robot:<id>` of `RepositoryView.actions`), so its list follows them */
  readonly offered: readonly ActionState[] | undefined
}

/**
 * The actions of a robot as Rust offers them (`robot:<id>` of `RepositoryView.actions`, `domain_policy::actions`), one
 * list for every surface that shows it (the branch menu, the robot details, the robots indicator, a toast), in this
 * order: "Restart Safe Push" (it pushes first while the branch has work the remote lacks, also for a running robot,
 * which it cancels first; of a running robot a failed required check dooms, it cancels it and starts it again), "Cancel Safe Push" while it runs, "Copy Prompt for Agent", "Copy Prompt with CI Details"
 * and "Start in Air" for a failed or failing robot, "Open in Patronus", and "Open Pull Request #12" for a robot of a pull request. Rust
 * disables a restart and the prompts while Patronus didn't tell why the robot failed, a restart while the approvals the
 * step of its branch misses (`stepReason`) or what refuses it stands in its way. A restart and a cancel run in the
 * session (`restartRobot`, `cancelRobot`): Rust lays them over the actions of the robot, so the item of the one that runs
 * is running on every surface and the other waits for it, in the words of the `operations` of the session.
 */
export function getRobotActionItems(robot: PatronusRobot, of: RobotItemsOf): RobotAction[] {
  const actions = of.offered ?? []
  const words = { subject: robot.branchName ?? robot.stackRoot ?? "", step: of.stepReason ?? null, operations: of.operations, named: of.named }
  return actions.flatMap(action => {
    const id = action.id as RobotAction["id"]
    const item = presentAction(actions, id, robotActionItem(robot, id), words)
    return item === null ? [] : [item as RobotAction]
  })
}

/** An action of a start (`getStartActionItems`), named by its `id` */
export interface StartAction extends MenuItem {
  id: "cancel-start" | "open-unknown-start" | "forget-start"
}

/**
 * The actions of a start as Rust offers them (`offered`: `op:<id>` of `RepositoryView.actions`,
 * `domain_policy::actions::start_actions`, which a component subscribed to), beside its row's slot: "Cancel" of a start
 * of this window's session before its robot starts; of a start whose answer was lost "Open in Patronus" (of a comment
 * start "Open Pull Request #7") where its robot would be, and "Forget This Start", which lets the subject start again
 * while Patronus may still run the robot it sent
 */
export function getStartActionItems(operation: RunningOperation, offered: readonly ActionState[] | undefined, words: OperationWords): StartAction[] {
  const actions = offered ?? []
  const { intent } = operation
  const subject = intent.kind === "land" ? (intent.subject.kind === "branch" ? intent.subject.name : intent.subject.root) : ""
  const mode = formatPushMode(intent.kind === "land" ? intent.mode : "rebaseAutosquash")
  const step = operation.step.kind === "startUnknown" ? operation.step : null
  return actions.flatMap(action => {
    const id = action.id as StartAction["id"]
    const item: ActionItem =
      id === "cancel-start"
        ? {
            description:
              operation.step.kind === "pushing"
                ? `Cancel the ${mode} of ${subject}: the push goes to its end, no robot starts`
                : `Cancel the ${mode} of ${subject}: nothing is pushed or started`,
            kbds: null,
            onSelect: () => void cancelStart(operation),
          }
        : id === "open-unknown-start"
          ? {
              ...(step?.pullRequest != null && { label: `Open Pull Request #${step.pullRequest}` }),
              kbds: null,
              onSelect: () => openUnknownStart(operation),
            }
          : {
              description: `Lets ${subject} start again. Patronus may still run the start that was sent: its robot shows once Patronus lists it`,
              onSelect: () => void forgetStart(operation),
            }
    const presented = presentAction(actions, id, item, { ...words, subject })
    return presented === null ? [] : [presented as StartAction]
  })
}

/** The restart of a robot, which pushes first or not */
export function isRestart(item: RobotAction): boolean {
  return item.id === "restart-robot" || item.id === "push-and-restart-robot"
}
