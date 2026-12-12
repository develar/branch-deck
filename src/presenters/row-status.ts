// The page's words of the Status cell of a branch row as Rust decides it (`RowStatus` of the view's `nextSteps`,
// `domain_policy::row_status`; openspec/specs/branch/branch-row/spec.md, "Status cell"): what it says first, and the exceptional
// facts that stay beside it as a mark whose hover names them, so a running robot never hides a block or a conflict, nor
// they the robot. It decides nothing: a sync running lays over the cell as it passes, and a cell without a fact says
// the push state of the branch or what its sync did.
import type { FailingCheck, PatronusRobot, RowFact, RowStatus, ShownState } from "@/lib/bindings"
import { formatCommitCount } from "@/lib/commit"
import { formatFailingCheck, formatFailingChecksShort } from "@/lib/failing-checks"
import { landedBranchDescription } from "@/lib/landed"
import type { ParkedState } from "@/lib/parked"
import { formatParkedLabel } from "@/lib/parked"
import { formatLandingSubject, formatPushMode } from "@/lib/patronus"
import { getPushColor } from "@/lib/push-summary"
import { buildRemoteStatusTexts } from "@/lib/remote-status"
import type { StatusTexts } from "@/lib/remote-status"
import { stackProblemOf } from "@/lib/stack"
import { joinNames } from "@/lib/text"
import { describeRegenerate, formatRegenerate } from "@/presenters/landing"
import type { StepWait } from "@/presenters/next-step"
import type { Branch } from "@/stores/branch-sync"

/**
 * What the first column of the cell shows: the robot of the row, the running Safe Push of another subject that lands it
 * (`presentLandsWith`), its parked state, the state its next step waits in (worded by the step, `BranchNextStep.wait`),
 * or a status text
 */
export type RowCell =
  | { readonly kind: "robot"; readonly running: boolean }
  | { readonly kind: "landsWith"; readonly fact: LandsWithFact }
  | { readonly kind: "parked" }
  | { readonly kind: "wait" }
  | { readonly kind: "text"; readonly texts: StatusTexts }

/**
 * "lands with oauth · 2 commits not in it": a running Safe Push of a branch built on the branch, or of its whole stack,
 * lands it (`RowFact.landsWith`); what its commit lacks of the branch (`after`) and a failing check after it, each in its
 * colour; `label` reads it aloud with the mode of the robot, `tooltip` says what it means
 */
export interface LandsWithWords {
  /** "lands with oauth", "lands with the whole air stack" */
  readonly text: string
  /** " · 2 commits not in it", in `warning`; null when its commit has all of the branch or the content doesn't tell */
  readonly after: string | null
  /** " · failing", in `error`: a required check of it failed */
  readonly failing: string | null
  /**
   * " · Air Tests failing", " · 2 checks failing", in `warning`: checks of it failed every attempt so far, which
   * Patronus retries; null when none, or when it is `failing`
   */
  readonly checks: string | null
  readonly label: string
  readonly tooltip: string
}

/** A running Safe Push of another subject lands the branch */
export type LandsWithFact = Extract<RowFact, { kind: "landsWith" }>

/**
 * The words of a running Safe Push of another subject that lands the branch (`RowFact.landsWith`), with its checks that
 * failed every attempt so far (`RepositoryPatronus.failingChecks`)
 */
export function presentLandsWith(fact: LandsWithFact, robot: PatronusRobot | undefined, failingChecks: readonly FailingCheck[] = []): LandsWithWords {
  const subject = formatLandingSubject({ branch: fact.by.branch, wholeStack: fact.by.wholeStack })
  const mode = robot === undefined ? "Safe Push" : formatPushMode(robot.pushMode)
  const text = `lands with ${subject}`
  const after = fact.after == null || fact.after === 0 ? null : ` · ${formatCommitCount(fact.after)} not in it`
  const failing = fact.failing ? " · failing" : null
  const checks = fact.failing || failingChecks.length === 0 ? null : ` · ${formatFailingChecksShort(failingChecks)}`
  const lines = [`A ${mode} of ${subject} lands this branch with it`]
  if (after !== null) {
    lines.push(`${formatCommitCount(fact.after ?? 0)} of the branch came after it started: the next Safe Push lands ${fact.after === 1 ? "it" : "them"}`)
  }
  if (failing !== null) {
    lines.push("A required check of it failed: it won't merge")
  }
  if (checks !== null) {
    lines.push(...failingChecks.map(formatFailingCheck))
  }
  return { text, after, failing, checks, label: `${mode}: ${text}${after ?? ""}${failing ?? ""}${checks ?? ""}`, tooltip: lines.join("\n") }
}

/** The mark beside the first column: the colour of its strongest fact, and a line of each fact on its hover */
export interface RowMark {
  readonly color: "error" | "warning" | "success"
  readonly lines: readonly string[]
}

/**
 * What the cell words beside the view: the branch, the baseline that landed it (`useLandedIn`), its robot, parked, and
 * the state its next step waits in (`BranchNextStep.wait`), null while the step is an action or not presented
 */
export interface RowContext {
  readonly branch: Branch
  readonly landedIn: string | null
  readonly robot: PatronusRobot | undefined
  readonly parked: ParkedState | null
  readonly wait: StepWait | null
  /** The running robot of another subject that lands the branch (`useLandingSpan`), which `RowFact.landsWith` names */
  readonly landing?: PatronusRobot
  /**
   * The baseline on the remote ("master" of "origin/master"), which the words of a remote on an older baseline name
   * (`RemoteStatus.olderBase`); "baseline" without it
   */
  readonly target?: string
}

/** The first column of the Status cell of a branch row */
export function presentRowCell(status: RowStatus | undefined, context: RowContext): RowCell {
  const { branch } = context
  if (branch.status === "Syncing") {
    return { kind: "text", texts: syncTexts(branch) }
  }
  const main = status?.main ?? null
  if (main?.kind === "robot" && context.robot !== undefined) {
    return { kind: "robot", running: main.running }
  }
  if (main?.kind === "landsWith") {
    return { kind: "landsWith", fact: main }
  }
  if (main?.kind === "parked" && context.parked !== null) {
    return { kind: "parked" }
  }
  if (main?.kind === "wait") {
    return { kind: "wait" }
  }
  return { kind: "text", texts: main === null ? pushTexts(branch) : factTexts(main, context) }
}

/** The mark of the facts beside the first column; null without one, and while a sync lays over the cell */
export function presentRowMark(status: RowStatus | undefined, context: RowContext): RowMark | null {
  const also = status?.also ?? []
  if (also.length === 0 || context.branch.status === "Syncing") {
    return null
  }
  const colors = also.map(markColor)
  const color = colors.includes("error") ? "error" : colors.includes("warning") ? "warning" : "success"
  return { color, lines: also.map(fact => factTexts(fact, context).tooltip) }
}

/**
 * The status of the branch preview, which shows its robot apart: a sync running, the first fact of the cell that is not
 * the robot, else the push state. The preview says "up to date" too: it is never quiet
 */
export function presentPreviewStatus(status: RowStatus | undefined, context: RowContext): StatusTexts {
  const { branch } = context
  if (branch.status === "Syncing") {
    return syncTexts(branch)
  }
  const facts = status === undefined ? [] : [...(status.main === null ? [] : [status.main]), ...status.also]
  const shown = facts.find(fact => fact.kind !== "robot")
  const texts = shown === undefined ? pushTexts(branch, context.target) : factTexts(shown, context)
  return { ...texts, quiet: undefined }
}

/** "syncing 3/10…": the sync builds the branch anew */
function syncTexts(branch: Branch): StatusTexts {
  const progress = `${branch.processedCount}/${branch.commitCount}`
  return { text: `syncing ${progress}…`, tooltip: `Syncing ${progress}…`, color: "neutral" }
}

/**
 * The push state, in the colour of the push button; up to date needs no action: quiet. Without a remote status, what
 * the sync did
 */
function pushTexts(branch: Branch, target?: string): StatusTexts {
  if (branch.remoteStatus != null) {
    const options = target === undefined ? {} : { target }
    const texts = { ...buildRemoteStatusTexts(branch.remoteStatus, branch.stack?.effectiveBase ?? null, options), color: getPushColor(branch) ?? "neutral" }
    return branch.remoteStatus.action.kind === "upToDate" ? { ...texts, quiet: true } : texts
  }
  switch (branch.status) {
    case "Created":
      return { text: "created", tooltip: "Branch created", color: "success" }
    case "Updated":
      return { text: "updated", tooltip: "Branch updated", color: "primary" }
    default:
      return { text: "unchanged", tooltip: "No changes", color: "neutral" }
  }
}

/** The words of a fact of the cell */
function factTexts(fact: RowFact, { branch, landedIn, robot, parked, wait, landing }: RowContext): StatusTexts {
  switch (fact.kind) {
    // work in flight of another subject: its push waits for that robot
    case "landsWith": {
      const words = presentLandsWith(fact, landing)
      return {
        text: `${words.text}${words.after ?? ""}${words.failing ?? ""}`,
        tooltip: words.tooltip,
        color: fact.failing ? "error" : fact.after != null && fact.after > 0 ? "warning" : "primary",
      }
    }
    // the step it waits in: "Awaiting review", "Changes requested" in red; without its words yet, the push state
    case "wait":
      return wait === null ? pushTexts(branch) : { text: wait.label, tooltip: wait.description, color: wait.tone === "destructive" ? "error" : "neutral" }
    case "syncFailed": {
      // a stack problem: its label, its message on hover
      if (fact.status === "AnalyzingConflict") {
        return { text: branch.statusText, tooltip: branch.statusText || "Analyzing conflict…", color: "warning", badge: true }
      }
      const problem = fact.status === "Error" ? stackProblemOf(branch) : null
      return { text: branch.statusText, tooltip: problem?.message ?? (branch.statusText || "Error"), color: "error", badge: true }
    }
    // not an error of its own, so muted; its ref is left as it was
    case "blocked":
      return {
        text: fact.by === null ? "blocked" : `blocked by ${fact.by}`,
        tooltip: branch.statusText || (fact.by === null ? "Blocked by its parent branch" : `Blocked by ${fact.by}`),
        color: "warning",
      }
    // the update archives it: its push state no longer matters; `info` is the merged hue
    case "landed":
      return landedIn === null ? { text: "landed", tooltip: "Already in master", color: "info" } : { text: "landed", tooltip: landedBranchDescription(landedIn), color: "info" }
    case "parked":
      return { text: "parked", tooltip: parked === null ? "Parked: kept local, never pushed" : formatParkedLabel(parked), color: "neutral" }
    case "robot": {
      const mode = robot === undefined ? "Safe Push" : formatPushMode(robot.pushMode)
      const state = fact.running ? "runs" : fact.failed ? "failed" : "finished"
      return { text: `${mode} ${state}`, tooltip: `${mode} ${state}`, color: fact.failed ? "error" : "primary" }
    }
    // what it needs to land: its copy, which a push and a start take, holds a merge of words of a generated file
    case "regenerate":
      return { text: formatRegenerate(fact.files), tooltip: describeRegenerate(fact.files, fact.fix), color: "warning" }
    // its review after landing: in master already, the review follows
    case "shown":
      return shownTexts(fact.number, fact.state, branch.name, fact.reviewers ?? [])
  }
}

/**
 * The review after landing of `branch` in the cell, its hover whose move it is: "review after landing" while its Safe
 * Push lands it (a draft), "review after landing marked" before it lands (a draft marked ahead of time, asking
 * `reviewers` once it lands), "in review after landing" waiting for named people, "changes requested after landing" with
 * how a fix goes into it (a commit of the branch, `(auth) …`, its own Safe Push), "fix goes into review after landing"
 * while that fix lands, "approved after landing" until it closes
 */
function shownTexts(number: number, state: ShownState, branch: string, reviewers: readonly string[]): StatusTexts {
  switch (state.kind) {
    case "draft":
      return state.landing
        ? { text: "review after landing", tooltip: `${branch} is landing: once its Safe Push merges, #${number} opens and its reviewers are asked`, color: "neutral" }
        : {
            text: "review after landing marked",
            tooltip: `Review after landing marked: once ${branch} lands, #${number} opens${reviewers.length === 0 ? "" : ` and asks ${joinNames(reviewers)}`}`,
            color: "neutral",
          }
    case "inReview":
      return {
        text: "in review after landing",
        tooltip: state.waiting.length === 0 ? `In review after landing in #${number}` : `In review after landing: waits for ${joinNames(state.waiting)} in #${number}`,
        color: "neutral",
      }
    case "changesRequested":
      return {
        text: "changes requested after landing",
        tooltip: `${joinNames(state.by)} requested changes in #${number}: commit a fix as (${branch}) …, and its Safe Push adds it to the review`,
        color: "error",
      }
    case "approved":
      return {
        text: "approved after landing",
        tooltip: `Approved by ${joinNames(state.by)}: #${number} closes and its branches are deleted; the change stays in master`,
        color: "success",
      }
    case "extending":
      return {
        text: "fix goes into review after landing",
        tooltip: `A fix of ${branch} is landing: once its Safe Push merges, it goes into #${number} and the reviewers are asked again`,
        color: "neutral",
      }
  }
}

function markColor(fact: RowFact): RowMark["color"] {
  switch (fact.kind) {
    case "syncFailed":
      return "error"
    case "robot":
      return fact.failed ? "error" : "success"
    case "landsWith":
      return fact.failing ? "error" : fact.after != null && fact.after > 0 ? "warning" : "success"
    case "blocked":
    case "parked":
    case "regenerate":
      return "warning"
    case "wait":
      return "warning"
    case "landed":
      return "success"
    case "shown":
      return fact.state.kind === "changesRequested" ? "error" : fact.state.kind === "approved" ? "success" : "warning"
  }
}
