import type { LandingNodeKind } from "@/lib/bindings"
import type { RobotOverview, RobotOverviewEntry } from "@/lib/robot-overview"
import { isFailingEntry } from "@/lib/robot-overview"
import { formatState } from "@/lib/stack-state"
import { joinNames } from "@/lib/text"
import type { UIColor } from "@/lib/ui-types"
import { formatWholeStack } from "@/lib/whole-stack"
import type { LandingNode } from "@/presenters/landing-node"
import { landingNodeLooks } from "@/presenters/landing-node"

/**
 * What lands into master in one move: a lone branch, or a stack, whose node and next step are those of the whole stack
 * (its island header's); its branches that need a fix of their own come with it
 */
export interface LandingUnit {
  /** The branch, or the root of the stack */
  readonly name: string
  /** The branches of the stack, the root included; 1 for a lone branch */
  readonly branchCount: number
  readonly commitCount: number
  readonly node: LandingNode
  /** The branches of a stack whose own node needs a fix (a conflict, a failed robot): each is a move of its own */
  readonly fixes: readonly { readonly name: string; readonly node: LandingNode }[]
  /**
   * Its next step is Safe Push When Approved (row 7″, Rust's): its Safe Push marks its pull request, which the approval
   * of a group the user named starts; Safe Push All presses it with the others. The key of that step is `whenApproved`
   * (the branch, `stack:<root>`, the last branch of a straight chain), null for every other step
   */
  readonly whenApproved: string | null
}

/** The kinds that are the user's move, the most urgent first */
export const MOVE_KINDS: readonly LandingNodeKind[] = ["needsFix", "yourStep", "ready"]

/** The kinds of the units that are neither a move nor a wait, in the order of their sections */
const APART_KINDS = ["landsTogether", "cannotLand", "unavailable"] as const satisfies readonly LandingNodeKind[]
export type ApartKind = (typeof APART_KINDS)[number]

export interface LandingOverview {
  /** The units on the way to master, in the table order: the bar of the header button */
  readonly onTheWay: readonly LandingUnit[]
  /** The units whose next step is the user's, the most urgent first, then in the table order */
  readonly yourMove: readonly LandingUnit[]
  /**
   * The running robots, Safe Push and Dry Run, of the branches, the whole stacks and the watched ones, in the table
   * order; without the failing ones, which are moves (`failingRobots`)
   */
  readonly running: readonly RobotOverviewEntry[]
  /** The running robots that will fail (a required check failed): no use waiting, the user cancels or restarts them */
  readonly failingRobots: readonly RobotOverviewEntry[]
  /**
   * The subjects of the units of Your move whose step is Safe Push When Approved, answered (`LandingUnit.whenApproved`),
   * in its order: Safe Push All presses the Safe Push of each, offered while there are two or more
   */
  readonly whenApproved: readonly string[]
  /** The units that wait for others; those that wait for the first answer of Patronus are `checking` */
  readonly waiting: readonly LandingUnit[]
  /**
   * The units that are no move and wait for nobody, a section each: they land with another unit, the repository refuses
   * them, or a service gave no answer. A unit with nothing to land is in none
   */
  readonly apart: readonly { readonly kind: ApartKind; readonly units: readonly LandingUnit[] }[]
  /** The units the baseline or a merge has, until the update archives them */
  readonly inMaster: readonly LandingUnit[]
  /** A failed robot of no branch row (a temporary ref, a watched pull request): the user acts on the robot */
  readonly failedRobots: readonly RobotOverviewEntry[]
  /** The robots that failed on a branch of a row as it is (not for approvals): its row in the overview is the robot's */
  readonly robotFailures: readonly RobotOverviewEntry[]
  /** The other robots that finished in the last day, without those of the units in master */
  readonly finished: readonly RobotOverviewEntry[]
  /**
   * The moves of the header: the user's units, their branches that need a fix, the failed robots of no row and the
   * running Safe Pushes that will fail; none of a unit that waits for the first answer of Patronus
   */
  readonly moves: number
  /** The running Safe Pushes that will not fail, a Dry Run lands nothing */
  readonly landing: number
  /** The units that wait for the first answer of Patronus: the popover asks for them while it is open */
  readonly checking: number
  /** The most urgent move: the node of the header button; null without one */
  readonly urgent: LandingNodeKind | null
  /** A Safe Push runs: the ring around the node of the header button */
  readonly safePushRuns: boolean
}

/** Nothing on the way to master, nothing that ran in the last day: the header button keeps its place, empty and disabled */
export function isLandingOverviewEmpty(overview: LandingOverview): boolean {
  return (
    overview.yourMove.length === 0 &&
    overview.running.length === 0 &&
    overview.waiting.length === 0 &&
    overview.apart.length === 0 &&
    overview.inMaster.length === 0 &&
    overview.failedRobots.length === 0 &&
    overview.finished.length === 0
  )
}

function isMove(kind: LandingNodeKind): boolean {
  return MOVE_KINDS.includes(kind)
}

/**
 * Groups the units (in the table order) by where they are on their way into master, beside the robots
 * (`collectRobotOverview`): the moves are the user's units, not branches, so a ready stack of 22 branches is one move
 */
export function collectLandingOverview(units: readonly LandingUnit[], robots: RobotOverview): LandingOverview {
  const byUrgency = (kind: LandingNodeKind) => MOVE_KINDS.indexOf(kind)
  const yourMove = units.filter(unit => isMove(unit.node.kind) || unit.fixes.length > 0).toSorted((a, b) => byUrgency(urgentKindOf(a)) - byUrgency(urgentKindOf(b)))
  const inMove = new Set(yourMove)
  const waiting = units.filter(unit => !inMove.has(unit) && unit.node.kind === "waiting")
  const apart = APART_KINDS.map(kind => ({ kind, units: units.filter(unit => !inMove.has(unit) && unit.node.kind === kind) })).filter(it => it.units.length > 0)
  const inMaster = units.filter(unit => !inMove.has(unit) && unit.node.kind === "inMaster")
  const inMasterNames = new Set(inMaster.map(unit => unit.name))
  const failedRobots = robots.attention.filter(entry => !entry.hasRow)
  const failingRobots = robots.running.filter(isFailingEntry)
  const running = robots.running.filter(entry => !isFailingEntry(entry))
  const moves =
    yourMove.reduce((sum, unit) => sum + (isMove(unit.node.kind) && unit.node.pending !== true ? 1 : 0) + unit.fixes.length, 0) + failedRobots.length + failingRobots.length
  const kinds = [...yourMove.map(urgentKindOf), ...(failedRobots.length > 0 || failingRobots.length > 0 ? ["needsFix" as const] : [])]
  return {
    onTheWay: units.filter(unit => urgentKindOf(unit) !== "inMaster" && urgentKindOf(unit) !== "nothing"),
    yourMove,
    whenApproved: yourMove.flatMap(unit => (unit.whenApproved === null || unit.node.pending === true ? [] : [unit.whenApproved])),
    running,
    failingRobots,
    waiting,
    apart,
    inMaster,
    failedRobots,
    robotFailures: robots.attention.filter(entry => entry.hasRow && entry.chip.kind === "failed"),
    finished: robots.finished.filter(entry => !inMasterNames.has(entry.stackRoot ?? entry.branchName)),
    moves,
    landing: running.filter(isSafePush).length,
    checking: units.filter(unit => unit.node.pending === true).length,
    urgent: MOVE_KINDS.find(kind => kinds.includes(kind)) ?? null,
    safePushRuns: robots.running.some(isSafePush),
  }
}

/**
 * The hover of Safe Push All of `count` units whose step is Safe Push When Approved: what one press does to each, as the
 * hover of its Safe Push says it for one
 */
export function describeSafePushAll(count: number): string {
  return `The Safe Push of each of the ${count}: it opens or marks its pull request, and starts by itself once the groups you named approve`
}

/** "Landing · 5", "Landing · 5 · 1 dry run", "Landing · 2 dry runs": the Safe Pushes land, as the header counts them */
export function formatLandingSectionTitle(overview: Pick<LandingOverview, "running" | "landing">): string {
  const dryRuns = overview.running.length - overview.landing
  const dry = dryRuns === 1 ? "1 dry run" : `${dryRuns} dry runs`
  if (dryRuns === 0) {
    return `Landing · ${overview.landing}`
  }
  return overview.landing === 0 ? `Landing · ${dry}` : `Landing · ${overview.landing} · ${dry}`
}

/** A Safe Push, which lands; a Dry Run lands nothing */
export function isSafePush(entry: RobotOverviewEntry): boolean {
  return entry.robot.pushMode !== "dryRun"
}

/**
 * The line of the robots of the last day, in place of their list (Activity keeps the history): "auth, login, oauth and
 * 6 more merged · ui failed · 1 canceled · 2 dry runs passed in the last 24 hours", the parts that apply; null without
 * one. The merged and the failed are named as they are (a branch name is never capitalized), so a glance answers what
 * landed today.
 */
export function formatFinishedSummary(finished: readonly RobotOverviewEntry[]): string | null {
  const namesOf = (kinds: readonly string[]) =>
    finished.filter(entry => kinds.includes(entry.chip.kind)).map(entry => (entry.stackRoot === undefined ? entry.branchName : formatWholeStack(entry.stackRoot)))
  const merged = namesOf(["merged"])
  const failed = namesOf(["failed", "needsReview"])
  const canceled = namesOf(["canceled"]).length
  const passed = namesOf(["passed"]).length
  const parts = [
    merged.length > 0 ? `${joinNames(merged)} merged` : null,
    failed.length > 0 ? `${joinNames(failed)} failed` : null,
    canceled > 0 ? `${canceled} canceled` : null,
    passed > 0 ? `${passed} ${passed === 1 ? "dry run" : "dry runs"} passed` : null,
  ].filter(part => part !== null)
  return parts.length === 0 ? null : `${parts.join(" · ")} in the last 24 hours`
}

/** The kind a unit is listed by: a fix of one of its branches is more urgent than the step of the whole stack */
export function urgentKindOf(unit: LandingUnit): LandingNodeKind {
  return unit.fixes.length > 0 ? "needsFix" : unit.node.kind
}

/**
 * "On the way to master: 3 moves are yours · 1 landing · 3 waiting"; the accessible name of the header button too,
 * which shows the number alone
 */
export function formatLandingTitle(overview: LandingOverview): string {
  const parts = [
    overview.moves > 0 ? `${overview.moves} ${overview.moves === 1 ? "move is" : "moves are"} yours` : null,
    overview.landing > 0 ? `${overview.landing} landing` : null,
    overview.waiting.length > 0 ? `${overview.waiting.length} waiting` : null,
    ...overview.apart.map(({ kind, units }) => formatState(kind, units.length)),
    overview.inMaster.length > 0 ? `${overview.inMaster.length} in master` : null,
  ].filter(part => part !== null)
  return parts.length === 0 ? "Nothing on the way to master" : `On the way to master: ${parts.join(" · ")}`
}

/**
 * What a move counts, under the title while a stack is among the moves: the number of the header then differs from the
 * Your Move chip of the table, which counts the branches; null while every move is one branch
 */
export function formatMoveUnit(overview: LandingOverview): string | null {
  return overview.yourMove.some(unit => unit.branchCount > 1) ? "A stack counts as one move: it lands in one robot. A branch of it that needs a fix counts on its own." : null
}

/** A segment of the bar of the header button: a kind, its weight the commits of its units */
export interface LandingBarSegment {
  readonly kind: LandingNodeKind
  readonly weight: number
}

/** The bar shows the way to master from the left: landing first, then waiting, the user's moves last */
const BAR_ORDER: readonly LandingNodeKind[] = ["landing", "landsTogether", "waiting", "cannotLand", "unavailable", "ready", "yourStep", "needsFix"]

/**
 * The bar of the header button: a segment per kind of the units on the way to master, its width the commits of its
 * units, in the order of the way; the units in master are not on the way
 */
export function getLandingBarSegments(units: readonly LandingUnit[]): LandingBarSegment[] {
  const weights = new Map<LandingNodeKind, number>()
  for (const unit of units) {
    const kind = urgentKindOf(unit)
    if (kind !== "inMaster") {
      weights.set(kind, (weights.get(kind) ?? 0) + Math.max(1, unit.commitCount))
    }
  }
  return BAR_ORDER.flatMap(kind => {
    const weight = weights.get(kind)
    return weight === undefined ? [] : [{ kind, weight }]
  })
}

/** The fill of a segment: the colour of the node, light for a hollow node (not the user's move) */
export function landingBarFill(kind: LandingNodeKind): string {
  const { color, filled } = landingNodeLooks[kind]
  return (filled ? solidFill : lightFill)[color]
}

// whole class names, as Tailwind finds them in the source
const solidFill: Readonly<Record<UIColor, string>> = {
  primary: "bg-primary",
  secondary: "bg-muted-foreground",
  success: "bg-success",
  info: "bg-info",
  warning: "bg-warning",
  error: "bg-destructive",
  neutral: "bg-muted-foreground",
}

const lightFill: Readonly<Record<UIColor, string>> = {
  primary: "bg-primary/40",
  secondary: "bg-muted-foreground/40",
  success: "bg-success/40",
  info: "bg-info/40",
  warning: "bg-warning/40",
  error: "bg-destructive/40",
  neutral: "bg-muted-foreground/40",
}
