// The page's words of the next step of a subject as Rust decides it (`NextStep` of the view's `nextSteps`,
// `domain_policy::next_step`; openspec/specs/branch/next-step/spec.md): the label, the icon, the tone and the `MenuItem` of the
// slot, the reason every surface disables "Safe Push" with, the notice of S. It decides nothing: the row and its facts
// are Rust's, the items run what the caller gives (today's orchestrators: the start, the retarget, the pull request),
// and what runs on the row (an operation, its own start: `NextStepBusy`) is laid over the step here.
import {
  ClipboardCopyIcon,
  ClockIcon,
  DownloadIcon,
  FileTextIcon,
  GitBranchIcon,
  GitMergeIcon,
  GitPullRequestArrowIcon,
  Layers2Icon,
  MessageSquareWarningIcon,
  RefreshCwIcon,
  RotateCcwIcon,
  ShieldCheckIcon,
  TriangleAlertIcon,
  UploadIcon,
  UserPlusIcon,
  LayersIcon,
} from "lucide-react"
import { getErrorDetails } from "@/lib/api-error"
import type {
  EdgeAction,
  LandingEdge,
  LandingFix,
  LandingRefusal,
  MissingReviewGroup,
  NextStep,
  Person,
  StepBlocker,
  StepFact,
  StepFailure,
  StepKind,
  Subject,
} from "@/lib/bindings"
import { formatCommitCount } from "@/lib/commit"
import type { MenuItem } from "@/lib/menu"
import { stackItemId } from "@/lib/menu"
import { describeMerge, formatMergeLabel, formatMergeMethod } from "@/lib/merge-pull-request"
import { describeStart, formatLandingSubject, formatPatronusAvailabilityHint, formatStartLabel } from "@/lib/patronus"
import { formatAvailabilityHint } from "@/lib/pull-request"
import { describePushToBaseline, formatPushToBaselineLabel } from "@/lib/push-to-baseline"
import { sameJson } from "@/lib/record"
import { formatApprovingGroups } from "@/lib/safe-push-when-approved"
import { joinNames } from "@/lib/text"
import { formatWholeStack } from "@/lib/whole-stack"
import { describeEdge, describeLandingRefusals, formatEdgeAction, formatLandsAfter, formatLandsWith, formatNeeded, formatShowSubject, landingFixOf } from "@/presenters/landing"
import { formatLandedWhole, formatReason } from "@/presenters/reasons"

/**
 * The step as the slot shows it (`data-step`), a row of [the table](../../openspec/specs/branch/next-step/spec.md#the-table) by
 * the page's name: `none` row 1 (the Status cell says why), `pending` row 0 (a fact without an answer, or a read that
 * failed), `hidden` no slot (off Patronus)
 */
export type NextStepKind =
  | "hidden"
  | "none"
  | "pending"
  | "needsBranch"
  | "landsAfter"
  | "landsWith"
  | "pickRemoteCommits"
  | "push"
  | "updateProject"
  | "restart"
  | "pullRequest"
  | "retarget"
  | "linkStack"
  | "otherBase"
  | "draft"
  | "createPullRequest"
  | "changesRequested"
  | "requestReview"
  | "awaiting"
  | "safePush"

/** `quiet` is a state (a wait, a draft): muted, it opens its object; `destructive` the same in red */
export type NextStepTone = "default" | "quiet" | "destructive"

/**
 * A step that is a state the subject waits in (`NextStep.wait`, Rust's `StepKind::is_wait`), as a status says it:
 * "Awaiting review", "Changes requested", "Draft", in sentence case as every status; its hover the whole state and the
 * pull request it opens. A slot of actions shows no wait ("Status says, Actions do", docs/contributing/ux-writing.md)
 */
export interface StepWait {
  readonly label: string
  readonly description: string
  readonly icon: MenuItem["icon"]
  readonly tone: NextStepTone
  /** Opens the object it waits in (the pull request), as O on the row does */
  readonly open: MenuItem["onSelect"]
}

/** A fact the step waits for (`StepKind.pending`): the slot names it (`data-waits-for`) */
export type PendingFact = StepFact

/** The operation that works on the row: the `id` of its item, its busy state ("Retargeting #12 to master") */
export interface NextStepBusy {
  readonly id: string
  readonly label: string
  /** The fields of the pull request it writes (`OperationKey.resources`): `pr:8:reviewers` */
  readonly resources?: readonly string[]
}

/** What the items of a step run, from the caller: the orchestrators of the page, and the items still built there */
export interface NextStepActions {
  /** The start of the Safe Push (`requestSafePush`): at once, or its popover at the row's slot */
  readonly openSafePush: () => void
  /** Opens the pull request of the subject */
  readonly openPullRequest: () => void
  /** Retargets the pull request of the subject to the target */
  readonly retarget: () => void
  /** Links the stack of GitHub of the subject, a layer of one (`Intent::LinkStack`) */
  readonly linkStack: () => void
  /** Opens the pull request of the whole stack of `root` (row 7, "In #12") */
  readonly openStackPullRequest: (root: string) => void
  /**
   * Runs the fix of what the Safe Push needs, of `refusal` (`LandingFix`): the restack of the root of what it lands;
   * `forks` of a Land Together whose stack forks, which lands from the Safe Push of the whole stack
   */
  readonly fixLanding: (refusal: LandingRefusal, forks?: boolean) => void
  /**
   * Shows the row or the island header of `subject`, which starts it: of the branch or the whole stack a start lands with
   * or after ("Lands with acp", "Show acp"), of the ancestor a robot lands. No other row starts it
   */
  readonly showSubject: (subject: Subject) => void
  /** Groups the unassigned commit `commitId` into the branch `into` (`LandingFix.moveCommit`), the only move a fix offers */
  readonly groupCommit: (commitId: string, into: string) => void
  /** Restarts the failed robot `robotId` of the branch an edge needs (`EdgeAction.restart`) */
  readonly restartRobot: (robotId: string) => void
  /** Shows the plan of Landing with the edge of the subject to `needed` highlighted ("Lands after codec" opens it) */
  readonly showLandingEdge: (needed: string) => void
  /** Copies the login command of the Safe Push CLI; null without a repository */
  readonly copyLoginCommand: (() => void) | null
  readonly refreshPatronus: () => void
  /** Pick Remote Commits… of the subject: the question of its push button, which lists the commits with the pick */
  readonly pickRemoteCommits: () => void
  /** The push of the subject, as its push button pushes it */
  readonly push: () => void
  /** Update Project (⌘T) of the repository the subject is of */
  readonly updateProject: () => void
  /** "Restart Safe Push" of the robot of the subject (`getRobotActions`); null when it can't restart */
  readonly restart: MenuItem | null
  /**
   * "Create Pull Request…" of the menu, which pushes first, where the GitHub repository of the branches is known (the
   * step's `repository`); null when the subject can't get one
   */
  readonly createPullRequest: MenuItem | null
  /** "Request Review…" of the open pull request, which opens its popover; null without an open pull request */
  readonly requestReview: MenuItem | null
}

/** What the words of a step need beside the step, and what runs on its row */
export interface StepContext {
  /** What the texts call the subject: "auth", "the whole air stack" */
  readonly subject: string
  /** The subject is a whole stack: its stack branch has no row whose push button shows its remote commits */
  readonly wholeStack?: true
  /** The branch Patronus pushes into, as a pull request names its base ("master") */
  readonly target: string
  /** What the start of a whole stack lands (`describeWholeStackLanding`); null: the subject and what it is built on */
  readonly startDescription: string | null
  /** The operation on the row, its own running start left out for a start (`forStart`); null while none runs */
  readonly busy: NextStepBusy | null
  /**
   * The step as a start reads it (`readSafePush`): the start waits for the readiness itself (its plan, `prepare`), so
   * a readiness without an answer, or a stale one, holds nothing back
   */
  readonly forStart: boolean
  readonly actions: NextStepActions
}

/** The next step of a subject in the page's words, the same on every surface */
export interface BranchNextStep {
  readonly kind: NextStepKind
  /** The action of the slot; null for `none` and `hidden`; of a wait, what opens its object, which no slot shows */
  readonly item: MenuItem | null
  /** The state the subject waits in, which its status says; null for a step of an action */
  readonly wait: StepWait | null
  readonly tone: NextStepTone
  /** Why "Safe Push" can't open now, the same on every surface; null when it can */
  readonly safePushBlocker: string | null
  /** Why a Dry Run can't start: never the approvals */
  readonly dryRunBlocker: string | null
  /**
   * The Safe Push of the subject running on the commit it is at, by id, when that is why "Safe Push" can't open: a start
   * with a profile the user chose replaces it (its plan cancels it first), which the step's refusal holds back no more
   */
  readonly runsOnCommit: string | null
  /**
   * Why no start of the subject can start whatever its step: a reason of the subject (a sync, a failure, no commits,
   * the robots, parked, landed), else what runs on the row; all that holds back a Safe Push that skips the approvals
   * (`startStepBlocker`)
   */
  readonly subjectBlocker: string | null
  /** The step depends on the readiness of the subject: the session asks Patronus for it */
  readonly needsReadiness: boolean
  /** The fact a pending step ("Checking…", row 0) waits for, for `data-waits-for`; null for any other step */
  readonly waitsFor: PendingFact | null
  /** The `info` toast of S while "Safe Push" is disabled: a short title naming the subject, the reason; null when it can open */
  readonly notice: { readonly title: string; readonly description: string } | null
  /** "Retarget #7 to master" of an open pull request into another base, for the menu; null otherwise */
  readonly retarget: MenuItem | null
  /** Rows 7 and 11 unlisted: a Safe Push without review offered beside, with why it can't start now; null elsewhere */
  readonly withoutReview: { readonly blocker: string | null } | null
  /** Why nothing of it is left to land or review (row 1): "Landed in origin/master", "Merged by Patronus"; null while work is left */
  readonly landed: string | null
  /**
   * Row 1′: the actions of the first edge of what the Safe Push needs (`LandingEdge.actions`, one builder of Rust), for
   * the menu: "Land Together", "Show util", "Restart util", "Group 1a2b3c4d into flow"; none elsewhere
   */
  readonly landingFixes: readonly MenuItem[]
}

// ---- the words of the facts ----

/** "Priya Shah", the login without a full name */
export function formatPerson(person: Person): string {
  return person.fullName ?? person.login ?? "a reviewer"
}

/** "1 more approval", "2 more approvals" */
export function formatMoreApprovals(needed: number): string {
  return needed === 1 ? "1 more approval" : `${needed} more approvals`
}

/** The people of the groups, each once, by login (else by name) */
function distinctPeople(people: readonly Person[]): Person[] {
  const seen = new Set<string>()
  return people.filter(person => {
    const key = (person.login ?? person.fullName ?? "").toLowerCase()
    if (seen.has(key)) {
      return false
    }
    seen.add(key)
    return true
  })
}

function groupNames(groups: readonly MissingReviewGroup[]): string {
  return joinNames(groups.map(group => group.name))
}

/** "Priya Shah is requested", "Priya Shah and Alice are requested" */
function formatRequested(people: readonly Person[]): string {
  return `${joinNames(people.map(formatPerson))} ${people.length === 1 ? "is" : "are"} requested`
}

/** The awaited people of the missing groups */
export function awaitedPeople(groups: readonly MissingReviewGroup[]): Person[] {
  return distinctPeople(groups.flatMap(group => group.requested))
}

/** "Awaiting Priya Shah", "Awaiting 2 Reviews": the wait, and a line of its hover */
export function formatAwaitingLabel(people: readonly Person[]): string {
  return people.length === 1 ? `Awaiting ${formatPerson(people[0]!)}` : `Awaiting ${people.length} Reviews`
}

/** "Awaiting Review", "Awaiting 2 Reviews": the wait in a column of steps (`compactLabel`); its hover names the people */
export function formatAwaitingStep(count: number): string {
  return count === 1 ? "Awaiting Review" : `Awaiting ${count} Reviews`
}

/** "Awaiting review", "Awaiting 2 reviews": the wait as a status says it; its hover names the people */
export function formatAwaitingStatus(count: number): string {
  return count === 1 ? "Awaiting review" : `Awaiting ${count} reviews`
}

/**
 * The lines of the hover of the wait, one per missing group: "Awaiting Priya Shah · Code Insight", "1 more
 * approval · Code Insight" for a group that has approvals already or needs more than one
 */
export function describeAwaiting(groups: readonly MissingReviewGroup[]): string[] {
  return groups.map(group => {
    const needed = group.needed ?? 1
    const waiting = group.needed !== null && (needed > 1 || group.approvedBy.length > 0) ? formatMoreApprovals(needed) : formatAwaitingLabel(group.requested)
    return `${waiting} · ${group.name}`
  })
}

/** Why Safe Push waits for the approvals of the missing groups (rows 7 to 10), with the pull request where they count */
function formatApprovalBlocker(
  kind: "createPullRequest" | "changesRequested" | "requestReview" | "awaiting",
  groups: readonly MissingReviewGroup[],
  pullRequest: number | null,
): string {
  const names = groupNames(groups)
  const on = pullRequest === null ? "" : ` on #${pullRequest}`
  switch (kind) {
    case "createPullRequest":
      return `Code owners must approve in a pull request: ${names}`
    case "changesRequested": {
      const people = distinctPeople(groups.flatMap(group => group.changesRequestedBy))
      return `${joinNames(people.map(formatPerson))} requested changes${on}`
    }
    case "awaiting":
      return `Waits for the approval of ${names}: ${formatRequested(awaitedPeople(groups))}${on}`
    case "requestReview": {
      const asked = groups.some(group => group.requested.length > 0)
      return asked
        ? `Waits for the approval of ${names}: fewer people are requested${on} than it needs`
        : `Waits for the approval of ${names}: nobody of ${groups.length === 1 ? "it" : "them"} is requested${on}`
    }
  }
}

/** What a pending step waits for (`PendingFact`): the hover of "Checking…", why Safe Push is disabled, and who answers */
const PENDING_FACTS: Readonly<Record<PendingFact, (subject: string) => { readonly reason: string; readonly from: string }>> = {
  patronus: () => ({ reason: "Waits for the answer of Patronus", from: "Patronus" }),
  pullRequests: () => ({ reason: "Waits for GitHub to list the pull requests", from: "GitHub" }),
  landingNeeds: subject => ({ reason: `Checking what ${subject} needs to land…`, from: "the check of what it needs" }),
  robotProblems: () => ({ reason: "Waits for Patronus to tell why the Safe Push failed", from: "Patronus" }),
  readiness: () => ({ reason: "Waits for Patronus to check the approvals", from: "Patronus" }),
  permission: () => ({ reason: "Waits for GitHub to tell what you may do in the repository", from: "GitHub" }),
  targetRules: () => ({ reason: "Waits for GitHub to tell the rules of the target", from: "GitHub" }),
  mergeState: () => ({ reason: "Waits for GitHub to tell whether it can merge the pull request", from: "GitHub" }),
}

/** Why the step of `subject` waits for `fact`, in the words of its hover and of every disabled Safe Push */
export function formatPendingFact(fact: PendingFact, subject = "the branch"): string {
  return PENDING_FACTS[fact](subject).reason
}

/** A stale answer of the readiness: its step stays while the new one loads, its action waits */
const STALE_READINESS = "Waits for Patronus to check the approvals again"

/** "GitHub: offline: Patronus checks the approvals when the robot starts", of a failed listing of the pull requests */
export function formatUnlisted(reason: string): string {
  return `${reason}: Patronus checks the approvals when the robot starts`
}

/** Why no start is decided while Patronus didn't give the view of its robots, and no earlier one stands for it */
export function formatViewFailure(failure: string): string {
  return `Patronus didn't tell what its robots hold and land (${failure})`
}

/** Why a restart of a failed robot is not offered while Patronus didn't give why it failed */
export function formatProblemsFailure(failure: string): string {
  return `Patronus didn't tell why the Safe Push failed (${failure}): Check Approvals Again asks again`
}

/** Why a read the step decides on failed: the Safe Push CLI not logged in, Patronus failing, the view, the problems */
export function formatStepFailure(failure: StepFailure): string {
  switch (failure.kind) {
    case "notLoggedIn":
      return formatPatronusAvailabilityHint({ status: "notLoggedIn" }) ?? "Patronus doesn't answer"
    case "patronusError":
      return formatPatronusAvailabilityHint({ status: "error", message: failure.message }) ?? "Patronus doesn't answer"
    case "viewFailed":
      return formatViewFailure(getErrorDetails(failure.reason))
    case "problemsFailed":
      return formatProblemsFailure(failure.message)
  }
}

/** Nobody of a missing group can approve (`noEligibleReviewer`): Request Review… can't help */
function formatNoEligibleReviewer(groups: readonly MissingReviewGroup[]): string {
  return `Nobody of ${groupNames(groups)} can approve these changes`
}

/** Patronus checks the approvals only when the robot starts: the start stays possible while GitHub tells a wait */
const UNJUDGED = "Patronus can't tell yet whether the approvals there count: the start checks them"

/** A reason of the subject that holds every start back (a sync, a failure, the robots, parked, landed), never the step's own */
function isOwn(blocker: StepBlocker | null): boolean {
  return blocker === null || blocker.code === "step" || blocker.code === "staleReadiness"
}

/**
 * The words of a reason of the subject (`isOwn` false); the step's own reasons are worded by its kind
 * (`presentNextStep`), "" here
 */
export function formatStepBlocker(blocker: StepBlocker): string {
  switch (blocker.code) {
    case "rule":
      return formatReason(blocker.reason)
    case "syncing":
      return "Wait for the sync to finish"
    case "syncFailed":
      return blocker.problem ?? "The branch failed to sync"
    case "noCommits":
      return "No commits to push"
    case "step":
    case "staleReadiness":
      return ""
  }
}

// ---- the items ----

/** The items and the words of the step itself, before the reasons of the subject and what runs on the row lie over it */
interface Shown {
  readonly kind: NextStepKind
  readonly item: MenuItem | null
  readonly tone?: NextStepTone
  /** The step's own reason (`StepBlocker.step`: row 0's fact, 5′'s base, 6's draft, 7 to 10's approvals) */
  readonly own?: string
  /** The notice of S for the step's own reason, while no reason of the subject outranks it */
  readonly notice?: { readonly title: string; readonly description: string }
  readonly retarget?: MenuItem
  readonly landingFixes?: readonly MenuItem[]
  /** The words of a wait as its status says them (`StepWait.label`), sentence case */
  readonly status?: string
}

/** "Safe Push" ("Safe Push · 3" with what it is built on), disabled with `blocker` */
function safePushItem(step: NextStep, context: StepContext, blocker: string | null): MenuItem {
  const lands = context.startDescription ?? describeStart("rebaseAutosquash", context.subject, step.lands, context.target)
  // a failed listing is no "no pull request": the start can't count the approvals of one, Patronus checks them
  const unlisted = formatAvailabilityHint(step.unlisted)
  return {
    id: "safe-push",
    label: formatStartLabel("rebaseAutosquash", step.lands),
    icon: ShieldCheckIcon,
    kbds: ["s"],
    disabled: blocker !== null,
    description: blocker ?? (unlisted === null ? lands : `${lands} · ${formatUnlisted(unlisted)}`),
    onSelect: context.actions.openSafePush,
  }
}

/** A quiet step: the state as its label, opening the pull request it waits in (O on the row opens it too) */
function quietItem(actions: NextStepActions, label: string, description: string, icon: MenuItem["icon"]): MenuItem {
  return { id: "open-pull-request", label, icon, kbds: ["o"], description, onSelect: actions.openPullRequest }
}

/** "Retarget #7 to master" of the open pull request `number` into `base` */
function retargetItem(step: NextStep, context: StepContext, number: number, base: string): MenuItem {
  const target = step.retarget?.target ?? context.target
  return {
    id: "retarget-pull-request",
    label: `Retarget #${number} to ${target}`,
    icon: GitPullRequestArrowIcon,
    description: `Changes the base of #${number} from ${base} to ${target} on GitHub: Patronus merges a pull request into its base`,
    onSelect: context.actions.retarget,
  }
}

/** The ids of the items of `helpItem` */
const HELP_IDS: ReadonlySet<string> = new Set(["copy-safe-push-login", "refresh-patronus"])

/**
 * What helps the step out of a read that failed (row 0: Copy Login Command, Refresh Patronus), which the popover of a
 * start it refuses offers beside the refusal; null for any other step
 */
export function failureHelpOf(step: BranchNextStep): MenuItem | null {
  const id = step.item?.id
  return step.item !== null && id !== undefined && HELP_IDS.has(id) ? step.item : null
}

/** What helps after a read failed: Copy Command of the login of the Safe Push CLI, else Refresh */
function helpItem(help: Extract<StepKind, { kind: "unavailable" }>["help"], reason: string, actions: NextStepActions): MenuItem | null {
  if (help === null) {
    return null
  }
  const copy = actions.copyLoginCommand
  if (help === "copyLoginCommand" && copy !== null) {
    return {
      id: "copy-safe-push-login",
      label: "Copy Login Command",
      icon: ClipboardCopyIcon,
      description: `${reason}: the command goes to the clipboard, for a terminal`,
      onSelect: copy,
    }
  }
  return { id: "refresh-patronus", label: "Refresh Patronus", icon: RefreshCwIcon, description: reason, onSelect: actions.refreshPatronus }
}

/**
 * Row 1′: the build of what the Safe Push lands needs a commit of a branch outside it, or the user declared that another
 * branch lands first, as Rust merged them into edges (`LandingEdge`): the first names the step, its sentence the hover
 * ("Uses 5 names of stills-codec in Stills.kt"), and its fix the click: "Needs stills-codec" restacks ("Stack lane-run
 * on stills-codec", "Unstack ui from auth"); "Restart stills-codec" of a branch whose robot failed restarts it; "Group
 * 1a2b3c4d into lane-run" of an unassigned commit groups it. A need nothing runs (a declared need of its own, a lost binding) opens the Safe Push popover,
 * which says it and starts anyway
 */
function needsBranch(kind: Extract<StepKind, { kind: "needsBranch" }>, context: StepContext): Shown {
  const [edge] = kind.edges
  // a lost binding is of no edge: the reason of the gate names it
  const decision = describeLandingRefusals(kind.refusals, context.subject)
  // an edge of the build in one sentence; a declared order in the words of the gate, which say what it holds back
  const reason = edge === undefined || edge.kind !== "build" ? (decision?.reason ?? "") : describeEdge(edge)
  const open: MenuItem = {
    id: "landing-needs",
    label: `Needs ${formatNeeded(kind.refusals[0]!)}`,
    icon: TriangleAlertIcon,
    description: reason,
    onSelect: context.actions.openSafePush,
  }
  if (edge === undefined) {
    return { kind: "needsBranch", item: open, landingFixes: [] }
  }
  const landingFixes = edgeActionItems(edge, kind.refusals, reason, context.actions)
  const [primary] = edge.actions ?? []
  const first = landingFixes[0]
  // Land Together and an unstack keep the need as the label, the action its click; the landing of X first
  // opens the popover, which shows its row beside Start Anyway; a restart or a group says itself
  if (primary === undefined || first === undefined || primary.kind === "landFirst") {
    return { kind: "needsBranch", item: { ...open, label: `Needs ${edge.needed}` }, landingFixes }
  }
  const keepsNeed = primary.kind === "landTogether" || primary.kind === "unstack"
  const item: MenuItem = { ...first, label: keepsNeed ? `Needs ${edge.needed}` : first.label, icon: keepsNeed ? TriangleAlertIcon : first.icon }
  return { kind: "needsBranch", item, landingFixes }
}

/**
 * The items of the actions of `edge` (`LandingEdge.actions`, the primary first) for every surface of the step: the slot,
 * "⋯" and the Safe Push popover; an action whose refusal the step lacks is none
 */
export function edgeActionItems(
  edge: LandingEdge,
  refusals: readonly LandingRefusal[],
  reason: string,
  actions: Pick<NextStepActions, "fixLanding" | "showSubject" | "groupCommit" | "restartRobot">,
): MenuItem[] {
  return (edge.actions ?? []).flatMap(action => {
    const item = edgeActionItem(action, refusals, reason, actions)
    return item === null ? [] : [item]
  })
}

function edgeActionItem(
  action: EdgeAction,
  refusals: readonly LandingRefusal[],
  reason: string,
  actions: Pick<NextStepActions, "fixLanding" | "showSubject" | "groupCommit" | "restartRobot">,
): MenuItem | null {
  const label = formatEdgeAction(action)
  const item = (id: string, icon: MenuItem["icon"], onSelect: () => void): MenuItem => ({ id, label, icon, description: reason, onSelect })
  switch (action.kind) {
    case "landTogether":
    case "unstack": {
      // the restack names the refusal it fixes, which the engine checks against the fresh needs
      const fix: LandingFix =
        action.kind === "landTogether" ? { kind: "restack", branch: action.branch, onto: action.onto } : { kind: "unstack", branch: action.branch, from: action.from }
      const refusal = refusals.find(it => sameJson(landingFixOf(it), fix))
      return refusal === undefined ? null : item("landing-fix", Layers2Icon, () => actions.fixLanding(refusal, action.kind === "landTogether" && action.forks))
    }
    case "landFirst":
      return item("show-subject", GitBranchIcon, () => actions.showSubject({ kind: "branch", name: action.branch }))
    case "restart":
      return item("restart-needed", RotateCcwIcon, () => actions.restartRobot(action.robot.robotId))
    case "group":
      return item("landing-fix", Layers2Icon, () => actions.groupCommit(action.commit, action.into))
    case "start":
      return item("show-subject", GitBranchIcon, () => actions.showSubject(action.subject))
  }
}

/**
 * Row 1′ while every edge of its needs waits for a running Safe Push (`afterLanding`): a wait, "Lands after
 * stills-codec" ("Restart after stills-codec" of its own failed robot), its hover the sentence of each edge; it opens
 * the plan of Landing with that edge highlighted, where the order of the starts shows; the Safe Push popover (S) keeps
 * Start Anyway in its "⋯"
 */
function landsAfter(kind: Extract<StepKind, { kind: "afterLanding" }>, context: StepContext): Shown {
  const status = formatLandsAfter(kind.needed, kind.restart !== null)
  const reason = kind.edges.map(describeEdge).join("\n")
  const item: MenuItem = { id: "lands-after", label: status, icon: ClockIcon, description: reason, onSelect: () => context.actions.showLandingEdge(kind.needed) }
  const notice = { title: `${context.subject} lands after ${kind.needed}`, description: reason }
  return { kind: "landsAfter", item, tone: "quiet", own: reason, notice, status }
}

/**
 * Row 11′: a running Safe Push lands an ancestor of it (`afterAncestor`): a wait, "Lands after auth", its hover why and
 * that a Safe Push starts beside it; it shows the branch whose robot lands a part of it. The Safe Push (its menu item, S)
 * stays enabled: its popover asks to keep that robot running
 */
function landsAfterAncestor(kind: Extract<StepKind, { kind: "afterAncestor" }>, context: StepContext): Shown {
  const landing = formatLandingSubject(kind.robot)
  const status = formatLandsAfter(landing, false)
  const reason = `${formatReason(kind.reason)}, or Safe Push starts beside it`
  const item: MenuItem = {
    id: "lands-after",
    label: status,
    icon: ClockIcon,
    description: reason,
    onSelect: () => context.actions.showSubject({ kind: "branch", name: kind.robot.branch }),
  }
  const notice = { title: `${context.subject} lands after ${landing}`, description: reason }
  return { kind: "landsAfter", item, tone: "quiet", own: reason, notice, status }
}

/**
 * Row 1′ of a branch that lands only with another subject (`landsWith`: a branch built on both, its whole stack): a
 * state, "Lands with acp", its hover the sentence of each edge and where it starts; it shows the row or the header of
 * that subject, the one place that starts it and says what holds it. "⋯" has the same way there, and its Safe Push popover
 * (S) says the need of its own start beside it
 */
function landsWith(kind: Extract<StepKind, { kind: "landsWith" }>, context: StepContext): Shown {
  const status = formatLandsWith(kind.with)
  const named = kind.with.kind === "branch" ? kind.with.name : formatWholeStack(kind.with.root)
  const edges = kind.edges.map(describeEdge).join("\n")
  // a cycle says itself what lands both
  const reason = kind.edges.every(edge => edge.state.kind === "cycle") ? edges : `${edges}\nIt lands with ${named}, whose row fixes it`
  const show = () => context.actions.showSubject(kind.with)
  const item: MenuItem = { id: "lands-with", label: status, icon: Layers2Icon, description: reason, onSelect: show }
  const notice = { title: `${context.subject} lands with ${named}`, description: reason }
  const shows: MenuItem = { id: "show-subject", label: formatShowSubject(kind.with), icon: GitBranchIcon, description: reason, onSelect: show }
  return { kind: "landsWith", item, tone: "quiet", own: reason, notice, status, landingFixes: [shows] }
}

/** Row 7: the pull request that collects the approvals, or "In #12" of the whole stack whose own Safe Push they count for */
function createPullRequest(kind: Extract<StepKind, { kind: "createPullRequest" }>, context: StepContext): Shown {
  const { subject, actions } = context
  const reason = formatApprovalBlocker("createPullRequest", kind.groups, null)
  const stack = kind.stack
  if (stack !== null) {
    const counts = `Approvals in #${stack.number}, the pull request of ${formatWholeStack(stack.root)}, count for its Safe Push only`
    const item: MenuItem = {
      id: stackItemId("open-pull-request"),
      label: `In #${stack.number}`,
      icon: GitPullRequestArrowIcon,
      description: `${reason}\n${counts}\nOpen Pull Request #${stack.number}`,
      onSelect: () => actions.openStackPullRequest(stack.root),
    }
    const notice = { title: `Safe Push of ${subject} needs a pull request`, description: `Code owners must approve in it: ${groupNames(kind.groups)} · ${counts}` }
    return { kind: "createPullRequest", item, tone: "quiet", own: reason, notice, status: `In #${stack.number}` }
  }
  const item = (kind.repository ? actions.createPullRequest : null) ?? {
    id: "create-pull-request",
    label: "Create Pull Request…",
    icon: GitPullRequestArrowIcon,
    disabled: true,
    description: "The GitHub repository of the branches is unknown",
    onSelect: () => {},
  }
  const notice = { title: `Safe Push of ${subject} needs a pull request`, description: `Code owners must approve in it: ${groupNames(kind.groups)}` }
  return { kind: "createPullRequest", item: { ...item, description: item.disabled === true ? item.description : reason }, own: reason, notice }
}

/** Row 9: Request Review… of the pull request; nobody of a group can approve: no request helps */
function requestReview(kind: Extract<StepKind, { kind: "requestReview" }>, context: StepContext): Shown {
  const reason = formatApprovalBlocker("requestReview", kind.groups, kind.number)
  const request = context.actions.requestReview ?? { id: "request-review", label: "Request Review…", icon: UserPlusIcon, onSelect: () => {} }
  const item: MenuItem = kind.noEligible
    ? { ...request, disabled: true, description: formatNoEligibleReviewer(kind.groups) }
    : request.disabled === true
      ? request
      : { ...request, description: `${reason}. ${request.description ?? ""}`.trim() }
  const notice = { title: `Safe Push of ${context.subject} waits for a review request`, description: `${groupNames(kind.groups)} · nobody is requested on #${kind.number}` }
  return { kind: "requestReview", item, own: reason, notice }
}

/**
 * Row 9″: a review bot asks for a person to read the pull request: Request Review…, the bot named; of a pull request
 * marked Safe Push When Approved, that the approval of the person starts it
 */
function personAsked(kind: Extract<StepKind, { kind: "personAsked" }>, context: StepContext): Shown {
  const reason = `${kind.by} asks for a person to read #${kind.number}`
  const then = kind.armed ? `: the Safe Push starts by itself once ${formatApprovingGroups(kind.groups)} ${approves(kind.groups)}` : ""
  const request = context.actions.requestReview ?? { id: "request-review", label: "Request Review…", icon: UserPlusIcon, onSelect: () => {} }
  const item: MenuItem = request.disabled === true ? request : { ...request, description: `${reason}${then}. ${request.description ?? ""}`.trim() }
  const notice = {
    title: `${kind.by} asks for a person to read #${kind.number}`,
    description: kind.armed ? `Safe Push of ${context.subject} starts once approved` : formatApprovingGroups(kind.groups),
  }
  return { kind: "requestReview", item, own: reason, notice }
}

/** Row merge″: what holds the merge of the pull request back, its reason the blocker of the step; a fix in red */
function mergeHeld(step: NextStep, number: number, context: StepContext): Shown {
  const reason = step.safePush?.code === "rule" ? step.safePush.reason : null
  const words = reason === null ? `The merge of #${number} waits` : formatReason(reason)
  const [label, status, icon, fix]: [string, string, MenuItem["icon"], boolean] = (() => {
    switch (reason?.code) {
      case "mergeConflict":
        return ["Conflict", "Conflict", TriangleAlertIcon, true]
      case "mergeChangesRequested":
        return ["Changes Requested", "Changes requested", MessageSquareWarningIcon, true]
      case "mergeChecksFail":
        return ["Checks Fail", "Checks fail", TriangleAlertIcon, true]
      case "mergeBehind":
        return ["Update Needed", "Behind its base", RefreshCwIcon, false]
      case "mergeHeadBehind":
        return ["Push Branch First", "Not pushed", RefreshCwIcon, false]
      case "mergeDraft":
        return ["Draft", "Draft", FileTextIcon, false]
      case "mergeNeedsApprovals":
        return ["Awaiting Approval", "Awaiting approval", ClockIcon, false]
      case "mergeChecksRunning":
        return ["Checks Running", "Checks running", ClockIcon, false]
      default:
        return ["Merge Blocked", "Merge blocked", ClockIcon, false]
    }
  })()
  const item = quietItem(context.actions, label, `${words}\nOpen Pull Request #${number}`, icon)
  const notice = { title: `The merge of #${number} of ${context.subject} waits`, description: words }
  return { kind: fix ? "changesRequested" : "awaiting", item, tone: fix ? "destructive" : "quiet", own: words, notice, status }
}

/** Row 10: someone of every missing group is asked: the wait, its hover a line per group */
function awaiting(kind: Extract<StepKind, { kind: "awaiting" }>, context: StepContext): Shown {
  const { groups, number } = kind
  const reason = formatApprovalBlocker("awaiting", groups, number)
  const hover = [...describeAwaiting(groups), `Open Pull Request #${number}`].join("\n")
  const people = awaitedPeople(groups)
  const waitsFor = people.length === 1 ? formatPerson(people[0]!) : `${people.length} reviews`
  const item = { ...quietItem(context.actions, formatAwaitingLabel(people), hover, ClockIcon), compactLabel: formatAwaitingStep(people.length) }
  const notice = { title: `Safe Push of ${context.subject} waits for ${waitsFor}`, description: `${groupNames(groups)} · requested on #${number}` }
  return { kind: "awaiting", item, tone: "quiet", own: reason, notice, status: formatAwaitingStatus(people.length) }
}

/** "approves" of one group, "approve" of several: the verb after `formatApprovingGroups` */
function approves(groups: readonly string[]): string {
  return groups.length > 1 ? "approve" : "approves"
}

/**
 * Row 7″: every missing group is one the user named (`branchdeck.autoSafePushGroups`): "Safe Push" opens the pull
 * request (or marks the open one), and the app starts the Safe Push once a new approval of its head arrives
 */
function safePushWhenApproved(step: NextStep, kind: Extract<StepKind, { kind: "safePushWhenApproved" }>, context: StepContext, general: string | null): Shown {
  const groups = formatApprovingGroups(kind.groups)
  const what = kind.number === null ? "Opens a pull request" : `Marks #${kind.number}`
  const description = general ?? `${what}: the Safe Push starts by itself once ${groups} ${approves(kind.groups)}`
  return { kind: "safePush", item: { ...safePushItem(step, context, general), description } }
}

/** Row 10″: the pull request is marked Safe Push When Approved: the wait for a new approval of its head, a state */
function startsWhenApproved(kind: Extract<StepKind, { kind: "startsWhenApproved" }>, context: StepContext): Shown {
  if (kind.state === "needsPush") {
    // the approval saw the head without the commits the remote lacks: their push asks for their review
    const reason = `#${kind.number} was approved without the newest commits of ${context.subject}`
    const item: MenuItem = {
      id: "push-for-review",
      label: "Push",
      icon: UploadIcon,
      description: `${reason}: their push asks for their review, and the Safe Push starts once approved`,
      onSelect: context.actions.push,
    }
    return { kind: "push", item, own: reason, notice: { title: reason, description: "Their push asks for their review" } }
  }
  const groups = formatApprovingGroups(kind.groups)
  const starting = kind.state === "starting"
  const status = starting ? "Starting Safe Push" : `Starts once ${groups} ${approves(kind.groups)}`
  const hover = `#${kind.number} is marked Safe Push When Approved: a new approval of its head starts the Safe Push\nOpen Pull Request #${kind.number}`
  const item = { ...quietItem(context.actions, starting ? "Starting Safe Push" : "Starts When Approved", hover, ClockIcon), compactLabel: "When Approved" }
  return { kind: "awaiting", item, tone: "quiet", status }
}

/** The items of the step of `step.kind`; `general` the reason of the subject (or what runs on the row) that holds every start back */
function show(step: NextStep, context: StepContext, general: string | null): Shown {
  const { subject, actions } = context
  const kind = step.kind
  switch (kind.kind) {
    case "hidden":
      return { kind: "hidden", item: null }
    case "settled":
      return { kind: "none", item: null }
    case "pending": {
      const { reason, from } = PENDING_FACTS[kind.fact](subject)
      // its spinner where the step will be, muted: the app reads what decides it
      const item: MenuItem = { id: "next-step-pending", label: "Checking…", disabled: true, running: true, description: reason, onSelect: () => {} }
      return { kind: "pending", item, tone: "quiet", own: reason, notice: { title: `Safe Push of ${subject} waits for ${from}`, description: reason } }
    }
    case "unavailable": {
      const reason = formatStepFailure(kind.failure)
      const restart = kind.robotId === null ? null : actions.restart
      const item = helpItem(kind.help, reason, actions) ?? { ...(restart ?? safePushItem(step, context, reason)), disabled: true, description: reason }
      return { kind: "pending", item, own: reason, notice: { title: `Safe Push of ${subject} can't start`, description: reason } }
    }
    case "needsBranch":
      return needsBranch(kind, context)
    case "afterLanding":
      return landsAfter(kind, context)
    case "afterAncestor":
      return landsAfterAncestor(kind, context)
    case "landsWith":
      return landsWith(kind, context)
    case "pickRemoteCommits": {
      if (context.wholeStack === true) {
        // nobody commits to a stack branch, so none is taken in: they are shown, with the push that replaces them
        const reason = `The remote branch of ${subject} has ${formatCommitCount(kind.count)} of someone else: a push drops ${kind.count === 1 ? "it" : "them"}`
        const item: MenuItem = { id: "next-step-review-remote", label: "Review Remote Commits…", icon: DownloadIcon, description: reason, onSelect: actions.pickRemoteCommits }
        return { kind: "pickRemoteCommits", item, own: reason, notice: { title: `${subject} lacks remote commits`, description: reason } }
      }
      // row 1″: a push, also the one before a start, would drop the work of someone else on the remote branch
      const commits = formatCommitCount(kind.count)
      const reason = `The remote has ${commits} of someone else that ${subject} doesn't: a push drops ${kind.count === 1 ? "it" : "them"}`
      const item: MenuItem = { id: "next-step-pick-remote", label: "Pick Remote Commits", icon: DownloadIcon, description: reason, onSelect: actions.pickRemoteCommits }
      return { kind: "pickRemoteCommits", item, own: reason, notice: { title: `${subject} lacks ${commits} of the remote`, description: reason } }
    }
    case "updateProject": {
      // row push′: the copy is built on the commit before the new ones of the fetched baseline, a push of it is no
      // fast-forward; Update Project rebuilds it on the new baseline, then the step offers the push
      const reason = `${kind.upstream} has new commits: Update Project rebuilds ${subject} on the new baseline before its push`
      const item: MenuItem = { id: "next-step-update-project", label: "Update Project", icon: RefreshCwIcon, description: reason, onSelect: actions.updateProject }
      return { kind: "updateProject", item, own: reason, notice: { title: `${kind.upstream} has new commits`, description: reason } }
    }
    case "restart":
      return actions.restart === null ? { kind: "safePush", item: safePushItem(step, context, general) } : { kind: "restart", item: actions.restart }
    case "robotPullRequest": {
      // nobody can tell whether the approvals count: a restart may fail again, the pull request collects them
      const item = kind.number === null ? actions.createPullRequest : quietItem(actions, "Open Pull Request", `Open Pull Request #${kind.number}`, GitPullRequestArrowIcon)
      const status = kind.number === null ? undefined : `Approvals in #${kind.number}`
      return item === null ? { kind: "safePush", item: safePushItem(step, context, general) } : { kind: "pullRequest", item, status }
    }
    case "retarget": {
      // a parent's branch: every pull request of a virtual branch goes into the target; short in its column
      const retarget = retargetItem(step, context, kind.number, kind.base)
      const reason = `Approvals in #${kind.number} don't count: its base is ${kind.base}`
      return { kind: "retarget", item: { ...retarget, compactLabel: `Retarget #${kind.number}`, description: `${reason}, a virtual branch. ${retarget.description}` }, retarget }
    }
    case "linkStack": {
      // a layer into the branch below it outside a stack of GitHub: its merge would land nothing until the stack is linked
      const reason = `#${kind.number} goes into the branch below it outside a stack of GitHub: its merge would land nothing`
      const item: MenuItem = {
        id: "link-github-stack",
        label: "Link GitHub Stack",
        compactLabel: "Link Stack",
        icon: LayersIcon,
        description: `${reason}. Links the stack: each layer into the branch below it`,
        onSelect: actions.linkStack,
      }
      return { kind: "linkStack", item, own: reason, notice: { title: `#${kind.number} of ${subject} is outside its GitHub stack`, description: reason } }
    }
    case "otherBase": {
      // another base may be meant (a release branch): the step opens the pull request, the retarget is in the menu
      const retarget = retargetItem(step, context, kind.number, kind.base)
      const reason = `Approvals in #${kind.number} don't count: its base is ${kind.base}`
      const item = { ...quietItem(actions, "Open Pull Request", `${reason}. Open Pull Request #${kind.number}`, GitPullRequestArrowIcon), id: "open-pull-request-other-base" }
      const notice = { title: `Approvals in #${kind.number} of ${subject} don't count`, description: `Its base is ${kind.base}, not ${step.retarget?.target ?? context.target}` }
      return { kind: "otherBase", item, tone: "quiet", own: reason, retarget, notice, status: `Into ${kind.base}` }
    }
    case "draft": {
      const reason = `#${kind.number} is a draft: Patronus merges it once it is ready for review`
      const item = { ...quietItem(actions, "Draft", `${reason}. Open Pull Request #${kind.number}`, FileTextIcon), id: "open-pull-request-draft" }
      return {
        kind: "draft",
        item,
        tone: "quiet",
        own: reason,
        status: "Draft",
        notice: { title: `#${kind.number} of ${subject} is a draft`, description: "Patronus merges it once it is ready for review" },
      }
    }
    case "createPullRequest":
      return createPullRequest(kind, context)
    case "changesRequested": {
      // only the changes requested by a member of a group still short of approvals block, as Patronus decides
      const reason = formatApprovalBlocker("changesRequested", kind.groups, kind.number)
      const item = quietItem(actions, "Changes Requested", `${reason}. Open Pull Request #${kind.number}`, MessageSquareWarningIcon)
      return {
        kind: "changesRequested",
        item,
        tone: "destructive",
        own: reason,
        notice: { title: `Safe Push of ${subject} waits for changes`, description: reason },
        status: "Changes requested",
      }
    }
    case "requestReview":
      return requestReview(kind, context)
    case "personAsked":
      return personAsked(kind, context)
    case "awaiting":
      return awaiting(kind, context)
    case "changesRequestedUnjudged": {
      // Patronus can't judge the approvals: GitHub tells what the pull request waits for, the start stays possible
      const reason = `${joinNames(kind.by)} requested changes on #${kind.number} · ${UNJUDGED}`
      return {
        kind: "changesRequested",
        item: quietItem(actions, "Changes Requested", `${reason}\nOpen Pull Request #${kind.number}`, MessageSquareWarningIcon),
        tone: "destructive",
        status: "Changes requested",
      }
    }
    case "awaitingUnjudged": {
      const { reviewers, number } = kind
      const reason = `Waits for ${joinNames(reviewers)} on #${number} · ${UNJUDGED}`
      const label = reviewers.length === 1 ? `Awaiting ${reviewers[0]!}` : `Awaiting ${reviewers.length} Reviews`
      const item = { ...quietItem(actions, label, `${reason}\nOpen Pull Request #${number}`, ClockIcon), compactLabel: formatAwaitingStep(reviewers.length) }
      return { kind: "awaiting", item, tone: "quiet", status: formatAwaitingStatus(reviewers.length) }
    }
    case "safePush":
      return { kind: "safePush", item: safePushItem(step, context, general) }
    case "safePushWhenApproved":
      return safePushWhenApproved(step, kind, context, general)
    case "startsWhenApproved":
      return startsWhenApproved(kind, context)
    case "pushToBaseline": {
      // the repository lands by a push of the copy into the target: the start of the row, by the route Rust decides
      const label = formatPushToBaselineLabel(kind.target, step.lands)
      const description = general ?? context.startDescription ?? describePushToBaseline(subject, step.lands, kind.target)
      return { kind: "safePush", item: { ...safePushItem(step, context, general), id: "push-to-baseline", label, icon: GitMergeIcon, description } }
    }
    case "openPullRequest": {
      // row pr: GitHub merges a pull request, so the step is its creation
      const reason = `${subject} has no open pull request: GitHub merges it once you create one`
      const item = actions.createPullRequest ?? {
        id: "create-pull-request",
        label: "Create Pull Request…",
        icon: GitPullRequestArrowIcon,
        disabled: true,
        description: "The GitHub repository of the branches is unknown",
        onSelect: () => {},
      }
      const notice = { title: `${subject} needs a pull request`, description: reason }
      return { kind: "createPullRequest", item: { ...item, description: item.disabled === true ? item.description : reason }, own: reason, notice }
    }
    case "mergePullRequest": {
      // row merge: GitHub merges the pull request now, or once its checks pass; the start of the row
      const label = formatMergeLabel(kind.number, kind.auto)
      const description = general ?? context.startDescription ?? describeMerge(subject, step.lands, kind.number, context.target, kind.method, kind.auto)
      return { kind: "safePush", item: { ...safePushItem(step, context, general), id: "merge-pull-request", label, icon: GitMergeIcon, description } }
    }
    case "autoMerging": {
      // row merge′: GitHub merges it by itself once its checks pass; Cancel Auto-Merge is in the menus
      const reason = `GitHub merges #${kind.number} by ${formatMergeMethod(kind.method)} once its checks pass`
      const item = quietItem(actions, "Merges when checks pass", `${reason}\nOpen Pull Request #${kind.number}`, ClockIcon)
      return {
        kind: "awaiting",
        item,
        tone: "quiet",
        own: reason,
        notice: { title: `#${kind.number} of ${subject} merges by itself`, description: reason },
        status: "Merges when checks pass",
      }
    }
    case "mergeHeld":
      return mergeHeld(step, kind.number, context)
  }
}

/**
 * The field of the pull request each of these actions writes: a retarget and a review request of one pull request run
 * side by side (`OperationKey.resources`)
 */
const PULL_REQUEST_FIELDS: Readonly<Record<string, string>> = { "retarget-pull-request": "base", "request-review": "reviewers" }

/**
 * Whether the step `id` writes another field of the pull request than the running action `busy` writes: none of the
 * fields `busy` names (a review request that pushes first may retarget too, so it names the base as well)
 */
function writesOtherField(id: string | undefined, busy: NextStepBusy): boolean {
  const field = id === undefined ? undefined : PULL_REQUEST_FIELDS[id]
  return field !== undefined && busy.resources !== undefined && !busy.resources.some(resource => resource.endsWith(`:${field}`))
}

/**
 * An item while `busy` runs on the row: the action of the slot running itself (a retarget, a restart), else waiting for
 * it, unless it writes another field of the pull request (a retarget during a review request); a quiet step only opens
 * the pull request and stays
 */
function withBusy(item: MenuItem, tone: NextStepTone, busy: NextStepBusy): MenuItem {
  const reason = `${busy.label}…`
  if (item.id === busy.id) {
    return { ...item, running: true, disabled: true, description: reason }
  }
  return tone === "default" && item.disabled !== true && !writesOtherField(item.id, busy) ? { ...item, disabled: true, description: reason } : item
}

/** The kinds of the rows a step stands on before any of its own items: what runs on the row lies over none of them */
const BARE: ReadonlySet<NextStepKind> = new Set(["hidden", "none", "pending"])

/**
 * The next step `step` of a subject in the page's words (see `NextStepKind`): its items, why every Safe Push and Dry
 * Run can't start (a reason of the subject first, then what runs on the row, then the step's own), the notice of S, what
 * landed it. Pure: the context carries the words' facts and the actions, so every surface renders the same items.
 */
export function presentNextStep(step: NextStep, context: StepContext): BranchNextStep {
  const { busy, forStart } = context
  const running = busy === null ? null : `${busy.label}…`
  // a start reads only a fresh answer of the readiness: one still to come or a stale one holds nothing back, the start
  // waits for it itself
  const readinessWaits = forStart && (step.staleReadiness || (step.kind.kind === "pending" && step.kind.fact === "readiness"))
  const general = isOwn(step.safePush) ? running : formatStepBlocker(step.safePush!)
  const shown = show(step, context, general)
  const blockerOf = (blocker: StepBlocker | null): string | null => {
    if (!isOwn(blocker)) {
      return formatStepBlocker(blocker!)
    }
    if (running !== null || blocker === null || readinessWaits) {
      return running
    }
    return blocker.code === "staleReadiness" ? STALE_READINESS : (shown.own ?? null)
  }
  const safePushBlocker = blockerOf(step.safePush)
  const rule = step.safePush?.code === "rule" ? step.safePush.reason : null
  const runsOnCommit = rule?.code === "lastCommit" && rule.mode === "rebaseAutosquash" && !rule.canceling ? rule.robotId : null
  const tone = shown.tone ?? "default"
  const stale = step.safePush?.code === "staleReadiness" && !readinessWaits
  const ownNotice = general !== null ? undefined : stale ? { title: `Safe Push of ${context.subject} waits for Patronus`, description: STALE_READINESS } : shown.notice
  const notice = safePushBlocker === null || shown.kind === "hidden" ? null : (ownNotice ?? { title: `Safe Push of ${context.subject} can't start`, description: safePushBlocker })
  let item = shown.item
  // a step of a stale answer stays, its action waits for the new one; a quiet step only opens the pull request
  if (item !== null && step.staleReadiness && !forStart && tone === "default" && item.disabled !== true) {
    item = { ...item, disabled: true, description: STALE_READINESS }
  }
  let retarget = shown.retarget ?? null
  let landingFixes = shown.landingFixes ?? []
  if (busy !== null && landingFixes.length > 0) {
    // what runs on the row (the fix itself, waiting in the session for the fresh needs, or a rewrite before it) holds
    // the actions of the slot and of "⋯" alike: a second press would ask a second rewrite
    if (item !== null && landingFixes.some(fix => fix.id === item!.id)) {
      item = { ...item, disabled: true, description: running! }
    }
    landingFixes = landingFixes.map(fix => ({ ...fix, disabled: true, description: running! }))
  }
  if (busy !== null && !BARE.has(shown.kind)) {
    item = item === null ? null : withBusy(item, tone, busy)
    // the retarget the menu offers beside the step runs too
    retarget = retarget !== null && retarget.id === busy.id ? { ...retarget, running: true, disabled: true, description: running! } : retarget
  }
  const wait: StepWait | null =
    step.wait === true && shown.item !== null
      ? { label: shown.status ?? shown.item.compactLabel ?? shown.item.label, description: shown.item.description ?? "", icon: shown.item.icon, tone, open: shown.item.onSelect }
      : null
  return {
    kind: shown.kind,
    item,
    wait,
    tone,
    safePushBlocker,
    dryRunBlocker: blockerOf(step.dryRun),
    runsOnCommit,
    subjectBlocker: general,
    needsReadiness: step.needsReadiness,
    waitsFor: step.kind.kind === "pending" ? step.kind.fact : null,
    notice,
    retarget,
    withoutReview: step.withoutReview === null ? null : { blocker: blockerOf(step.withoutReview.blocker) },
    landed: formatLandedWhole(step.landed),
    landingFixes,
  }
}

/**
 * Why the step holds a start in `mode` back, as Rust's next step says it: a Dry Run by its own blocker; a Safe Push that
 * skips the approvals (`skipsApprovals`: Start Without Review, a profile known to skip the review) by the reasons of the
 * subject on every row (`subjectBlocker`: a sync, a failure, no commits, the robots, parked, landed, what runs on the
 * row; a decision has no fact of a sync), never by the step's own (the approvals it goes without, a draft or another
 * base no start through the API reads); its decision says the rest. The one rule of the click and of the read of a
 * start (`requestSafePush`, `readSafePush`)
 */
export function startStepBlocker(step: BranchNextStep, mode: "rebaseAutosquash" | "dryRun", skipsApprovals: boolean): string | null {
  if (mode === "dryRun") {
    return step.dryRunBlocker
  }
  return skipsApprovals ? step.subjectBlocker : step.safePushBlocker
}

/** How the step holds a start back (`startStepHold`): a refusal it says, or a fact it waits for */
export interface StartStepHold {
  /** Why the step refuses the start (`startStepBlocker`); null: it doesn't */
  readonly refuses: string | null
  /** What the step waits for before it decides ("Waits for the answer of Patronus"); null: it waits for nothing */
  readonly waits: string | null
}

/**
 * `startStepBlocker` split by what it is: a step that waits for a fact (row 0, `waitsFor`) with no reason of the subject
 * and nothing running on the row holds the start back only until the fact came, a wait, never a refusal, as each fact
 * without an answer is to the plan of the start; any other blocker refuses
 */
export function startStepHold(step: BranchNextStep, mode: "rebaseAutosquash" | "dryRun", skipsApprovals: boolean): StartStepHold {
  const blocker = startStepBlocker(step, mode, skipsApprovals)
  return blocker !== null && step.waitsFor !== null && step.subjectBlocker === null ? { refuses: null, waits: blocker } : { refuses: blocker, waits: null }
}

/** The step of a subject the view has none of yet (no row): no slot, nothing to say against a start, which decides itself */
export const NO_NEXT_STEP: BranchNextStep = {
  kind: "hidden",
  item: null,
  wait: null,
  tone: "default",
  safePushBlocker: null,
  dryRunBlocker: null,
  runsOnCommit: null,
  subjectBlocker: null,
  needsReadiness: false,
  waitsFor: null,
  notice: null,
  retarget: null,
  withoutReview: null,
  landed: null,
  landingFixes: [],
}
