// The page's side of the plan of a start Rust makes (`Plan`, the answer of `prepare`: the decision of
// `domain_policy::land::decide` over the facts of the session): what a click does and what the popover of a start says,
// in the page's words. It decides nothing: the next step's reason still comes first (a fact it waits for is a wait), a
// key always opens the popover, and the only blocker the popover lifts is the one an allowance of the start names, a
// refusal of the landing gate (Start Anyway).
import type { Confirmation, FactWait, Plan, Reason, StartRoute } from "@/lib/bindings"
import { sameJson } from "@/lib/record"
import { formatReason } from "@/presenters/reasons"
import { formatRemoteLead, subjectKeyOf } from "@/presenters/remote-commits"

/** A line the popover of a start shows before it starts, one per confirmation of the plan, and S itself */
export type PromptLine =
  /** S, never a start by itself */
  | "key"
  /** It lands more than its row: the branches it is built on */
  | "stack"
  /** A profile other than the default checks */
  | "profile"
  /** It cancels the Safe Push running on an older commit */
  | "replaces"
  /** It starts beside a running Safe Push of another subject that lands the same commits, and keeps that one running */
  | "keeps"
  /** Patronus judges the approvals only at the start, or couldn't answer the review */
  | "review"
  /** The push dismisses approvals of the pull request (not the ones Patronus counts) */
  | "dismisses"
  /** GitHub didn't answer the rules of the target: whether the push keeps the approvals is not known */
  | "rulesUnknown"
  /** Without review: the profile skips the code-owner review */
  | "bypass"
  /** A piece of a stack whose pull request is open: those approvals count for the whole stack only */
  | "wholeStack"
  /** It starts through the API beside the open pull request, which gets no comment and whose approvals don't count */
  | "beside"
  /** Its build needs a branch outside what it lands (the landing gate): the fix, or Start Anyway */
  | "landing"
  /** Its push replaces commits of the remote someone else pushed */
  | "force"
  /**
   * A push into the target: CI did not pass on the commit it lands, or changes are requested on its pull request; a
   * merge: checks its base doesn't require fail or run, changes are requested
   */
  | "checks"
  /**
   * A push into the target: what the gate of the route asks (a rule the user may bypass, the status checks it lands
   * without); a merge: the repository allows only squash merges
   */
  | "route"
  /** The copy it lands holds a generated file the words merged, not written by its generator */
  | "regenerate"

/** What a start does now, as the click and the popover present it */
export type LandPrompt =
  /** A fact it decides on has no answer yet: the start waits, its button busy with `what` */
  | { readonly kind: "wait"; readonly what: string }
  /**
   * It can't start: `reason` said; `offersPush`: the push alone helps; `opens`: the object the reason names, which the
   * toast opens (the pull request of a draft, the robot that holds it), or `review`: the popover, whose review line names
   * the approvals it misses and where they count; `replaces`: nothing but the remote commits its push drops holds it,
   * each remote branch with them: the popover shows the commits, and Replace and Safe Push starts it over them
   */
  | {
      readonly kind: "refuse"
      readonly reason: string
      readonly offersPush: boolean
      readonly opens?: "pullRequest" | "robot" | "review"
      readonly replaces?: readonly RemoteDrop[]
    }
  /** A Safe Push without review waits for its profile */
  | { readonly kind: "choose"; readonly reason: string }
  /** The popover first, with the lines `reasons` names */
  | { readonly kind: "confirm"; readonly reasons: readonly PromptLine[] }
  /** Nothing to say: it starts */
  | { readonly kind: "start" }

/** The remote branch of `key` (a branch, `stack:<root>` a whole stack), `commits` of which the push of a start drops */
export interface RemoteDrop {
  readonly key: string
  readonly commits: number
}

/** The drops that alone hold a start back (the landing gate aside, which Start Anyway lifts); null when more does, or none */
function dropsOnly(plan: Plan): readonly RemoteDrop[] | null {
  const drops: RemoteDrop[] = []
  for (const blocker of plan.blockers) {
    if (blocker.code === "dropsRemote") {
      drops.push({ key: subjectKeyOf(blocker.subject), commits: blocker.behind })
    } else if (blocker.code !== "landingRefused") {
      return null
    }
  }
  return drops.length === 0 ? null : drops
}

/** How a start was asked, and what of it the page still decides itself */
export interface LandAsk {
  /** What the texts call what starts: "auth", "the whole air stack" */
  readonly subject: string
  /** A click starts at once when there is nothing to say; a key (S) always opens the popover, which Enter confirms */
  readonly via: "click" | "key"
  /** The reason of the next step of the branch that holds the start back (the page's next step); null: none */
  readonly stepBlocker: string | null
  /**
   * What the next step waits for before it decides (`startStepHold`: "Waits for the answer of Patronus"): the start
   * waits for it too, in these words of the step, after what Rust refuses and before its own waits; null: none
   */
  readonly stepWait: string | null
  /** A Safe Push without review was asked and applies (the approvals missing or not known yet): it needs a profile that skips the review */
  readonly withoutReview: boolean
}

/**
 * What a press accepts of `plan` that its popover or toast showed before (`shown`: Start Anyway, planned again): the
 * confirmations it showed, which the plan may ask again; null while the plan asks one it didn't show (a robot it would
 * cancel now), which the popover asks again
 */
export function acceptedOf(plan: Plan, shown: readonly Confirmation[]): readonly Confirmation[] | null {
  return plan.confirmations.every(confirmation => shown.some(it => sameJson(it, confirmation))) ? shown : null
}

/** The refusals of the landing gate among the blockers: Start Anyway lifts them (`LandingAllowances`) */
export function landingRefusalsOf(plan: Plan): Extract<Reason, { code: "landingRefused" }>[] {
  return plan.blockers.filter((reason): reason is Extract<Reason, { code: "landingRefused" }> => reason.code === "landingRefused")
}

/** How the robot starts: through the API with a profile, or from a pull request; null when nothing starts it */
export function startRouteOf(plan: Plan): StartRoute | null {
  for (const effect of plan.effects) {
    if (effect.kind === "startRobot") {
      return effect.route
    }
  }
  return null
}

/** The words of what a start waits for */
function waitWords(wait: FactWait, subject: string): string {
  switch (wait.fact.kind) {
    case "remote":
      return `Checking ${subject}…`
    case "profiles":
      return "Asking Patronus for the merge profiles…"
    case "pullRequests":
    case "readiness":
      return "Checking the code-owner review…"
    case "rules":
      return `Checking whether the push keeps the approvals of #${wait.fact.number}…`
    case "landingNeeds":
      return `Checking what ${subject} needs to land…`
    case "permission":
      return "Checking what you may do in the repository…"
    case "targetRules":
      return "Checking the rules of the target…"
    case "mergeState":
      return `Asking GitHub whether it can merge #${wait.fact.number}…`
  }
}

/** The order the waits are said in: the subject itself first, then the profiles, the review, the rules, the build */
const WAIT_ORDER: readonly FactWait["fact"]["kind"][] = ["remote", "permission", "targetRules", "profiles", "pullRequests", "mergeState", "readiness", "rules", "landingNeeds"]

/** The popover line of a confirmation */
function lineOf(confirmation: Confirmation): PromptLine {
  switch (confirmation.kind) {
    case "landsMoreThanRow":
      return "stack"
    case "nonDefaultProfile":
      return "profile"
    case "cancelsRobot":
      return "replaces"
    case "keepsRobotRunning":
      return "keeps"
    case "approvalsJudgedAtStart":
    case "reviewUnknown":
      return "review"
    case "dismissesApprovals":
      return "dismisses"
    case "rulesUnknown":
      return "rulesUnknown"
    case "withoutApprovals":
      return "bypass"
    case "stackPullRequestApprovalsDontCount":
      return "wholeStack"
    case "besidePullRequest":
      return "beside"
    case "forcePushDrops":
      return "force"
    case "unchecked":
    case "changesRequested":
    case "checksNotRequired":
      return "checks"
    case "routeRule":
    case "squashOnly":
      return "route"
    case "regenerate":
      return "regenerate"
  }
}

/** The object a refusal names, which its toast opens; the approvals it misses are the popover's review line */
function opensOf(reason: Reason): "pullRequest" | "robot" | "review" | undefined {
  switch (reason.code) {
    case "draft":
      return "pullRequest"
    case "held":
    case "stackHeld":
      return "robot"
    case "approvalsMissing":
      return "review"
    default:
      return undefined
  }
}

/**
 * What a start of `ask` does by its `plan` (null: Rust has none yet, while it is asked and before the Patronus view):
 * the next step's reason first; a fact whose read failed refuses with why; then the first blocker of the plan, but a
 * refusal of the landing gate, which the popover offers to start anyway; then a fact without an answer, a wait: the one
 * the next step waits for in its words (as its slot says it, before the plan too), then the plan's; a start without review still without its profile, the choice; then the lines the
 * popover says first, else the start
 */
export function presentLand(plan: Plan | null, ask: LandAsk): LandPrompt {
  if (ask.stepBlocker !== null) {
    return { kind: "refuse", reason: ask.stepBlocker, offersPush: false }
  }
  if (plan === null) {
    return { kind: "wait", what: ask.stepWait ?? `Reading ${ask.subject}…` }
  }
  const failed = plan.waits.find(wait => wait.failed !== null)
  if (failed?.failed != null) {
    return { kind: "refuse", reason: failed.failed.message, offersPush: false }
  }
  const replaces = dropsOnly(plan)
  if (replaces !== null) {
    const reason = replaces.map(drop => `${formatRemoteLead(drop.key, drop.commits)}: a push drops ${drop.commits === 1 ? "it" : "them"}`).join(". ")
    return { kind: "refuse", reason, offersPush: false, replaces }
  }
  // what a replace of remote commits would not lift is said first
  const blocker = plan.blockers.find(reason => reason.code !== "landingRefused" && reason.code !== "dropsRemote") ?? plan.blockers.find(reason => reason.code !== "landingRefused")
  if (blocker !== undefined) {
    const opens = opensOf(blocker)
    return { kind: "refuse", reason: formatReason(blocker), offersPush: blocker.code === "dismissesApprovals", ...(opens !== undefined && { opens }) }
  }
  // the wait the slot of the row says too, in the words of its step, before the plan's own
  if (ask.stepWait !== null) {
    return { kind: "wait", what: ask.stepWait }
  }
  const wait = WAIT_ORDER.flatMap(kind => plan.waits.filter(it => it.fact.kind === kind))[0]
  if (wait !== undefined) {
    return { kind: "wait", what: waitWords(wait, ask.subject) }
  }
  const route = startRouteOf(plan)
  if (ask.withoutReview && route?.kind === "api" && route.profile === null) {
    return { kind: "choose", reason: "Choose the profile that skips the code-owner review" }
  }
  const reasons: PromptLine[] = ask.via === "key" ? ["key"] : []
  const lines = plan.confirmations.map(lineOf)
  for (const line of ask.withoutReview && !lines.includes("bypass") ? [...lines, "bypass" as const] : lines) {
    if (!reasons.includes(line)) {
      reasons.push(line)
    }
  }
  if (landingRefusalsOf(plan).length > 0) {
    reasons.push("landing")
  }
  return reasons.length === 0 ? { kind: "start" } : { kind: "confirm", reasons }
}
