import { useState } from "react"
import type { ReactNode } from "react"
import { cn } from "cn"
import { ChevronDownIcon, CircleXIcon } from "lucide-react"
import { useStore } from "zustand"
import { Button } from "@/components/ui/button"
import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger } from "@/components/ui/dropdown-menu"
import { Spinner } from "@/components/ui/spinner"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { ReviewCommitNotice } from "@/components/branch/ReviewCommitNotice"
import { RobotRing } from "@/components/branch/RobotProgress"
import { SafePushButton } from "@/components/branch/SafePushButton"
import { StatusChip, StatusChipDot } from "@/components/branch/StatusChip"
import { DropdownMenuItems } from "@/components/shared/DropdownMenuItems"
import { PendingSection } from "@/components/shared/PendingSection"
import { getRobotItems, robotProblemsReason, useRobotParts } from "@/hooks/useBranchNextStep"
import { useRobotDetails } from "@/hooks/useRobotDetails"
import { useRobotTiming } from "@/hooks/useRobotTiming"
import { useEarlierRobot } from "@/hooks/useRowRobot"
import type { PatronusProblem, PatronusRobot, PatronusRobotProfile, PatronusRobotProgress } from "@/lib/bindings"
import { formatCheckCounts } from "@/lib/check-counts"
import { openExternalUrl } from "@/lib/external-url"
import { formatFailingCheckCard } from "@/lib/failing-checks"
import { formatShortHash } from "@/lib/hash"
import type { MenuItem } from "@/lib/menu"
import { FROM_MENU } from "@/lib/menu"
import type { PatronusChipState } from "@/lib/patronus"
import { formatPushMode, formatRobotCommitNotice, getPatronusChipState, isFailingChip, openRobot, robotRingColor } from "@/lib/patronus"
import { patronusChipIcons } from "@/lib/patronus-icons"
import { openPullRequestUrl } from "@/lib/pull-request"
import { formatCheckProgress, formatRobotTimeLeft, formatRobotUsualTime } from "@/lib/robot-eta"
import { statusChipTextColors } from "@/lib/status-chip"
import { formatTimestamp } from "@/lib/time"
import { stackReadinessKey } from "@/lib/whole-stack"
import type { RobotAction } from "@/presenters/actions"
import { isRestart } from "@/presenters/actions"
import { formatPendingFact } from "@/presenters/next-step"
import { useBranch, useBranchRemoteStatus, useBranchTip, useRobotEstimate, useStackBranch } from "@/stores/branch-sync"
import {
  patronusStore,
  useBranchRobot,
  usePatronusAvailable,
  usePatronusPending,
  useRobotFailing,
  useRobotFailingChecks,
  useRobotNeedsReview,
  useRobotProblems,
  useRobotRestart,
} from "@/stores/patronus"

/**
 * The Patronus robot of the branch: the shield and the state ("Failed", "Merged", "Dry run passed"), in its hue, the
 * rotating ring while it runs; a `warning` dot when the branch changed since the robot took its commit (a branch only
 * rebuilt on a newer baseline did not). Hover shows the details, a click opens the robot in Patronus. Nothing without a
 * robot. `compact` (the landing overview, where the branch names need the room) shows the icon without the state text.
 * The branch row has the robot in its Status cell and its next step in the slot instead (`NextStepSlot`); the preview, the overview and the Landed
 * island show this chip.
 */
export function PatronusChip({ branchName, compact = false }: { branchName: string; compact?: boolean }) {
  const robot = useBranchRobot(branchName)
  const localTip = useBranchTip(branchName)
  const remote = useBranchRemoteStatus(branchName)
  const needsReview = useRobotNeedsReview(robot?.id)
  const failing = useRobotFailing(robot?.id)
  const earlier = useEarlierRobot(branchName, robot?.id)
  if (robot === undefined) {
    return null
  }

  const chip = getPatronusChipState(robot, localTip, remote, { needsReview, failing, earlier })
  const Icon = patronusChipIcons[chip.kind]
  return (
    <RobotStatusChip branchName={branchName} robot={robot} chip={chip} label={`${formatPushMode(robot.pushMode)}: ${chip.label}`}>
      {chip.kind === "running" ? <RobotRing className={cn("size-3.5", robotRingColor(isFailingChip(chip)))} /> : <Icon className="size-3.5" />}
      {!compact && chip.label}
      {chip.outdated && <StatusChipDot color="warning" testId="patronus-outdated-dot" />}
    </RobotStatusChip>
  )
}

export interface RobotStatusChipProps {
  branchName: string
  robot: PatronusRobot
  chip: PatronusChipState
  /** The accessible name: "Safe Push: Failed" */
  label: string
  /** The look of the chip in the Status cell of the row (`StatusChip`) */
  className?: string
  /**
   * The robot of a branch row: hovered or focused, the stack graph draws the path to the root and the landing span
   * (`data-stack-path`, `stack-view.ts`); the chip of the running robot and of the finished one are one control for the
   * hover (`controlKey`), as the robot ends under the pointer
   */
  stackPath?: boolean
  /** The robot of the whole stack of this root (`PatronusRobotDetailsProps.stackRoot`) */
  stackRoot?: string
  /** What the robot does to the row it shows on (`PatronusRobotDetailsProps.lands`) */
  lands?: string
  /** The icon, the text and the dots */
  children: ReactNode
}

/**
 * The `StatusChip` of a robot: hover opens its details (its actions, `getGatedRobotActions`), asked for while open; a
 * click opens the robot in Patronus. `patronus-chip` with its kind, colour and the outdated mark for the E2E tests.
 */
export function RobotStatusChip({ branchName, robot, chip, label, className, stackPath = false, stackRoot, lands, children }: RobotStatusChipProps) {
  const [open, setOpen] = useState(false)
  return (
    <StatusChip
      label={label}
      color={chip.color}
      data={{
        "data-testid": "patronus-chip",
        "data-kind": chip.kind,
        "data-color": chip.color,
        "data-outdated": chip.outdated || undefined,
        "data-stack-path": stackPath ? "landing" : undefined,
      }}
      details={
        <PatronusRobotDetails
          key={robot.id}
          branchName={branchName}
          robot={robot}
          loadDetails={open}
          {...(stackRoot !== undefined && { stackRoot })}
          {...(lands !== undefined && { lands })}
        />
      }
      detailsTestId="patronus-popover"
      onActivate={() => openRobot(robot)}
      onOpenChange={setOpen}
      className={className}
      controlKey={stackPath ? `row-robot:${branchName}` : undefined}
    >
      {children}
    </StatusChip>
  )
}

export interface PatronusRobotDetailsProps {
  branchName: string
  robot: PatronusRobot
  /** Asks Patronus for the profile, the checks and the problems (the popover is open) */
  loadDetails: boolean
  /**
   * The robot of the whole stack of this root, on its stack branch `{prefix}/stack/<root>`: its commit is the stack
   * branch's, and no Safe Push of a branch takes its place
   */
  stackRoot?: string
  /**
   * What the robot does to the branch of the row it shows on, when it is another's: "A Safe Push of oauth lands this
   * branch with it", what its commit lacks of the branch, a failed check, a line each, below its name
   */
  lands?: string
}

/**
 * The mode and the state with "Open in Patronus" as an icon, the name, what it does to the branch of the row it shows
 * on when it is another's (`lands`), the target, the commit and the times, the checks of a running robot that failed
 * every attempt so far (which the session reads with each poll, a line each with its first failed tests), a notice
 * when the branch changed since the robot took its commit (a quiet line when it was only rebuilt on a newer baseline),
 * why a failed robot failed (its problems, the session read them ahead), then the actions of the robot as the branch
 * menu names them (`RobotActionRows`), then what its details tell once they come: the profile, the progress, the checks
 * and the problems not known as it opened. The chip popover and the branch preview show it, one per robot (`key`).
 */
export function PatronusRobotDetails({ branchName, robot, loadDetails, stackRoot, lands }: PatronusRobotDetailsProps) {
  const needsReview = useRobotNeedsReview(robot.id)
  const failing = useRobotFailing(robot.id)
  const failingChecks = useRobotFailingChecks(robot.id)
  // a restart or a cancel that runs shows in its button
  const branchTip = useBranchTip(branchName)
  const branchRemote = useBranchRemoteStatus(branchName)
  const stack = useStackBranch(stackRoot ?? "")
  const localTip = stackRoot === undefined ? branchTip : (stack?.tip ?? undefined)
  const remote = stackRoot === undefined ? branchRemote : (stack?.remoteStatus ?? null)
  const earlier = useEarlierRobot(stackRoot === undefined ? branchName : stackReadinessKey(stackRoot), robot.id)
  const chip = getPatronusChipState(robot, localTip, remote, { needsReview, failing, earlier })
  const Icon = patronusChipIcons[chip.kind]
  const details = useRobotDetails(robot.id, loadDetails)
  // why a failed robot of the table failed, read ahead by the session: the reason stands above the actions when it was
  // known as the card opened, else it comes with the details, past them
  const readProblems = useRobotProblems(robot.id)
  const [reasonFirst] = useState(() => readProblems !== undefined)
  const problems = readProblems ?? details?.problems ?? []
  // what its restart does, as Rust decides it of the branch and its remote (`restart_action`)
  const restart = useRobotRestart(robot.id)?.action ?? null
  const notice = formatRobotCommitNotice(robot, chip, localTip, restart)
  const branch = useBranch(branchName)
  const patronusAvailable = usePatronusAvailable()
  // a store read beside the stores the details select: it changes with `needsReview` and the failure of the problems
  const problemsUnknown = useStore(patronusStore, () => robotProblemsReason(robot, branch ?? null))
  const robotParts = useRobotParts(robot)
  // the profile known as the card opened (a poll or the start named it) stands with the facts above the actions, and the
  // usual time of its start line is of it for as long as the card is open: the details may name it only later
  const [openedProfile] = useState<PatronusRobotProfile | null>(() => robot.profile ?? null)
  const openedProfileName = openedProfile?.name ?? null
  // so is the estimate from history the usual time is of: a robot that finished meanwhile changes it on the next open
  const estimate = useRobotEstimate(robot.id)
  const [openedEstimate] = useState(() => estimate)
  // the details name it; one they name late comes past the actions
  const lateProfileName = openedProfileName === null ? (details?.profileName ?? robot.profile?.name ?? null) : null
  const actions = getRobotItems(robot, robotParts)
  const running = robot.status === "running"
  return (
    <div className="flex flex-col gap-3 text-sm" data-testid="patronus-details">
      <div className="flex flex-col gap-1">
        <div className="flex items-center gap-2 text-xs">
          <span className={cn("flex items-center gap-1 font-medium", statusChipTextColors[chip.color])}>
            <Icon className="size-3.5" />
            {formatPushMode(robot.pushMode)}
          </span>
          <span className={cn("whitespace-nowrap", statusChipTextColors[chip.color])} data-testid="patronus-state">
            {chip.label}
          </span>
          <RobotOpenButton actions={actions} />
        </div>
        <p className="leading-snug font-medium break-words" data-testid="patronus-name">
          {robot.name}
        </p>
        {lands !== undefined && (
          <p className="text-xs leading-snug break-words whitespace-pre-line text-muted-foreground" data-testid="patronus-lands">
            {lands}
          </p>
        )}
      </div>

      <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1 text-xs">
        <dt className="text-muted-foreground">Into</dt>
        <dd className="break-words" data-testid="patronus-target">
          {robot.targetBranch}
        </dd>
        {robot.sourceRevision !== null && (
          <>
            <dt className="text-muted-foreground">Commit</dt>
            <dd className="font-mono" data-testid="patronus-revision">
              {formatShortHash(robot.sourceRevision)}
            </dd>
          </>
        )}
        {openedProfileName !== null && (
          <>
            <dt className="text-muted-foreground">Profile</dt>
            <dd className="break-words" data-testid="patronus-profile-name">
              {openedProfileName}
            </dd>
          </>
        )}
        {robot.startedBy != null && (
          <>
            <dt className="text-muted-foreground">Started by</dt>
            <dd className="break-words" data-testid="patronus-started-by">
              {robot.startedBy}
            </dd>
          </>
        )}
        {robot.startTime > 0 && (
          <>
            <dt className="text-muted-foreground">Started</dt>
            <dd className="text-muted-foreground" data-testid="patronus-started">
              {formatTimestamp(robot.startTime)}
              {running && ` · ${formatRobotUsualTime(robot, openedEstimate, openedProfileName)}`}
            </dd>
          </>
        )}
        {robot.finishTime !== null && (
          <>
            <dt className="text-muted-foreground">Finished</dt>
            <dd className="text-muted-foreground">{formatTimestamp(robot.finishTime)}</dd>
          </>
        )}
        {robot.status === "running" && failingChecks.length > 0 && (
          <>
            <dt className="text-muted-foreground">Failing</dt>
            <dd className="flex flex-col gap-1 break-words text-warning" data-testid="patronus-failing-checks">
              {failingChecks.map(check => {
                const { attempts, attemptsLeft, failures } = formatFailingCheckCard(check)
                const buildUrl = check.buildUrl
                return (
                  <div key={check.name} className="flex flex-col gap-0.5" data-testid="patronus-failing-check">
                    <div className="flex flex-wrap gap-x-1">
                      {buildUrl === null ? (
                        check.name
                      ) : (
                        <button
                          type="button"
                          className="underline underline-offset-2 outline-none focus-visible:bd-focus"
                          aria-label={`Open ${check.name} build`}
                          onClick={() => openExternalUrl(buildUrl, "the CI build")}
                        >
                          {check.name}
                        </button>
                      )}
                      <span data-testid="patronus-failing-check-attempts">{attempts}</span>
                      <span className={attemptsLeft === "no attempts left" ? "text-destructive" : undefined} data-testid="patronus-failing-check-attempts-left">
                        · {attemptsLeft}
                      </span>
                    </div>
                    {failures !== null && (
                      <span
                        className="text-muted-foreground"
                        data-testid="patronus-failing-check-failures"
                        title={check.failures.tests.length > 0 ? check.failures.tests.join("\n") : undefined}
                      >
                        {failures}
                      </span>
                    )}
                  </div>
                )
              })}
            </dd>
          </>
        )}
        {robot.cancellationReason !== null && (
          <>
            <dt className="text-muted-foreground">Reason</dt>
            <dd className="break-words" data-testid="patronus-cancellation-reason">
              {robot.cancellationReason}
            </dd>
          </>
        )}
      </dl>

      <ReviewCommitNotice text={notice} outdated={chip.outdated} testId="patronus" />

      {reasonFirst && <RobotReason problems={problems} needsReview={needsReview} robot={robot} />}

      {/*
        what the details of the robot tell comes a frame or more after the card opened, when the session read them (and
        why a robot failed when the session had not read it ahead): on the side of the actions away from the edge the
        card hangs by, below them in a card hung by its top edge, above them in one hung by its bottom edge (over its
        chip, or beside it against the bottom of the window: `data-side` and `data-hang` of the popup), so their coming
        moves no action under the pointer (Safe Push moved 28 px). The order of the rows on the screen is not the order
        of the focus then: accepted, the actions come first for the keyboard
      */}
      <div className="flex flex-col gap-3 in-data-[hang=bottom]:flex-col-reverse in-data-[side=top]:flex-col-reverse">
        <RobotActionRows
          actions={actions}
          // the form is below the row: an open branch preview closes first (`SafePushButton`)
          leading={
            needsReview && robot.pullRequest == null && patronusAvailable && branch !== undefined && stackRoot === undefined ? (
              <SafePushButton branch={branch} variant="outline" fixedEdge="start" />
            ) : null
          }
        />
        {(lateProfileName !== null || running || details?.checks != null || (!reasonFirst && (problems.length > 0 || needsReview)) || problemsUnknown !== null) && (
          <div className="flex flex-col gap-3" data-testid="patronus-late-details">
            {(lateProfileName !== null || running || details?.checks != null) && (
              <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1 text-xs">
                {lateProfileName !== null && (
                  <>
                    <dt className="text-muted-foreground">Profile</dt>
                    <dd className="break-words" data-testid="patronus-profile-name">
                      {lateProfileName}
                    </dd>
                  </>
                )}
                {/* the time left from history until the CI tells it, which the details bring */}
                {running && (
                  <>
                    <dt className="text-muted-foreground">Progress</dt>
                    <dd className="break-words tabular-nums" data-testid="patronus-progress">
                      <RobotProgressText robot={robot} progress={details?.progress ?? null} />
                    </dd>
                  </>
                )}
                {details?.checks != null && (
                  <>
                    <dt className="text-muted-foreground">Checks</dt>
                    <dd className={cn("break-words", details.checks.failed > 0 && "text-destructive")} data-testid="patronus-checks">
                      {formatCheckCounts(details.checks)}
                    </dd>
                  </>
                )}
              </dl>
            )}
            {!reasonFirst && <RobotReason problems={problems} needsReview={needsReview} robot={robot} />}

            {/* why it failed is still to come or Patronus didn't give it: the restart and the prompts wait, and say why here */}
            {problemsUnknown !== null && (
              <p
                className={cn("text-xs", problemsUnknown === formatPendingFact("robotProblems") ? "text-muted-foreground" : "text-warning")}
                data-testid="patronus-problems-unknown"
              >
                {problemsUnknown}
              </p>
            )}
          </div>
        )}
      </div>
    </div>
  )
}

/**
 * Why a robot failed or will fail: its problems of severity error, and how to go on when it failed for missing
 * approvals (`needsReview`, of the same answer of the session); nothing without either
 */
function RobotReason({ problems, needsReview, robot }: { problems: readonly PatronusProblem[]; needsReview: boolean; robot: PatronusRobot }) {
  return (
    <>
      {problems.length > 0 && (
        <ul className="flex flex-col gap-1 text-xs text-destructive" data-testid="patronus-problems">
          {problems.map(problem => (
            <li key={problem.title} className="flex items-start gap-1.5">
              <CircleXIcon className="mt-px size-3.5 shrink-0" />
              {problem.title}
            </li>
          ))}
        </ul>
      )}
      {needsReview && (
        <p className="text-xs text-warning" data-testid="patronus-needs-review">
          {robot.pullRequest == null ? (
            "The code owners did not approve the changes. Get their approvals in the pull request of the branch, then start a new Safe Push from it: a restart has no pull request to count them in."
          ) : (
            <>
              {"The code owners did not approve the changes in pull request "}
              <PullRequestLink pullRequest={robot.pullRequest} />
              {". Restart once they approve: the restart counts the approvals the pull request has by then."}
            </>
          )}
        </p>
      )}
    </>
  )
}

/** "Open in Patronus" of the actions of a robot as an icon beside its state: a click on its chip opens the robot too */
export function RobotOpenButton({ actions }: { actions: readonly RobotAction[] }) {
  const open = actions.find(action => action.id === "open-robot")
  if (open === undefined) {
    return null
  }
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button variant="ghost" size="icon-xs" className="ml-auto text-muted-foreground" aria-label={open.label} data-action={open.id} onClick={() => open.onSelect(FROM_MENU)} />
        }
      >
        {open.icon && <open.icon />}
      </TooltipTrigger>
      <TooltipContent description={false}>{open.label}</TooltipContent>
    </Tooltip>
  )
}

/**
 * The actions of a robot below its details, named as in the branch menu (a bare "Cancel" reads like closing the
 * popover), "Open in Patronus" aside (`RobotOpenButton`): what decides the robot first, its restart as the primary button
 * (it pushes a change not pushed yet first, cancels a running robot first) and its cancel, after `leading`; then
 * "Start in Air" as the primary way to fix (it opens the New Session tab in the IDE that has the repository open), the prompt for
 * an agent, its variant with the CI details in the menu of its split button, and the pull request it was started from.
 * The first row stands next to the edge the card hangs by (`data-hang`), so the second, which goes when the robot
 * turns out to need review, moves no first-row action
 */
export function RobotActionRows({ actions, leading = null }: { actions: readonly RobotAction[]; leading?: ReactNode }) {
  const of = (id: RobotAction["id"]) => actions.find(action => action.id === id)
  const restart = actions.find(isRestart)
  const cancel = of("cancel-robot")
  const prompt = of("copy-robot-prompt")
  const fullPrompt = of("copy-robot-full-prompt")
  const startInAir = of("start-robot-in-air")
  const pullRequest = of("open-robot-pull-request")
  const decides = leading !== null || restart !== undefined || cancel !== undefined
  const more = prompt !== undefined || startInAir !== undefined || pullRequest !== undefined
  if (!decides && !more) {
    return null
  }
  return (
    <div className="flex flex-col gap-2 in-data-[hang=bottom]:flex-col-reverse in-data-[side=top]:flex-col-reverse">
      {decides && (
        <div className="flex flex-wrap gap-2">
          {leading}
          {restart !== undefined && <RobotActionButton action={restart} variant="default" />}
          {cancel !== undefined && <RobotActionButton action={cancel} />}
        </div>
      )}
      {more && (
        <div className="flex flex-wrap gap-2">
          {startInAir !== undefined && <RobotActionButton action={startInAir} variant="default" />}
          {prompt !== undefined && (fullPrompt === undefined ? <RobotActionButton action={prompt} /> : <PromptSplitButton prompt={prompt} fullPrompt={fullPrompt} />)}
          {pullRequest !== undefined && <RobotActionButton action={pullRequest} />}
        </div>
      )}
    </div>
  )
}

/** "Copy Prompt for Agent" with a menu of "Copy Prompt with CI Details", which waits for what the prompt waits for */
function PromptSplitButton({ prompt, fullPrompt }: { prompt: RobotAction; fullPrompt: RobotAction }) {
  return (
    <div className="flex" role="group" aria-label={prompt.label}>
      <RobotActionButton action={prompt} className="rounded-r-none" />
      <DropdownMenu>
        <DropdownMenuTrigger
          disabled={fullPrompt.disabled}
          render={<Button variant="outline" size="icon-xs" className="-ml-px rounded-l-none" aria-label="More Prompts" data-action="robot-prompts" />}
        >
          <ChevronDownIcon />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="w-auto min-w-36" finalFocus={false}>
          <DropdownMenuItems groups={[[fullPrompt]]} />
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  )
}

/**
 * The row Progress of a running robot: the estimate of the CI the details read ("about 9 min left · Unit Tests 93%"), its
 * time left from history while the CI tells none ("about 22 min left · Unit Tests 93%", "running 18 min"), "probably
 * hanging" in `warning`; it ticks, so it is its own component
 */
function RobotProgressText({ robot, progress }: { robot: PatronusRobot; progress: PatronusRobotProgress | null }) {
  const timing = useRobotTiming(robot)
  const ciTellsTime = progress !== null && (progress.remainingSeconds !== null || progress.overtimeSeconds !== null)
  const text = [ciTellsTime ? "" : formatRobotTimeLeft(timing), progress === null ? "" : formatCheckProgress(progress)].filter(part => part !== "").join(" · ")
  if (progress?.probablyHanging !== true) {
    return text
  }
  return (
    <>
      {text}
      <span className="text-warning">{text === "" ? "Probably hanging" : " · probably hanging"}</span>
    </>
  )
}

/** "#1078" in a sentence, a link that opens the pull request the robot was started from */
function PullRequestLink({ pullRequest }: { pullRequest: { readonly number: number; readonly url: string } }) {
  return (
    <button type="button" className="rounded-sm underline-offset-2 outline-none hover:underline focus-visible:bd-focus" onClick={() => openPullRequestUrl(pullRequest.url)}>
      {`#${pullRequest.number}`}
    </button>
  )
}

/**
 * An action of the robot as an `outline` button; a disabled one says why on hover. `data-action` names it: a restart
 * that pushes first has the name of a restart
 */
export function RobotActionButton({ action, variant = "outline", className }: { action: MenuItem; variant?: "outline" | "default"; className?: string }) {
  // a restart or a cancel that runs in the session: the spinner in place of its icon (`with_operations`)
  const running = action.running === true
  const content = (
    <>
      {running ? <Spinner data-icon="inline-start" /> : action.icon && <action.icon data-icon="inline-start" />}
      {action.label}
    </>
  )
  // one root whether there is a reason to say or not: the button keeps its node, its focus and its hover as its reason
  // comes and goes (openspec/specs/branch/branch-row/spec.md, Hover and click)
  return (
    <Tooltip disabled={action.description === undefined}>
      <TooltipTrigger
        render={
          // the hover says why: Base UI keeps the button focusable, dimmed by `Button` unless it runs
          <Button
            variant={variant}
            size="xs"
            data-action={action.id}
            disabled={action.disabled}
            aria-busy={running || undefined}
            focusableWhenDisabled
            className={className}
            onClick={() => action.onSelect(FROM_MENU)}
          />
        }
      >
        {content}
      </TooltipTrigger>
      <TooltipContent>{action.description}</TooltipContent>
    </Tooltip>
  )
}

/** The robot of the branch in the branch preview, above the commits; nothing without one */
export function BranchPatronusSection({ branchName }: { branchName: string }) {
  const robot = useBranchRobot(branchName)
  // Patronus hasn't answered with its robots: the section of a pushed branch, which a Safe Push may test, holds its
  // place until it did
  const pending = usePatronusPending()
  const pushed = useBranchRemoteStatus(branchName)?.exists === true
  if (robot === undefined) {
    return pending && pushed ? <PendingSection label="Patronus" text={`Asking Patronus for the Safe Push of ${branchName}…`} testId="branch-preview-patronus-pending" /> : null
  }
  return (
    <section aria-label="Patronus" className="rounded-lg border border-border p-3" data-testid="branch-preview-patronus">
      <PatronusRobotDetails key={robot.id} branchName={branchName} robot={robot} loadDetails />
    </section>
  )
}
