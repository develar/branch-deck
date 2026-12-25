import type { KeyboardEvent, ReactNode } from "react"
import { cn } from "cn"
import { FoldVerticalIcon, GitPullRequestIcon, UnfoldVerticalIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { ActionTracks } from "@/components/branch/ActionTracks"
import { ColumnTrack } from "@/components/branch/BranchColumns"
import { ChildrenPushButton } from "@/components/branch/ChildrenPushButton"
import { LandingNodeHover } from "@/components/branch/LandingNodeHover"
import { GaplessAnchors, NextStepSlot, WholeStackRequestReviewAnchor } from "@/components/branch/NextStepSlot"
import { ClosePullRequestButton, OrphanedStackPullRequestLine } from "@/components/branch/OrphanedStackPullRequest"
import { RobotRing } from "@/components/branch/RobotProgress"
import { BranchRunningRobot, StackRunningRobot } from "@/components/branch/RunningRobotChip"
import { LaneNodeDot } from "@/components/branch/StackLanes"
import { StepWaitStatus } from "@/components/branch/StepWaitStatus"
import { WholeStackSlot } from "@/components/branch/WholeStackSlot"
import { CollapsibleCard } from "@/components/shared/CollapsibleCard"
import { DropdownMenuItems } from "@/components/shared/DropdownMenuItems"
import { KeepFocusOnLeave } from "@/components/shared/KeepFocusOnLeave"
import { MoreActionsMenu } from "@/components/shared/MoreActionsMenu"
import { ReviewChangesButton } from "@/components/shared/ReviewChangesButton"
import { menuSources, useMenuStores } from "@/hooks/useBranchContextActions"
import { useStackBranchPushAlone } from "@/hooks/useBranchPushes"
import { useLandingNode, useStackLandingNode, useStackNodeBranch } from "@/hooks/useLandingNode"
import { useOrphanedStackPullRequest } from "@/hooks/useOrphanedStackPullRequest"
import { useRobotTiming } from "@/hooks/useRobotTiming"
import { requestSafePush } from "@/hooks/useSafePush"
import { useSettledStackLine } from "@/hooks/useSettledLayout"
import { useSourceMemo } from "@/hooks/useSourceMemo"
import { useStackNextStep, useStackStepWait } from "@/hooks/useStackNextStep"
import { useStackStates } from "@/hooks/useStackStates"
import { getWholeStackMenu } from "@/hooks/useWholeStackActions"
import { useWholeStackRobot } from "@/hooks/useWholeStackRobot"
import type { ActionId, LandingNodeKind, PatronusRobot, PullRequest } from "@/lib/bindings"
import { formatBranchCount, formatBranchesAndCommits } from "@/lib/branch"
import { isCopyKey } from "@/lib/clipboard"
import type { MenuItem, MenuItemGroups } from "@/lib/menu"
import { FROM_MENU, selectMenuItemById, stackItemId } from "@/lib/menu"
import { formatPushMode } from "@/lib/patronus"
import { hasKeyModifier } from "@/lib/preview-keys"
import { openPullRequest } from "@/lib/pull-request"
import { countRender } from "@/lib/render-counts"
import { formatRobotProgress } from "@/lib/robot-eta"
import type { StackIsland } from "@/lib/stack-collapse"
import type { StackStateChip } from "@/lib/stack-state"
import { getStackStateChips } from "@/lib/stack-state"
import { joinNames } from "@/lib/text"
import { showToast } from "@/lib/toast-message"
import { textColorClassName } from "@/lib/ui-types"
import { formatWholeStackApprovals, stackReadinessKey } from "@/lib/whole-stack"
import type { ChildrenPushOrder } from "@/stores/branch-sync"
import { isForkingRoot, mainLineOf, pushOrdersIn, structureIn, useBranch, useBranchSync, usePushSlot, useStackBranch, useStackPush, useStaleNeeds } from "@/stores/branch-sync"
import { requestReveal } from "@/stores/commit-move"
import { useBranchRobot, usePushHold, useStackRobot } from "@/stores/patronus"
import { useRepositoryPullRequestMap, useStackPullRequest } from "@/stores/pull-requests"
import { getReadinessTarget } from "@/stores/review-readiness"
import { getStackIslandHeader, toggleStackCollapsed } from "@/stores/stack-collapse"

interface IslandSummary {
  branchCount: number
  commitCount: number
  /** What a "Push with Children" of the root pushes, as Rust orders it (`ChildrenPush`); null with nothing stacked on it to push */
  children: ChildrenPushOrder | null
  /** The commits that push sends */
  pushCommits: number
  /**
   * A Safe Push runs in the stack: every one holds the root (`PushHold`), and the header offers no push nor Safe Push. A
   * merged one that landed the root is no such hold: the rest of the stack pushes and lands without it
   */
  rootHeld: boolean
  /** The main line, root first (`mainLineOf`): its last branch is the Safe Push of the header */
  mainLine: string[]
  /** The branches of the stack, the root first, parents before children */
  members: string[]
}

/**
 * The size of the stack on `root` and what its push sends, over the whole stack: a filter that shows a part of it
 * doesn't change what the stack holds; the states of its branches are `useStackStates`
 */
function useIslandSummary(root: string): IslandSummary | null {
  const rootHold = usePushHold(root)
  // a string, so the store notifies only when the summary changes
  const key = useBranchSync(state => {
    const descendants = structureIn(state, root).descendants
    const branches = [root, ...descendants].flatMap(name => state.branches[name] ?? [])
    if (state.branches[root] === undefined) {
      return ""
    }
    // what the rows offer, as Rust orders it: the landed, held and parked branches left out
    const children = pushOrdersIn(state, root).children
    const pushOrder = children?.order ?? []
    return JSON.stringify({
      branchCount: branches.length,
      commitCount: branches.reduce((sum, branch) => sum + branch.commitCount, 0),
      children,
      pushCommits: pushOrder.reduce((sum, name) => sum + (state.branches[name]?.remoteStatus?.commitsAhead ?? 0), 0),
      rootHeld: rootHold !== null && rootHold.kind !== "landed",
      mainLine: mainLineOf(state, root),
      members: branches.map(branch => branch.name),
    } satisfies IslandSummary)
  })
  return key === "" ? null : (JSON.parse(key) as IslandSummary)
}

export interface StackIslandCardProps {
  island: StackIsland
  /** A filter shows its matches in their stacks: the island doesn't collapse */
  filtered: boolean
  /** The landing spans of the running robots, ancestor → the branch whose robot lands it (`useLandingSpans`) */
  landing: ReadonlyMap<string, string>
  /** The table of the stack's rows */
  children: ReactNode
}

/**
 * A big stack (`stackIslandRoots`) as an island of its own below the branch table: a header that sizes the stack and
 * says what it holds, each state a link to its first branch ("1 failed", "23 to push"), its pull requests and what a
 * running Safe Push lands, the running robot of the whole stack with its time and its actions, then the actions of a branch row for the whole stack: the push ("↑ 41", Push with Children of
 * the root), the Safe Push of the whole stack (one robot lands every branch of it), its review and "⋯"; no push nor start
 * while a Safe Push runs in the stack. Its popover opens at the header, collapsed or not; the keys of a row work on the
 * focused header (`handleIslandKey`). Then
 * the rows of the stack, the rows of the table: each shows its commits while expanded. It collapses into its header
 * (`collapsedStacks`, as a stack of the table into its root).
 */
export function StackIslandCard({ island, filtered, landing, children }: StackIslandCardProps) {
  const { root } = island
  countRender(`island:${root}`)
  const summary = useIslandSummary(root)
  if (summary === null) {
    return null
  }
  const open = !island.collapsed
  return (
    <CollapsibleCard
      data-testid="stack-island"
      data-stack-root={root}
      open={open}
      onOpenChange={next => {
        // under a filter the island shows the matches of the stack
        if (!filtered) {
          toggleStackCollapsed(root, !next)
        }
      }}
      header={<IslandHeader root={root} summary={summary} landing={landing} />}
      onHeaderKeyDown={event => handleIslandKey(event, root)}
      actions={
        <>
          <StackPullRequestButton root={root} />
          <StackWaitStatus root={root} held={summary.rootHeld} />
          <IslandRobot root={root} />
          <IslandStateChips root={root} />
          {/* the header has the padding of the look (`--bd-section-head-*`): its actions end where the Actions cell of the
              rows ends (the inset of the table and the padding of a cell), wider in the classic look */}
          <div className="mr-[calc(var(--bd-table-x)+var(--bd-cell-x)-var(--bd-section-head-mx)-var(--bd-section-head-x))]">
            {/* in the tracks of the Actions column: the push, the step and "⋯" stand where those of the rows stand */}
            <ActionTracks data-testid="stack-island-actions">
              <ColumnTrack track="push">
                <IslandPush root={root} push={summary} />
              </ColumnTrack>
              <ColumnTrack track="step">
                <StackSafePushSlot root={root} summary={summary} />
              </ColumnTrack>
              <ColumnTrack track="more" className="gap-0.5">
                <ReviewChangesButton of={`the ${root} stack`} testId="stack-island-review" onClick={() => runIslandItem(root, "review-changes")} />
                <MoreActionsMenu name={`the ${root} stack`} menu={<StackIslandMenu root={root} collapsed={island.collapsed} />} />
              </ColumnTrack>
            </ActionTracks>
          </div>
        </>
      }
    >
      {children}
    </CollapsibleCard>
  )
}

/** The keys of a focused branch row on the focused header, by the physical key, as the actions of the whole stack */
const ISLAND_KEYS: Readonly<Record<string, ActionId>> = { KeyD: "review-changes", KeyO: "open-pull-request", KeyP: "push-with-children" }

/**
 * A key on the focused header does to the whole stack what it does to the branch of a focused row: S opens its Safe Push
 * popover at the header, D reviews it, O opens its pull request, P pushes it (Push with Children), ⌘C copies the full name
 * of its stack branch; D reviews the row under the pointer instead, as anywhere (`usePreviewHotkeys`)
 */
function handleIslandKey(event: KeyboardEvent, root: string): void {
  if (event.repeat) {
    return
  }
  if (isCopyKey(event)) {
    if (runIslandItem(root, "copy-full-branch-name")) {
      event.preventDefault()
    }
    return
  }
  if (hasKeyModifier(event)) {
    return
  }
  if (event.code === "KeyS") {
    event.preventDefault()
    // Enter starts it
    void requestSafePush(stackReadinessKey(root), { mode: "rebaseAutosquash", via: "key", placement: "stack-header" })
    return
  }
  const action = ISLAND_KEYS[event.code]
  if (action !== undefined && !(event.code === "KeyD" && document.querySelector("tr[data-row-id]:hover") !== null)) {
    event.preventDefault()
    runIslandItem(root, action)
  }
}

/** Runs the item `id` of the menu of the whole stack as a click on it does, a disabled one says why; false without it */
function runIslandItem(root: string, id: string): boolean {
  const item = selectMenuItemById(getWholeStackMenu(root, { withPush: true, landInPieces: true }), stackItemId(id), FROM_MENU, refused => {
    if (refused.description !== undefined) {
      showToast({ type: "info", title: refused.description })
    }
  })
  return item !== undefined
}

/**
 * The push of the header, Push with Children of the root: shown while it can run (Rust's `PushSlot.headerNone`) and while a
 * push of the stack runs, whose progress it is; the header has the focus once it leaves with it
 */
function IslandPush({ root, push }: { root: string; push: IslandSummary }) {
  const slot = usePushSlot(root)
  const pushes = useStackPush(root) !== null
  const pushesAlone = useStackBranchPushAlone(root)
  const testId = "stack-island-push"
  const descriptionTestId = `${testId}-description`
  return (
    <KeepFocusOnLeave
      shown={(slot !== null && slot.headerNone !== true) || pushes || pushesAlone}
      within={`[data-stack-root="${CSS.escape(root)}"] [data-testid=${testId}], [data-testid=${descriptionTestId}]`}
      onFocusLost={() => getStackIslandHeader(root)?.focus({ preventScroll: true })}
    >
      <ChildrenPushButton root={root} push={push} testId={testId} descriptionTestId={descriptionTestId} />
    </KeepFocusOnLeave>
  )
}

/** Where the whole stack is on its way into master, as the node of a row says it of a branch; the hover says it (`LandingNodeHover`) */
function IslandLandingNode({ root }: { root: string }) {
  const node = useStackLandingNode(root)
  // a straight chain shows the node of its last branch, and the robot of that branch
  const leaf = useStackNodeBranch(root)
  if (node === null) {
    return null
  }
  return (
    <LandingNodeHover
      node={node}
      subject={leaf === null ? { kind: "stack", root } : { kind: "branch", name: leaf }}
      trigger={<span className="flex shrink-0" data-testid="stack-island-node" />}
    >
      <LaneNodeDot kind={node.kind} />
    </LandingNodeHover>
  )
}

function IslandHeader({ root, summary, landing }: { root: string; summary: IslandSummary; landing: ReadonlyMap<string, string> }) {
  const { linesRef, reserved } = useSettledStackLine(root)
  // the branches whose robot lands a part of the stack, with the count of the branches it lands, itself included
  const landed = new Map<string, number>()
  for (const name of summary.members) {
    const by = landing.get(name)
    if (by !== undefined) {
      landed.set(by, (landed.get(by) ?? 1) + 1)
    }
  }
  return (
    <div className="flex min-w-0 flex-col gap-0.5">
      <div className="flex min-w-0 items-center gap-2">
        <IslandLandingNode root={root} />
        <h2 className="truncate text-sm font-semibold text-foreground" data-testid="stack-island-root">
          {root}
        </h2>
        <span className="shrink-0 text-sm text-muted-foreground tabular-nums" data-testid="stack-island-size">
          {`Stack · ${formatBranchesAndCommits(summary.branchCount, summary.commitCount)}`}
        </span>
      </div>
      {/* " · " between the items of the line, as between the parts of every line: each item may render nothing */}
      <div
        ref={linesRef}
        className={cn(
          "flex min-w-0 flex-wrap items-center gap-x-1 text-xs text-muted-foreground *:not-first:before:mr-1 *:not-first:before:text-muted-foreground *:not-first:before:content-['·']",
          reserved ? "min-h-lh" : "empty:hidden",
        )}
        data-testid="stack-island-lines"
        data-reserved={reserved || undefined}
      >
        <WholeStackPullRequestLine root={root} />
        <PullRequestSummary members={summary.members} />
        {[...landed].map(([branch, count]) => (
          <LandingLine key={branch} root={root} branch={branch} count={count} />
        ))}
        <WholeStackLandingLine root={root} />
        <OrphanedStackPullRequestLine root={root} />
      </div>
    </div>
  )
}

/**
 * "Approvals count in #12, the pull request of the whole stack" while the pull request of the whole stack is open and
 * matches it (one that no longer does says so in `OrphanedStackPullRequestLine`), with what GitHub says of its review;
 * counted apart from the pull requests of the branches (`PullRequestSummary`)
 */
function WholeStackPullRequestLine({ root }: { root: string }) {
  const pullRequest = useStackPullRequest(root)
  const orphaned = useOrphanedStackPullRequest(root)
  if (pullRequest?.state !== "open" || orphaned !== null) {
    return null
  }
  const decision = pullRequest.reviewDecision === "approved" ? " · approved" : pullRequest.reviewDecision === "changesRequested" ? " · changes requested" : ""
  return <span data-testid="stack-island-stack-pull-request">{`${formatWholeStackApprovals(pullRequest.number)}${decision}`}</span>
}

/**
 * The pull request of the whole stack the header names, beside the actions (the header lines are inside its toggle):
 * "#12" opens it while it matches the stack, "Close Pull Request #12…" asks to close it once it no longer does
 */
function StackPullRequestButton({ root }: { root: string }) {
  const pullRequest = useStackPullRequest(root)
  const orphaned = useOrphanedStackPullRequest(root)
  if (pullRequest?.state !== "open") {
    return null
  }
  if (orphaned !== null) {
    return <ClosePullRequestButton root={root} number={pullRequest.number} orphaned={orphaned} variant="ghost" className="text-warning" />
  }
  return (
    <Tooltip>
      <TooltipTrigger
        render={<Button variant="ghost" size="xs" className="tabular-nums" data-testid="stack-island-open-pull-request" onClick={() => openPullRequest(pullRequest)} />}
      >
        <GitPullRequestIcon data-icon="inline-start" />
        {`#${pullRequest.number}`}
      </TooltipTrigger>
      <TooltipContent>{`Open Pull Request #${pullRequest.number}`}</TooltipContent>
    </Tooltip>
  )
}

/** "4 pull requests open · 1 approved · 1 changes requested" of the open pull requests of the stack's branches */
function PullRequestSummary({ members }: { members: readonly string[] }) {
  const pullRequests = useRepositoryPullRequestMap()
  const open = members.flatMap(name => (pullRequests[name]?.state === "open" ? [pullRequests[name]] : []))
  if (open.length === 0) {
    return null
  }
  const count = (decision: PullRequest["reviewDecision"]) => open.filter(it => it.reviewDecision === decision).length
  const parts = [`${open.length} ${open.length === 1 ? "pull request" : "pull requests"} open`]
  if (count("approved") > 0) {
    parts.push(`${count("approved")} approved`)
  }
  if (count("changesRequested") > 0) {
    parts.push(`${count("changesRequested")} changes requested`)
  }
  return <span data-testid="stack-island-pull-requests">{parts.join(" · ")}</span>
}

/**
 * "Safe Push of oauth lands 4 branches · ~23m left": a running robot lands a part of the stack, how long it takes; no
 * ring, the "4 landing" chip has it. The robot of the last branch of a straight chain lands the whole stack: its chip in
 * the header has the time (`IslandRobot`), the line only what it lands
 */
function LandingLine({ root, branch, count }: { root: string; branch: string; count: number }) {
  const robot = useBranchRobot(branch)
  const whole = useWholeStackRobot(root)
  if (robot === undefined) {
    return null
  }
  return <RunningLanding branch={branch} count={count} robot={robot} timed={whole?.kind !== "branch" || whole.name !== branch} />
}

function RunningLanding({ branch, count, robot, timed }: { branch: string; count: number; robot: PatronusRobot; timed: boolean }) {
  const progress = formatRobotProgress(useRobotTiming(robot, true))
  return (
    <span data-testid="stack-island-landing">
      {`${formatPushMode(robot.pushMode)} of ${branch} lands ${formatBranchCount(count)}`}
      {timed && progress.etaAlone !== null && ` · ${progress.etaAlone}`}
    </span>
  )
}

/**
 * "Safe Push of the whole stack lands 7 branches": the robot of the whole stack runs (on its stack branch), "Safe Push of
 * the whole stack is canceling" while it stops; its chip in the header has its ring, its time and its actions
 * (`IslandRobot`)
 */
function WholeStackLandingLine({ root }: { root: string }) {
  const robot = useStackRobot(root)
  const members = useStackBranch(root)?.members.length ?? 0
  if (robot === undefined || members === 0 || (robot.status !== "running" && robot.status !== "canceling")) {
    return null
  }
  const what = `${formatPushMode(robot.pushMode)} of the whole stack`
  return <span data-testid="stack-island-landing">{robot.status === "canceling" ? `${what} is canceling` : `${what} lands ${formatBranchCount(members)}`}</span>
}

/**
 * The robot that lands the whole stack while it runs (`useWholeStackRobot`: of its stack branch, else of the last
 * branch of its chain), as the Status cell of a row shows the robot of its branch: the ring, how long it runs and still
 * takes, the line under it, "Failing"; its details on hover with its actions (Restart, Cancel, Open in Patronus), a click
 * opens it in Patronus. In place of the "7 landing" count, whose ring it is (`IslandStateChips`); a collapsed island
 * shows it too.
 */
function IslandRobot({ root }: { root: string }) {
  const whole = useWholeStackRobot(root)
  if (whole === null) {
    return null
  }
  return (
    <div className="flex min-w-0 px-2" data-testid="stack-island-robot">
      {whole.kind === "stack" ? <StackRunningRobot root={root} robot={whole.robot} /> : <BranchRunningRobot name={whole.name} robot={whole.robot} />}
    </div>
  )
}

/**
 * Where the branches of the stack are on their way into master, by the nodes of their rows and a fix of the whole
 * stack (`useStackStates`), the strongest first in the colours of the nodes; a click shows the first branch in that
 * state. While the robot of the whole stack runs its chip says the landing (`IslandRobot`), no "7 landing" beside it
 */
function IslandStateChips({ root }: { root: string }) {
  const states = useStackStates(root, { withRoot: true })
  const whole = useWholeStackRobot(root)
  // the nodes keep the needs before while those of tips a sync moved are computed: the counts are of that answer
  const staleNeeds = useStaleNeeds()
  const chips = states === null ? [] : getStackStateChips(states.state).filter(chip => whole === null || chip.state !== "landing")
  if (states === null || chips.length === 0) {
    return null
  }
  return (
    <div className="hidden items-center gap-1 sm:flex" data-testid="stack-island-states" aria-busy={staleNeeds || undefined} data-landing-needs={staleNeeds ? "stale" : undefined}>
      {chips.map(chip => (
        <StateChip key={chip.state} chip={chip} branch={states.first[chip.state]} />
      ))}
    </div>
  )
}

/** The kinds whose count says nothing of what holds the branches: the hover adds the words of the first one */
function isWaitKind(kind: LandingNodeKind): boolean {
  return kind === "waiting" || kind === "cannotLand" || kind === "unavailable" || kind === "landsTogether"
}

/** "deploy: Awaiting review of Code Insight": what the first branch of a count waits for, in the words of its node */
function StateReason({ branch }: { branch: string }) {
  const node = useLandingNode(branch)
  return node === null ? null : <span className="whitespace-pre-line opacity-80" data-testid="state-chip-reason">{`${branch}: ${node.label}`}</span>
}

/** A count of the header: where its branches are, what moves them (the hover), the first of them on a click */
function StateChip({ chip, branch }: { chip: StackStateChip; branch: string | undefined }) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant="ghost"
            size="xs"
            className={cn("tabular-nums", textColorClassName(chip.color))}
            disabled={branch === undefined}
            data-state-chip={chip.state}
            onClick={() => {
              if (branch !== undefined) {
                requestReveal({ branchName: branch, commitIds: [] })
              }
            }}
          />
        }
      >
        {chip.ring && <RobotRing className="size-3" />}
        {chip.text}
      </TooltipTrigger>
      <TooltipContent className="flex-col items-start gap-0.5" description={chip.hint}>
        <span data-testid="state-chip-hint">{chip.hint}</span>
        {branch !== undefined && isWaitKind(chip.state) && <StateReason branch={branch} />}
        {branch !== undefined && <span>{`Show ${branch}`}</span>}
      </TooltipContent>
    </Tooltip>
  )
}

/**
 * "Safe Push deploy · lands 5 of 7 branches into master · side-fix and side-test stay: not on the main line": whose
 * Safe Push it is, what its one robot lands, and the side branches it doesn't land
 */
function describeStackSafePush(leaf: string, mainLine: readonly string[], members: readonly string[]): string {
  const rest = members.filter(name => !mainLine.includes(name))
  const count = rest.length === 0 ? formatBranchCount(mainLine.length) : `${mainLine.length} of ${formatBranchCount(members.length)}`
  const lands = `Safe Push ${leaf} · lands ${count} into ${getReadinessTarget()}`
  return rest.length === 0 ? lands : `${lands} · ${joinNames(rest)} ${rest.length === 1 ? "stays" : "stay"}: not on the main line`
}

/**
 * The Safe Push of the stack, the whole stack in one robot: of a stack that forks, the slot of its stack branch
 * (`WholeStackSlot`); of a straight chain, which has none, the slot of the last branch of its main line
 * (`mainLineOf`), whose one robot lands it all, its hover saying whose it is and what it lands. Its popover opens
 * at the header's slot (placement `stack-header`). Empty while a Safe Push runs in the stack, the landing line and the
 * chip of its robot saying it (`IslandRobot`), but the restart of the robot of the whole stack where it helps (row 1‴:
 * it took an older stack branch, or it will fail).
 */
function StackSafePushSlot({ root, summary }: { root: string; summary: IslandSummary }) {
  const forks = useBranchSync(state => isForkingRoot(state, root))
  const leaf = summary.mainLine.at(-1)
  const branch = useBranch(leaf ?? "")
  // the restart of the robot of the whole stack where it helps (row 1‴): the one step while a Safe Push runs in it
  const restarts = useStackNextStep(root)?.step.kind === "restart"
  if ((summary.rootHeld && !restarts) || leaf === undefined || branch === undefined) {
    // the Request Review… of the whole stack still opens here, from the "⋯"
    return (
      <GaplessAnchors>
        <WholeStackRequestReviewAnchor root={root} />
      </GaplessAnchors>
    )
  }
  if (forks) {
    return <WholeStackSlot root={root} leaf={leaf} />
  }
  const description = describeStackSafePush(leaf, summary.mainLine, summary.members)
  return <NextStepSlot branch={branch} stackHeader={{ description }} />
}

/**
 * The state the step of the whole stack waits in ("Awaiting review", "Changes requested" of its pull request, of the
 * last branch of a straight chain), which the slot of the header doesn't show, as a wait is no action; none while a
 * Safe Push runs in the stack (`held`), whose landing line says it
 */
function StackWaitStatus({ root, held }: { root: string; held: boolean }) {
  const wait = useStackStepWait(root)
  return held || wait === null ? null : (
    <div className="flex min-w-0 px-2" data-testid="stack-island-wait">
      <StepWaitStatus wait={wait} showKeys={false} />
    </div>
  )
}

/** The items of the "⋯" of the header, built when it opens: Patronus, GitHub and the robots answer after the first render */
/** The "⋯" of the header: an open menu follows every store it reads, the pull requests that load after the sync too */
function StackIslandMenu({ root, collapsed }: { root: string; collapsed: boolean }) {
  // the menu of the header as the stores are now, one object while they and its arguments stay, as `useBranchMenu`
  const memo = useSourceMemo<MenuItemGroups>()
  return <DropdownMenuItems groups={useMenuStores(() => memo([root, collapsed, ...menuSources()], () => getStackIslandMenuItems(root, collapsed)))} />
}

/** The "⋯" of the header: the actions of the whole stack in their groups (`getWholeStackMenu`), and the collapse */
function getStackIslandMenuItems(root: string, collapsed: boolean): MenuItemGroups {
  const collapse: MenuItem = collapsed
    ? { id: "expand-stack", label: "Expand Stack", icon: UnfoldVerticalIcon, onSelect: () => void toggleStackCollapsed(root, false) }
    : { id: "collapse-stack", label: "Collapse Stack", icon: FoldVerticalIcon, onSelect: () => void toggleStackCollapsed(root, true) }
  return [...getWholeStackMenu(root, { withPush: true, landInPieces: true }), [collapse]]
}
