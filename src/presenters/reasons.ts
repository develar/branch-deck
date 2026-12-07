// The page's words of the reasons Rust decides (`Reason` of `domain_policy`: holds, starts, restarts): one formatter per
// code, so a code Rust gives is one the page words (`crates/domain-policy/reasons.json`, `reasons.test.ts`). The field a
// reason is read from adds the words of its context: a hold of a stack branch says "nothing of it is left to push"
// (`formatStackHold`), a start check carries the reason of a disabled action (`startCheck`).
import type { HoldKind, Landed, PatronusPushMode, Reason, RobotOf } from "@/lib/bindings"
import { formatCommitCount } from "@/lib/commit"
import { formatShortHash } from "@/lib/hash"
import { formatParkedBlocker } from "@/lib/parked"
import type { PushHold } from "@/lib/patronus"
import { formatLandingSubject, formatPushMode } from "@/lib/patronus"
import { joinNames } from "@/lib/text"
import { formatStackBranchConflict, formatWholeStack } from "@/lib/whole-stack"
import { describeLandingRefusal } from "@/presenters/landing"

/** Whether a Safe Push or a Dry Run can start; `reason` says why not, for the hover of a disabled action */
export type RobotStartCheck = { ok: true } | { ok: false; reason: string }

/** A start check of a reason Rust gave (`landing.start`, `landing.dryRun`, a restart's `refusal`): none starts */
export function startCheck(reason: Reason | null | undefined): RobotStartCheck {
  return reason == null ? { ok: true } : { ok: false, reason: formatReason(reason) }
}

/** The words of a reason, or null without one */
export function formatReasonOrNull(reason: Reason | null | undefined, statusText?: (branch: string) => string): string | null {
  return reason == null ? null : formatReason(reason, statusText)
}

function landingWait(landing: { readonly branch: string; readonly wholeStack?: boolean }, mode: PatronusPushMode): string {
  return `A ${formatPushMode(mode)} of ${formatLandingSubject(landing)} is running: wait until it merges`
}

function landingReason(
  branchName: string,
  by: { readonly branch: string; readonly wholeStack?: boolean },
  mode: PatronusPushMode,
  commits: number | undefined,
  startedBy?: string,
): string {
  const what = commits === undefined ? branchName : `${formatCommitCount(commits)} of ${branchName}`
  return `A ${formatPushMode(mode)} of ${formatLandingSubject(by)}${startedByWords(startedBy)} is running: it lands ${what} with it`
}

/**
 * The popover line of a running Safe Push of another subject that lands the same commits, which a start keeps running
 * beside it (`keepsRobotRunning` of the plan, its `reason` a `descendant` or an `ancestor`): "Runs beside the Safe Push of
 * oauth, which lands 2 commits of auth too: the one that merges second rebases onto the first or fails."
 */
export function describeKeptRobot(reason: Reason, subject: string): string {
  const both = "the one that merges second rebases onto the first or fails."
  switch (reason.code) {
    case "descendant": {
      const commits = reason.carried?.commits.length
      const what = commits === undefined ? subject : `${formatCommitCount(commits)} of ${subject}`
      return `Runs beside the ${formatPushMode(reason.mode)} of ${formatLandingSubject(reason.by)}, which lands ${what} too: ${both}`
    }
    case "ancestor":
      return `Runs beside the ${formatPushMode(reason.mode)} of ${formatLandingSubject(reason.landing)}, which lands ${formatLandingSubject(reason.landing)} too: ${both}`
    default:
      return `${formatReason(reason)}: ${both}`
  }
}

/** " that Jane Doe started": who started a robot of someone else, after what it is of; nothing for the user's own */
function startedByWords(startedBy: string | null | undefined): string {
  return startedBy == null ? "" : ` that ${startedBy} started`
}

/** What the words of a hold read of it and of its robot */
interface HoldWords {
  readonly kind: HoldKind
  readonly branch: string
  readonly wholeStack?: boolean
  readonly mode: PatronusPushMode
  readonly target: string
  readonly commits?: number
  /** Who started the robot when it is not the user */
  readonly startedBy?: string
}

/**
 * What landed a subject (`landedStates` of the view, `domain_policy::landed::landed_state`): "Landed in origin/master"
 * (the fetched baseline), "Landed in master with oauth", "Landed in master with login and the whole air stack" (merged
 * Safe Pushes), "Merged by Patronus" (its own robot), "Pull request #7 is merged" (GitHub merged it with its commits)
 */
export function formatLanded(landed: Landed): string {
  switch (landed.by.kind) {
    case "baseline":
      return `Landed in ${landed.by.upstream}`
    case "robots":
      return formatRobotsLanded(landed.by.by, landed.by.own, landed.by.target)
    case "pullRequest":
      return `Pull request #${landed.by.number} is merged`
  }
}

/** `formatLanded` of a subject all of which landed; null while work is left after what landed, or nothing did */
export function formatLandedWhole(landed: Landed | null | undefined): string | null {
  return landed == null || landed.after.length > 0 ? null : formatLanded(landed)
}

/** "Landed in master with login and the whole air stack", each subject once; of the subject's own robot "Merged by Patronus" */
export function formatRobotsLanded(by: readonly RobotOf[], own: boolean, target: string): string {
  return own ? "Merged by Patronus" : `Landed in ${target} with ${joinNames([...new Set(by.map(it => formatLandingSubject(subjectOf(it))))])}`
}

/** "Landed in master with oauth", of its own robot "Merged by Patronus" */
function landedWords(target: string, by: { readonly branch: string; readonly wholeStack?: boolean }, own: boolean): string {
  return own ? "Merged by Patronus" : `Landed in ${target} with ${formatLandingSubject(by)}`
}

function holdWords(branchName: string, hold: HoldWords): string {
  switch (hold.kind) {
    case "landed":
      return `${landedWords(hold.target, hold, hold.branch === branchName && hold.wholeStack !== true)}: nothing of it is left to push`
    case "own":
      return `A ${formatPushMode(hold.mode)} of ${branchName}${startedByWords(hold.startedBy)} is running: wait until it merges, or restart it on the current branch`
    case "span":
      return landingReason(branchName, hold, hold.mode, hold.commits, hold.startedBy)
  }
}

/**
 * Why a held branch offers no push (`PushHold`): "A Safe Push of auth is running: wait until it merges, or restart it
 * on the current branch", "A Safe Push of oauth is running: it lands auth with it", "Landed in master with oauth:
 * nothing of it is left to push"; of a robot someone else started "A Safe Push of auth that Jane Doe started is running: …"
 */
export function formatPushHoldReason(branchName: string, hold: PushHold): string {
  const startedBy = hold.robot.startedBy
  return holdWords(branchName, { ...hold, mode: hold.robot.pushMode, target: hold.robot.targetBranch, ...(startedBy != null && { startedBy }) })
}

function stackHeldWords(root: string, mode: PatronusPushMode): string {
  return `A ${formatPushMode(mode)} of ${formatWholeStack(root)} is running: wait until it merges, or restart it on the current stack`
}

/** A robot of a reason, as the words of a subject name it */
function subjectOf(of: RobotOf): { readonly branch: string; readonly wholeStack?: boolean } {
  return of.wholeStack ? { branch: of.branch, wholeStack: true } : { branch: of.branch }
}

type Words = { readonly [C in Reason["code"]]: (reason: Extract<Reason, { code: C }>, statusText: (branch: string) => string) => string }

const words = {
  blocked: ({ by }) => (by === null ? "Blocked: fix the parent branch first" : `Blocked by ${by}: fix it first, then sync`),
  lastCommit: ({ mode, canceling }) => `A ${formatPushMode(mode)} of the last commit is ${canceling ? "still canceling" : "running"}`,
  descendant: ({ branch, by, mode, carried }) => landingReason(branch, subjectOf(by), mode, carried?.commits.length),
  ancestor: ({ landing, mode }) => landingWait(subjectOf(landing), mode),
  landed: ({ by, own, target }) => landedWords(target, subjectOf(by), own),
  held: ({ branch, hold, mode, target }) => {
    const commits = hold.carried?.commits.length
    const startedBy = hold.startedBy
    return holdWords(branch, {
      kind: hold.kind,
      ...subjectOf(hold.by),
      mode,
      target,
      ...(commits !== undefined && { commits }),
      ...(startedBy != null && { startedBy }),
    })
  },
  noStackBranch: ({ root }) => `The ${root} stack has no stack branch: only a stack that forks builds one`,
  stackNotBuilt: ({ state, blockedBy, conflict, error }) => {
    switch (state) {
      case "Built":
        return "The stack branch is not built yet: sync first"
      case "Blocked":
        return blockedBy === null ? "A branch of the stack is blocked: fix it first, then sync" : `Blocked by ${blockedBy}: fix it first, then sync`
      case "Conflict":
        return formatStackBranchConflict(conflict)
      case "Stale":
        return error ?? "The stack branch is not up to date: sync first"
    }
  },
  stackParked: ({ member }) => `Holds parked ${member}: land the stack in pieces`,
  stackLanded: ({ by, own, target }) => formatRobotsLanded(by, own, target),
  stackHeld: ({ root, mode }) => stackHeldWords(root, mode),
  cantPush: ({ branch }, statusText) => `${branch} can't be pushed: ${statusText(branch) === "" ? "it failed to sync" : statusText(branch)}`,
  dropsRemote: ({ branch, behind }) =>
    `The remote branch of ${branch} has ${behind === 1 ? "a commit" : `${behind} commits`} that ${branch} lacks: push it from its row, which shows ${behind === 1 ? "it" : "them"}`,
  rewrittenSincePush: ({ branch }) => `${branch} was rewritten since its push: it pushes whole`,
  parked: ({ with: parent, note }) => formatParkedBlocker({ with: parent, note }),
  landedIn: ({ upstream }) => `Landed in ${upstream}`,
  pullRequestMerged: ({ number }) => `Pull request #${number} is merged`,
  pullRequestOpen: ({ number }) => `Pull request #${number} is open: Open Pull Request shows it`,
  needsPush: ({ branch }) => `${branch} has commits the remote lacks: the review request pushes them first`,
  // of a review after landing the user picks (no groups): none picked
  noReviewer: ({ groups }) =>
    groups.length === 0
      ? "Add a reviewer: a review after landing asks at least one"
      : `Patronus names no code owner with a GitHub login of ${joinNames(groups)}: choose the reviewers`,
  unprotected: ({ target }) => `Patronus does not push into ${target}`,
  draft: ({ number }) => `#${number} is a draft: Patronus merges it once it is ready for review`,
  profileCountsNoApprovals: ({ number, profile }) =>
    `${profile} doesn't skip the code-owner review, and a start with it goes through the API, where the approvals of #${number} don't count`,
  otherBase: ({ number, base }) => `Approvals in #${number} don't count: its base is ${base}`,
  approvalsMissing: () => "Patronus checks the approvals when the robot starts and fails without them",
  dismissesApprovals: ({ number }) => `The push dismisses the approvals of #${number}: push first, then ask for the review again`,
  landingRefused: ({ refusal }) => describeLandingRefusal(refusal, refusal.branch),
  targetConflict: ({ commit, files }) => `${formatShortHash(commit)} conflicts in ${joinNames(files)} with the newest target: Patronus would fail the robot at once`,
  notPatronus: () => "origin is neither on Space nor on GitHub: no Patronus robot lands it",
  noWriteAccess: ({ repository, target }) => `You have no write access to ${repository}: someone who has lands it into ${target}`,
  baselineRequiresPullRequest: ({ target }) => `${target} takes changes only through a pull request`,
  baselineRequiresMergeQueue: ({ target }) => `${target} takes changes only through the merge queue`,
  baselineRestrictsUpdates: ({ target }) => `${target} takes updates only from the users its rules let bypass them`,
  baselineRequiresSignatures: ({ target }) => `${target} takes only signed commits, and the copies Branch Deck writes are unsigned`,
  baselineRequiresStatusChecks: ({ target }) => `${target} requires status checks: a push lands without them`,
  localBaseline: ({ baseline }) => `The baseline ${baseline} is a local branch: no remote branch takes the push`,
  gitHubMirror: ({ repository }) => `${repository} is a mirror origin doesn't push to: a merge there lands nothing`,
  notOnGitHub: () => "The pull requests of the branches are not on GitHub",
  dryRunNeedsPatronus: () => "A Dry Run is a robot of Patronus: the repository lands without one",
  baselineRefusedPush: ({ target, message }) => `The server refused a push into ${target} before: ${message}`,
  baselineAhead: ({ upstream }) => `${upstream} has new commits: Update Project rebuilds the copy on the new baseline`,
  keptLandsNothing: () => "Not in master: Reapply it to land it",
  keptCheckedOut: ({ branch }) => `A worktree has ${branch} checked out`,
  layerNotLinked: ({ number, parent }) => `#${number} goes into ${parent} outside a stack of GitHub: its merge would land nothing, link the stack first`,
  layerRebased: ({ branch, number, target }) => `GitHub moved #${number} of ${branch} onto ${target} after the layers below it merged: Update Project first`,
  noPullRequestToMerge: ({ branch }) => `${branch} has no open pull request: create one, GitHub merges it`,
  mergedIntoBranch: ({ number, base, target }) => `#${number} was merged into ${base}, not ${target}: create a pull request into ${target} to land it`,
  mergeDraft: ({ number }) => `#${number} is a draft: mark it ready for review on GitHub first`,
  mergeConflict: ({ number }) => `#${number} conflicts with its base: GitHub can't merge it`,
  mergeBehind: ({ number, target }) => `${target} requires #${number} to be up to date with it: Update Project, then Push Branch`,
  mergeNeedsApprovals: ({ number }) => `#${number} waits for the approvals its base requires`,
  mergeChangesRequested: ({ number, by }) => (by.length === 0 ? `Changes are requested on #${number}` : `${joinNames(by)} requested changes on #${number}`),
  mergeChecksFail: ({ number }) => `Required checks of #${number} fail`,
  mergeChecksRunning: ({ number }) => `Required checks of #${number} still run, and the repository allows no auto-merge`,
  mergeBlocked: ({ number }) => `The rules of its base hold the merge of #${number} back`,
  mergeHeadBehind: ({ number }) => `#${number} shows an older commit, and the repository allows no auto-merge: Push Branch first`,
  showNeedsApprovals: ({ groups }) => `The code owners of ${joinNames(groups)} must approve it before it lands: ask for the review in a pull request`,
  showNeedsPatronus: () => "A review after landing opens with a Safe Push of Patronus: the repository lands without one",
  showLandsStack: ({ lands }) => `The Safe Push lands ${joinNames(lands)}: a review after landing reviews one branch`,
  showReviewOpen: ({ number }) => `Its review after landing #${number} is open: a fix lands by Safe Push and goes into it`,
  showNothingLanded: ({ branch }) => `Nothing tells the commit that landed ${branch}: its robot and its pull request are not listed`,
  reviewNotApproved: ({ number, waiting }) =>
    waiting.length === 0 ? `The review after landing #${number} asked nobody yet` : `${joinNames(waiting)} has not approved the review after landing #${number}`,
} satisfies Words as Words

/**
 * The page's words of `reason`. `statusText` names why the sync did not build a branch (its row's status text), for
 * the push an action can't make (`cantPush`)
 */
export function formatReason(reason: Reason, statusText: (branch: string) => string = () => ""): string {
  return (words[reason.code] as (reason: Reason, statusText: (branch: string) => string) => string)(reason, statusText)
}

/**
 * Why the stack branch of a whole stack is not pushed (a held `StackBranchAlong`, Rust's hold of the table as it is): a
 * parked member, merged Safe Pushes that landed every branch of it ("Landed in master with deploy and side-test: nothing
 * of it is left to push"), its own robot, a stack branch the sync did not build; null while nothing holds it
 */
export function formatStackHold(reason: Reason | null | undefined): string | null {
  if (reason == null) {
    return null
  }
  const text = formatReason(reason)
  return reason.code === "stackLanded" ? `${text}: nothing of it is left to push` : text
}
