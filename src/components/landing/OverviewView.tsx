import { useEffect, useState } from "react"
import type { ReactNode, RefObject } from "react"
import { cn } from "cn"
import { ShieldCheckIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Card } from "@/components/ui/card"
import { PopoverSectionTitle } from "@/components/ui/popover"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import type { LandingNodeSubject } from "@/components/branch/LandingNodeHover"
import { LandingNodeHover } from "@/components/branch/LandingNodeHover"
import { StepButton } from "@/components/branch/NextStepSlot"
import { PatronusChip } from "@/components/branch/PatronusChip"
import { PullRequestChip } from "@/components/branch/PullRequestChip"
import { LaneNodeDot } from "@/components/branch/StackLanes"
import { PatronusStatusLine } from "@/components/repository/PatronusStatusLine"
import { PullRequestStatusLine } from "@/components/repository/PullRequestStatusLine"
import { RobotList, RobotRow } from "@/components/repository/RobotRows"
import { UpdateStateLine } from "@/components/repository/UpdateProjectButton"
import { useBranchNextStep } from "@/hooks/useBranchNextStep"
import { useLandingOverview } from "@/hooks/useLandingOverview"
import { requestSafePushAll } from "@/hooks/useSafePush"
import { useStackNextStep } from "@/hooks/useStackNextStep"
import { openActivity } from "@/lib/activity-window"
import { formatBranchCount } from "@/lib/branch"
import { formatCommitCount } from "@/lib/commit"
import type { LandingUnit } from "@/lib/landing-overview"
import { describeSafePushAll, formatFinishedSummary, formatLandingSectionTitle, formatLandingTitle, formatMoveUnit, urgentKindOf } from "@/lib/landing-overview"
import { FROM_MENU } from "@/lib/menu"
import { getRobotTiming } from "@/lib/robot-eta"
import type { RobotOverviewEntry } from "@/lib/robot-overview"
import { orderLandingRobots } from "@/lib/robot-overview"
import { useShowReviewReadiness } from "@/model/demand"
import type { LandingNode } from "@/presenters/landing-node"
import type { BranchNextStep } from "@/presenters/next-step"
import { getRobotEstimate } from "@/stores/branch-sync"
import { requestReveal } from "@/stores/commit-move"
import { toggleStackCollapsed } from "@/stores/stack-collapse"

/** The review status of a branch in the overview: its pull request and its Patronus robot (the shield only) */
function renderPullRequest(branchName: string): ReactNode {
  return (
    <>
      <PullRequestChip branchName={branchName} />
      <PatronusChip branchName={branchName} compact />
    </>
  )
}

/**
 * The Overview view of the main window, which the header button shows (openspec/specs/repository/landing-overview/spec.md):
 * the user's moves with the next step of each (the same as the slot of its row), the robots that land as a queue, what
 * waits for others, what is in master until the update; a stack is one row, its next step that of the whole stack. Only
 * the present: the robots of the last day are one line, their history is Activity. Below them, the update state of the
 * baseline and when the pull requests and Patronus were checked. A step and a click on a name show the row in the
 * branches, where the step runs. The view stays mounted while hidden, its card only while it shows: the card tells the
 * present, so the hidden view keeps no rows of it, and each show orders the robots again.
 */
export function OverviewView({ visible, headingRef }: { visible: boolean; headingRef: RefObject<HTMLHeadingElement | null> }) {
  // the first show loads this chunk after the switch: the focus the hidden branches dropped comes to the heading here
  useEffect(() => {
    if (document.activeElement === null || document.activeElement === document.body) {
      headingRef.current?.focus({ preventScroll: true })
    }
  }, [headingRef])
  return (
    <div className="flex flex-col gap-(--bd-card-gap)" data-testid="overview-view">
      <div className="ide-bar flex min-h-(--bd-view-head-h) items-center gap-3 px-(--bd-view-head-x) py-(--bd-view-head-y)">
        <h1 ref={headingRef} tabIndex={-1} className="text-sm font-semibold text-foreground outline-none">
          Overview
        </h1>
      </div>
      {visible && <OverviewCard />}
    </div>
  )
}

/** The work on its way into master, in its sections, and the state of the baseline and of the checks below them */
function OverviewCard() {
  const overview = useLandingOverview()
  const reveal = (name: string) => requestReveal({ branchName: name, commitIds: [] })
  // a branch whose robot failed on it as it is: the robot is the move, with its actions (restart, the prompts, open)
  const failedRobotOf = new Map(overview.robotFailures.map(entry => [entry.stackRoot ?? entry.branchName, entry]))
  const unitProps = { onReveal: reveal, failedRobotOf }
  const moveCount = overview.yourMove.length + overview.failedRobots.length + overview.failingRobots.length
  const queue = useLandingQueue(overview.running)
  const finished = formatFinishedSummary(overview.finished)
  const moveUnit = formatMoveUnit(overview)
  return (
    <Card className="gap-3 px-4 py-3 sm:px-6" data-testid="landing-overview">
      <div className="flex flex-col gap-1">
        <h2 className="text-sm font-medium text-foreground" data-testid="landing-overview-title">
          {formatLandingTitle(overview)}
        </h2>
        {moveUnit !== null && (
          <p className="text-xs text-muted-foreground" data-testid="landing-move-unit">
            {moveUnit}
          </p>
        )}
        {overview.checking > 0 && (
          <p className="text-xs text-muted-foreground" data-testid="landing-checking">
            {`Checking ${formatBranchCount(overview.checking)}: Patronus and GitHub answer…`}
          </p>
        )}
      </div>
      {/*
        one grid of the sections, at most as wide as a row reads: the pull request chips and the steps of the rows in their
        columns across the sections, as wide as their widest; a robot row spans it
      */}
      <div className="grid max-w-4xl grid-cols-[minmax(0,1fr)_auto_auto] content-start gap-y-4 empty:hidden" data-testid="landing-sections">
        {moveCount > 0 && (
          <Section
            title={`Your move · ${overview.moves}`}
            testId="landing-your-move"
            action={overview.whenApproved.length > 1 && <SafePushAllButton subjects={overview.whenApproved} />}
          >
            {overview.yourMove.map(unit => (
              <UnitRow key={unit.name} unit={unit} {...unitProps} />
            ))}
            {/* a failed robot of no row and a running Safe Push that will fail: its actions are the move */}
            {[...overview.failedRobots, ...overview.failingRobots].map(entry => (
              <RobotRow key={entry.robot.id} entry={entry} onReveal={reveal} />
            ))}
          </Section>
        )}
        <div className="col-span-full empty:hidden">
          <RobotList title={formatLandingSectionTitle(overview)} testId="landing-running" entries={queue} onReveal={reveal} />
        </div>
        {overview.waiting.length > 0 && (
          <Section title={`Waiting · ${overview.waiting.length}`} testId="landing-waiting">
            {overview.waiting.map(unit => (
              <UnitRow key={unit.name} unit={unit} {...unitProps} />
            ))}
          </Section>
        )}
        {overview.inMaster.length > 0 && (
          <Section title={`In master · ${overview.inMaster.length}`} testId="landing-in-master">
            {overview.inMaster.map(unit => (
              <UnitRow key={unit.name} unit={unit} {...unitProps} />
            ))}
          </Section>
        )}
      </div>
      {finished !== null && <FinishedLine summary={finished} />}
      {/* hidden when every part renders nothing (a local baseline, no GitHub) */}
      <div className="flex max-w-4xl min-w-0 flex-col gap-2 border-t border-border pt-3 text-xs empty:hidden" data-testid="landing-overview-footer">
        <UpdateStateLine />
        <PullRequestStatusLine />
        <PatronusStatusLine />
      </div>
    </Card>
  )
}

/**
 * The running robots as a queue, the nearest to finishing first (`orderLandingRobots`), in the order they had when the
 * overview showed: a row never jumps under the pointer; a robot started since comes last, one that finished goes
 */
function useLandingQueue(running: readonly RobotOverviewEntry[]): readonly RobotOverviewEntry[] {
  const [order] = useState(() => {
    const now = Date.now()
    return orderLandingRobots(running, entry => getRobotTiming(entry.robot, getRobotEstimate(entry.robot.id), now)).map(entry => entry.robot.id)
  })
  const rank = new Map(order.map((id, index) => [id, index]))
  return running.toSorted((a, b) => (rank.get(a.robot.id) ?? rank.size) - (rank.get(b.robot.id) ?? rank.size))
}

/** The robots of the last day in one line, their history in Activity ("Show in Activity", its Robots) */
function FinishedLine({ summary }: { summary: string }) {
  return (
    <div className="flex max-w-4xl items-center gap-2 text-xs text-muted-foreground" data-testid="landing-finished">
      <span className="min-w-0 flex-1">{summary}</span>
      <Button variant="ghost" size="xs" className="shrink-0" onClick={() => openActivity({ kind: "robots" })}>
        Show in Activity
      </Button>
    </div>
  )
}

function Section({ title, testId, action, children }: { title: string; testId: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section aria-label={title} className="col-span-full grid grid-cols-subgrid gap-y-1" data-testid={testId}>
      <div className="col-span-full flex min-h-6 items-center justify-between gap-2">
        <PopoverSectionTitle>{title}</PopoverSectionTitle>
        {action}
      </div>
      <ul className="col-span-full grid grid-cols-subgrid gap-y-1">{children}</ul>
    </section>
  )
}

/**
 * Safe Push All of the units of Your move whose step is Safe Push When Approved: the Safe Push of each runs at its row one
 * after another, one toast naming the pull requests it marked
 */
function SafePushAllButton({ subjects }: { subjects: readonly string[] }) {
  return (
    <Tooltip>
      <TooltipTrigger render={<Button variant="ghost" size="xs" className="shrink-0" onClick={() => void requestSafePushAll(subjects)} />}>
        <ShieldCheckIcon data-icon="inline-start" />
        {`Safe Push All (${subjects.length})`}
      </TooltipTrigger>
      <TooltipContent>{describeSafePushAll(subjects.length)}</TooltipContent>
    </Tooltip>
  )
}

interface UnitRowProps {
  unit: LandingUnit
  /** The robots that failed on their branch as it is, by branch (the root for the whole stack) */
  failedRobotOf: ReadonlyMap<string, RobotOverviewEntry>
  onReveal: (name: string) => void
}

/** A unit: a stack takes the step of its whole stack, its branches that need a fix below it */
function UnitRow(props: UnitRowProps) {
  const { unit, failedRobotOf, onReveal } = props
  const failed = unit.node.kind === "needsFix" ? failedRobotOf.get(unit.name) : undefined
  if (failed !== undefined) {
    return <RobotRow entry={failed} onReveal={onReveal} />
  }
  return unit.branchCount > 1 ? <StackUnitRow {...props} /> : <BranchUnitRow {...props} />
}

function BranchUnitRow({ unit, onReveal }: UnitRowProps) {
  const step = useBranchNextStep(unit.name)
  return <LandingRow name={unit.name} node={unit.node} size={formatCommitCount(unit.commitCount)} step={step} onReveal={onReveal} pullRequest={renderPullRequest(unit.name)} />
}

/** The step of the whole stack (`useStackNextStep`: of its stack branch, or of the last branch of a straight chain) */
function StackUnitRow({ unit, failedRobotOf, onReveal }: UnitRowProps) {
  const next = useStackNextStep(unit.name)
  // the stack is the row: its name shows the stack, expanded
  const revealStack = (name: string) => {
    toggleStackCollapsed(name, false)
    onReveal(name)
  }
  // the overview shows the step of the last branch of a chain: its readiness is asked as its row's
  useShowReviewReadiness(next?.leaf ?? "")
  return (
    <>
      <LandingRow
        name={unit.name}
        node={unit.node}
        size={`${formatBranchCount(unit.branchCount)} · ${formatCommitCount(unit.commitCount)}`}
        subject={next == null || next.leaf === null ? { kind: "stack", root: unit.name } : { kind: "branch", name: next.leaf }}
        step={next?.step ?? null}
        stepOwner={next?.leaf ?? unit.name}
        onReveal={revealStack}
        pullRequest={next?.leaf == null ? null : renderPullRequest(next.leaf)}
        kind={urgentKindOf(unit) === "needsFix" && unit.node.kind !== "needsFix" ? unit.node.kind : undefined}
      />
      {unit.fixes.map(fix => {
        const failed = failedRobotOf.get(fix.name)
        return failed === undefined ? (
          <FixRow key={fix.name} name={fix.name} node={fix.node} onReveal={onReveal} />
        ) : (
          <li key={fix.name} className="col-span-full pl-6">
            <ul>
              <RobotRow entry={failed} onReveal={onReveal} />
            </ul>
          </li>
        )
      })}
    </>
  )
}

/** A branch of a stack that needs a fix of its own, below its stack */
function FixRow({ name, node, onReveal }: { name: string; node: LandingNode; onReveal: (name: string) => void }) {
  const step = useBranchNextStep(name)
  return <LandingRow name={name} node={node} size={null} step={step} nested onReveal={onReveal} pullRequest={renderPullRequest(name)} />
}

interface LandingRowProps {
  name: string
  node: LandingNode
  /** Whose node it is: the branch, the stack branch of a forking stack, the last branch of a straight chain */
  subject?: LandingNodeSubject
  /** "2 commits", "5 branches · 37 commits" */
  size: string | null
  step: BranchNextStep | null
  /** The branch whose row the step belongs to: shown before the step runs (its popovers open at its slot) */
  stepOwner?: string
  /** A branch of the stack above */
  nested?: boolean
  /** The kind of the node of the row when it differs from the node of the unit */
  kind?: LandingNode["kind"]
  pullRequest: ReactNode
  onReveal: (name: string) => void
}

/**
 * The node and the name (a click shows its row), the size, the first line of the node's hover (the hover of the node on
 * hover, `LandingNodeHover`: its links, "Show auth", the robot), the pull request chip and the next step: a click shows
 * the row in the branches and runs the step there, as the slot of the row would
 */
function LandingRow({ name, node, subject = { kind: "branch", name }, size, step, stepOwner = name, nested = false, kind, pullRequest, onReveal }: LandingRowProps) {
  const reason = node.label.split("\n")[0] ?? ""
  // a wait is a state, which the reason under the name says: no button of it ("Status says, Actions do")
  const item = step === null || step.wait !== null ? null : step.item
  return (
    <li className="col-span-full grid grid-cols-subgrid items-center" data-testid="landing-row" data-branch-name={name} data-kind={node.kind}>
      {/* the node and the name; a branch of the stack above is indented one step */}
      <span className={cn("flex min-w-0 items-center gap-2", nested && "pl-6")}>
        <LaneNodeDot kind={kind ?? node.kind} />
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="flex min-w-0 items-baseline gap-2">
            <Tooltip>
              <TooltipTrigger
                render={
                  <button
                    type="button"
                    className="min-w-0 truncate rounded-sm text-left text-sm outline-none hover:underline focus-visible:bd-focus"
                    onClick={() => onReveal(name)}
                  />
                }
              >
                {name}
              </TooltipTrigger>
              <TooltipContent>{`Show ${name}`}</TooltipContent>
            </Tooltip>
            {size !== null && <span className="shrink-0 text-xs text-muted-foreground tabular-nums">{size}</span>}
          </span>
          {/* the hover of its node: what it names opens from there, a branch it shows switches to the branches */}
          <LandingNodeHover
            node={node}
            subject={subject}
            onReveal={onReveal}
            trigger={<span className="min-w-0 truncate text-xs text-muted-foreground" data-testid="landing-row-reason" />}
          >
            {reason}
          </LandingNodeHover>
        </span>
      </span>
      <span className="flex items-center gap-1 not-empty:ms-2">{pullRequest}</span>
      {item !== null && (
        <span className="ms-2 flex justify-self-end">
          <StepButton
            action={{
              ...item,
              onSelect: () => {
                // the step runs at the row: its popovers (Safe Push, Request Review…) open at its slot
                requestReveal({ branchName: stepOwner, commitIds: [] })
                item.onSelect(FROM_MENU)
              },
            }}
            tone={step!.tone}
            showKeys={false}
          />
        </span>
      )}
    </li>
  )
}
