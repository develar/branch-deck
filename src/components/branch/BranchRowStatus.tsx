import type { ReactNode } from "react"
import { cn } from "cn"
import { CirclePauseIcon } from "lucide-react"
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { BranchStatusBadge } from "@/components/branch/BranchStatusBadge"
import { RobotStatusChip } from "@/components/branch/PatronusChip"
import { RobotProgressBar, RobotRing } from "@/components/branch/RobotProgress"
import { StackRunningRobot } from "@/components/branch/RunningRobotChip"
import { StatusChipDot } from "@/components/branch/StatusChip"
import { StepWaitStatus } from "@/components/branch/StepWaitStatus"
import { LinkedText } from "@/components/commit/LinkedText"
import { useLandedIn } from "@/hooks/useLandedIn"
import { useRobotTiming } from "@/hooks/useRobotTiming"
import { useRobotChip, useRowRobotChip } from "@/hooks/useRowRobot"
import { rowStatusOf, useRowStepWait } from "@/hooks/useStackNextStep"
import { useRowTooltipDelay } from "@/hooks/useTheme"
import type { PatronusRobot } from "@/lib/bindings"
import { formatFailingChecksShort } from "@/lib/failing-checks"
import type { ParkedState } from "@/lib/parked"
import { formatParkedLabel } from "@/lib/parked"
import type { PatronusChipState } from "@/lib/patronus"
import { formatPushMode, isFailingChip, robotRingColor } from "@/lib/patronus"
import { patronusChipIcons } from "@/lib/patronus-icons"
import { sameJson } from "@/lib/record"
import { countRender } from "@/lib/render-counts"
import { formatRobotProgress, formatSpokenRobotProgress } from "@/lib/robot-eta"
import { useRowPart } from "@/model/store"
import type { LandsWithFact, RowMark } from "@/presenters/row-status"
import { presentLandsWith, presentRowCell, presentRowMark } from "@/presenters/row-status"
import type { Branch } from "@/stores/branch-sync"
import { useBranch, useParkedState, useStackBranch } from "@/stores/branch-sync"
import { useBranchRobot, useLandingSpan, useRobotFailingChecks } from "@/stores/patronus"

/**
 * The robot reads as the status text it replaces: `text-sm`, its icon where the status dot is; the hover underline and
 * the details of a chip stay. It shrinks to its track: a finished robot's label truncates under the cap of the track
 * and never paints over the pull request chip after it
 */
const ROW_ROBOT = "h-(--bd-row-status-h) min-w-0 gap-(--bd-row-gap) px-0 text-(length:--bd-row-text) leading-(--bd-row-leading)"

/**
 * The first column of the Status cell of a branch row, what happens to the branch, as Rust decides it (`RowStatus`,
 * `presentRowCell`): its robot while one runs (its ring, its time, the progress line under it; "Failing" in
 * `destructive` for one that will fail), the running Safe Push of a branch built on it or of its whole stack that lands
 * it ("lands with oauth · 2 commits not in it", that robot on hover; the root of a small stack shows the robot of its
 * whole stack whole, as the header of an island does); its robot
 * `destructive` for one that will fail) or finished on the branch as it is ("Failed", "Needs review", "Merged", "Dry run
 * passed", "Canceled"), what landed it, a failed sync, parked, a block by its parent, the state its next step waits in
 * ("Awaiting review", "Changes requested", "Draft": no action, so the slot of the Actions shows none), else the push
 * state. The facts the first covers stay beside it as a mark whose hover names them: a running robot never hides a
 * block or a conflict. A sync running lays over the cell.
 *
 * A leaf of its row: it reads the branch by its name, the status of its sync included, which the row leaves out
 * (`Branch.row`), so a sync that changes only the status of a branch renders this alone.
 */
export function BranchRowStatus({ name, wholeStackInHeader = false }: { name: string; wholeStackInHeader?: boolean }) {
  const branch = useBranch(name)
  return branch === undefined ? null : <RowStatusCell branch={branch} wholeStackInHeader={wholeStackInHeader} />
}

/**
 * The first column and the mark beside it; the robot's hooks only for a row that shows its robot, a few of the rows. It
 * renders for its branch and for what it selects of the next step (its status, what landed it), each kept while it
 * says the same, so the patches of every next step after a sync (the landing needs) render none of the cells
 * (`status:<name>` of the render counter)
 */
function RowStatusCell({ branch, wholeStackInHeader }: { branch: Branch; wholeStackInHeader: boolean }) {
  countRender(`status:${branch.name}`)
  const landedIn = useLandedIn(branch.name)
  const robot = useBranchRobot(branch.name)
  const parked = useParkedState(branch.name)
  // of the whole stack the row of a root hosts, where no island header shows it (`rowStatusOf`)
  const status = useRowPart(branch.name, "landing", step => rowStatusOf(branch.name, step), sameJson)
  const context = { branch, landedIn, robot, parked, wait: null }
  const cell = presentRowCell(status, context)
  const mark = presentRowMark(status, context)
  const first =
    cell.kind === "robot" && robot !== undefined ? (
      <RobotRowStatus branch={branch} robot={robot} running={cell.running} />
    ) : cell.kind === "landsWith" ? (
      <LandsWithStatus branch={branch} fact={cell.fact} wholeStackInHeader={wholeStackInHeader} />
    ) : cell.kind === "parked" && parked !== null ? (
      <ParkedStatus state={parked} />
    ) : cell.kind === "wait" ? (
      <RowWaitStatus name={branch.name} />
    ) : cell.kind === "text" ? (
      <BranchStatusBadge status={cell.texts} />
    ) : null
  if (mark === null) {
    return first
  }
  return (
    <div className="flex min-w-0 items-center gap-2">
      {first}
      <RowStatusMark mark={mark} />
    </div>
  )
}

/** The robot of the branch, running or finished on the branch as it is */
function RobotRowStatus({ branch, robot, running }: { branch: Branch; robot: PatronusRobot; running: boolean }) {
  const chip = useRowRobotChip(branch, robot)
  return running ? (
    <RunningRowRobot branchName={branch.name} robot={robot} chip={chip} />
  ) : (
    <RobotStatusChip branchName={branch.name} robot={robot} chip={chip} label={formatRobotLabel(robot, chip)} className={ROW_ROBOT} stackPath>
      <FinishedRobotIcon chip={chip} />
      <span className="truncate">{chip.label}</span>
      {chip.outdated && <StatusChipDot color="warning" testId="patronus-outdated-dot" />}
    </RobotStatusChip>
  )
}

/**
 * A running Safe Push of a branch built on it, or of its whole stack, lands the branch: "lands with oauth", muted, what
 * its commit lacks of the branch in `warning` (" · 2 commits not in it"), a failed check in `destructive`; the chip of
 * that robot, its details with its actions on hover, a click opens it in Patronus. The root of a small stack hosts its
 * whole stack (no island header shows it, `wholeStackInHeader`): the robot of the whole stack whole, its ring and its
 * time. The robot's hooks
 * only for a row a Safe Push lands, a few of the rows.
 */
function LandsWithStatus({ branch, fact, wholeStackInHeader }: { branch: Branch; fact: LandsWithFact; wholeStackInHeader: boolean }) {
  const span = useLandingSpan(branch.name)
  const hosts = useRowPart(branch.name, "landing", step => step?.hosted != null)
  const robot = span?.robot
  const failingChecks = useRobotFailingChecks(robot?.id)
  if (robot !== undefined && hosts && !wholeStackInHeader && fact.by.wholeStack) {
    return <StackRunningRobot root={fact.by.branch} robot={robot} />
  }
  const words = presentLandsWith(fact, robot, failingChecks)
  const text = (
    <>
      <span className="truncate" data-testid="landing-span">
        {words.text}
      </span>
      {words.after !== null && (
        <span className="shrink-0 text-warning" data-testid="landing-span-after">
          {words.after}
        </span>
      )}
      {words.failing !== null && (
        <span className="shrink-0 text-destructive" data-testid="landing-span-failing">
          {words.failing}
        </span>
      )}
      {words.checks !== null && (
        <span className="shrink-0 text-warning" data-testid="landing-span-checks">
          {words.checks}
        </span>
      )}
    </>
  )
  if (robot === undefined) {
    return (
      <span className="flex h-6 min-w-0 items-center text-sm text-muted-foreground" aria-label={words.label}>
        {text}
      </span>
    )
  }
  return (
    <LandingRobotChip fact={fact} robot={robot} label={words.label} lands={words.tooltip}>
      {text}
    </LandingRobotChip>
  )
}

/** The chip of the robot of another subject that lands the branch, its state of the subject it runs on (a branch, a stack branch) */
function LandingRobotChip({ fact, robot, label, lands, children }: { fact: LandsWithFact; robot: PatronusRobot; label: string; lands: string; children: ReactNode }) {
  const stack = useStackBranch(fact.by.wholeStack ? fact.by.branch : "")
  const owner = useBranch(fact.by.wholeStack ? "" : fact.by.branch)
  const chip = useRobotChip(
    robot,
    fact.by.wholeStack ? (stack?.tip ?? undefined) : owner?.commits[0]?.hash,
    (fact.by.wholeStack ? stack?.remoteStatus : owner?.remoteStatus) ?? null,
  )
  return (
    <RobotStatusChip
      branchName={fact.by.branch}
      robot={robot}
      chip={chip}
      label={label}
      className={cn(ROW_ROBOT, "gap-0 text-muted-foreground")}
      lands={lands}
      {...(fact.by.wholeStack && { stackRoot: fact.by.branch })}
    >
      {children}
    </RobotStatusChip>
  )
}

/**
 * The state the next step of the branch waits in ("Awaiting review", "Changes requested", "Draft"), which its slot of
 * actions doesn't show (of the whole stack the row of a root hosts, `useRowStepWait`); the step's hooks only for a row
 * that waits, a few of the rows
 */
function RowWaitStatus({ name }: { name: string }) {
  const wait = useRowStepWait(name)
  return wait === null ? null : <StepWaitStatus wait={wait} showKeys />
}

/** The facts the first column covers ("blocked by auth" beside a running Safe Push): a dot, their lines on hover */
function RowStatusMark({ mark }: { mark: RowMark }) {
  const label = mark.lines.join("\n")
  const delay = useRowTooltipDelay()
  return (
    <Tooltip lazy>
      <TooltipTrigger delay={delay} render={<span role="img" aria-label={label} className="flex size-4 shrink-0 items-center justify-center" data-testid="row-status-mark" />}>
        <StatusChipDot color={mark.color} testId="row-status-mark-dot" />
      </TooltipTrigger>
      <TooltipContent className="max-w-sm break-words whitespace-pre-line" description={false}>
        {label}
      </TooltipContent>
    </Tooltip>
  )
}

/**
 * "Parked", "Parked with auth": muted, a button whose hover (or click) opens why it stays local, the note whole with
 * its issue keys and web addresses as links one can follow and text one can select (the name cell of the parked branch
 * shows the note too, cut to its width)
 */
function ParkedStatus({ state }: { state: ParkedState }) {
  const what = state.with === null ? "Parked" : `Parked with ${state.with}`
  return (
    <div className="min-w-0">
      <Popover lazy>
        <PopoverTrigger
          openOnHover
          className="flex h-(--bd-row-status-h) max-w-full items-center gap-(--bd-row-gap) rounded-sm text-(length:--bd-row-text) leading-(--bd-row-leading) text-muted-foreground outline-none focus-visible:bd-focus"
          data-testid="parked-status"
          // the press opens the note, not the row
          onClick={event => event.stopPropagation()}
        >
          <CirclePauseIcon aria-hidden className="size-3.5 shrink-0" />
          <span className="truncate">{what}</span>
        </PopoverTrigger>
        {/* a portal: React passes its clicks to the row, which takes none of them (`isOwnRowClick`) */}
        <PopoverContent className="w-auto max-w-sm p-3 text-sm select-text" data-testid="parked-note">
          <LinkedText text={formatParkedLabel(state)} className="break-words" linkClassName="text-primary hover:underline" />
        </PopoverContent>
      </Popover>
    </div>
  )
}

function FinishedRobotIcon({ chip }: { chip: PatronusChipState }) {
  const Icon = patronusChipIcons[chip.kind]
  return <Icon className="size-3.5 shrink-0" />
}

/** "Safe Push: Failed", the mode, then the state */
function formatRobotLabel(robot: PatronusRobot, chip: PatronusChipState): string {
  return `${formatPushMode(robot.pushMode)}: ${chip.label}`
}

export interface RunningRowRobotProps {
  /** The branch the robot ran on; the root for the robot of the whole stack (`stackRoot`) */
  branchName: string
  robot: PatronusRobot
  chip: PatronusChipState
  /** The robot of a branch row, whose hover draws its path in the stack graph (`RobotStatusChipProps.stackPath`) */
  stackPath?: boolean
  /** The robot of the whole stack of this root (`RobotStatusChipProps.stackRoot`) */
  stackRoot?: string
  /**
   * In the title bar of a window, inside a `@container` of the room the stack bar leaves: the time while it fits, how
   * long it runs from 5rem, how long it still takes from 10rem, so a narrow window keeps the ring and the line, its
   * accessible name the time; `shared` with words after it in the same room ("lands with oauth"), which show first: the
   * time left from 20rem
   */
  titleBar?: "alone" | "shared"
}

/**
 * A running robot: the ring, how long it runs and how long it still takes ("18m · ~22m", past its usual time
 * "55m · usually ~40m"), and under it the line of the share of its usual time, indeterminate without history, past it
 * and while it cancels; one that will fail says so instead of the time left ("18m · Failing"), no use waiting for it, and
 * one with a check that failed every attempt so far, which Patronus retries, names it in `warning` instead ("18m · Air
 * Tests failing", "18m · 2 checks failing"; the robot card lists them). Its own component, as its time ticks: the Status cell of a branch row and the title bar of the review window show it.
 */
export function RunningRowRobot({ branchName, robot, chip, stackPath = true, stackRoot, titleBar }: RunningRowRobotProps) {
  const timing = useRobotTiming(robot, true)
  const canceling = robot.status === "canceling"
  const failing = isFailingChip(chip)
  const failingChecks = useRobotFailingChecks(robot.id)
  const checks = canceling || failing || failingChecks.length === 0 ? null : formatFailingChecksShort(failingChecks)
  const progress = formatRobotProgress(timing)
  // "Safe Push: Failing": the time left is no use for a robot that will fail
  const label = canceling || failing ? formatRobotLabel(robot, chip) : `${formatRobotLabel(robot, chip)}, ${checks ?? formatSpokenRobotProgress(timing)}`
  const text = failing ? ` · ${chip.label}` : checks !== null ? ` · ${checks}` : progress.eta === null ? null : ` · ${progress.eta}`
  const rest =
    checks === null || text === null ? (
      text
    ) : (
      <span className="text-warning" data-testid="robot-failing-checks">
        {text}
      </span>
    )
  return (
    // as wide as "59m · ~1h 59m" while it runs, so its time ticks without moving the columns; a robot past its usual
    // time ("55m · usually ~40m") widens its column once: a live value, which the cap of the state track leaves whole
    // (`data-live-width`)
    <div
      className={cn("relative flex h-(--bd-row-control-h) items-center", titleBar === undefined ? "min-w-[13ch]" : "min-w-0")}
      data-live-width={titleBar === undefined || undefined}
    >
      <RobotStatusChip
        branchName={branchName}
        robot={robot}
        chip={chip}
        label={label}
        className={cn(ROW_ROBOT, titleBar !== undefined && "min-w-0 shrink")}
        stackPath={stackPath}
        {...(stackRoot !== undefined && { stackRoot })}
      >
        <RobotRing className={cn("size-3.5 shrink-0", robotRingColor(failing))} />
        <span className={cn("truncate", titleBar !== undefined && "hidden @min-[5rem]:inline")} data-testid="robot-time">
          {canceling ? (
            chip.label
          ) : (
            <>
              <span className={failing ? undefined : "text-foreground"}>{progress.elapsed}</span>
              {titleBar === undefined || rest === null ? rest : <span className={titleBar === "alone" ? "hidden @min-[10rem]:inline" : "hidden @min-[20rem]:inline"}>{rest}</span>}
            </>
          )}
        </span>
        {chip.outdated && <StatusChipDot color="warning" testId="patronus-outdated-dot" />}
      </RobotStatusChip>
      {/* at the bottom of the row box, in the padding of the cell where the look has one (`--bd-robot-bar-bottom`): never over the next row */}
      <RobotProgressBar progress={canceling ? null : timing.progress} failing={failing && !canceling} className="absolute inset-x-0 bottom-(--bd-robot-bar-bottom) h-0.5" />
    </div>
  )
}
