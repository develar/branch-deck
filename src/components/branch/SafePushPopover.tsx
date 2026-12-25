import { useEffect, useRef, useState } from "react"
import type { ReactNode, RefObject } from "react"
import { cn } from "cn"
import {
  ArrowDownToLineIcon,
  CircleCheckIcon,
  ExternalLinkIcon,
  FileDiffIcon,
  FlaskConicalIcon,
  GitBranchIcon,
  GitMergeIcon,
  InfoIcon,
  Layers2Icon,
  SettingsIcon,
  RefreshCwIcon,
  ShieldCheckIcon,
  TriangleAlertIcon,
} from "lucide-react"
import { useShallow } from "zustand/react/shallow"
import { Button } from "@/components/ui/button"
import { Popover, PopoverContent } from "@/components/ui/popover"
import { Select, SelectContent, SelectGroup, SelectItem, SelectLabel, SelectTrigger, SelectValue } from "@/components/ui/select"
import { Spinner } from "@/components/ui/spinner"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { DroppedCommitList } from "@/components/branch/DroppedCommitList"
import { PriceLine } from "@/components/landing/PriceLine"
import { DropdownMenuItems } from "@/components/shared/DropdownMenuItems"
import { MenuItemButton } from "@/components/shared/MenuItemButton"
import { MoreActionsMenu } from "@/components/shared/MoreActionsMenu"
import { ReviewerPicker } from "@/components/shared/ReviewerPicker"
import { exitItems, retryLandFact } from "@/hooks/exits"
import { getSafePushRequestReviewItem } from "@/hooks/useBranchContextActions"
import type { EdgeRunners } from "@/hooks/useBranchNextStep"
import { edgeRunners, useBranchNextStep } from "@/hooks/useBranchNextStep"
import { moveCommits } from "@/hooks/useMoveCommits"
import { useReviewerSearch } from "@/hooks/useReviewerSearch"
import { useRowBusy } from "@/hooks/useRowOperation"
import type { SafePushRead } from "@/hooks/useSafePush"
import { EXIT_STARTS, pushAlone, requestSafePush, startPlanned, useSafePushRead } from "@/hooks/useSafePush"
import type { ShowReviewersState } from "@/hooks/useShowReviewers"
import { useShowReviewers } from "@/hooks/useShowReviewers"
import { restackBranch } from "@/hooks/useStackActions"
import { useStackIndependence } from "@/hooks/useStackIndependence"
import { useStackNextStep } from "@/hooks/useStackNextStep"
import { getWholeStackStartItems } from "@/hooks/useWholeStackActions"
import type { Exit, LandFact } from "@/lib/bindings"
import type {
  Commit,
  Confirmation,
  GitHubUser,
  LandingEdge,
  LandProfiles,
  PatronusReviewRequirement,
  Person,
  PullRequest,
  ReviewReadiness,
  StackCommit,
  Unchecked,
} from "@/lib/bindings"
import { isRulesUnknown } from "@/lib/branch-rules"
import { formatCommitCount } from "@/lib/commit"
import type { MenuItem } from "@/lib/menu"
import { FROM_MENU, stackItemId } from "@/lib/menu"
import { describeMerge, formatMergeLabel, mergeOf } from "@/lib/merge-pull-request"
import { formatPushMode, formatReviewerGroup, formatReviewerGroupFiles } from "@/lib/patronus"
import { openMergeRequest } from "@/lib/patronus-merge-request"
import type { StackAlone } from "@/lib/patronus-stack"
import { describeStackLanding } from "@/lib/patronus-stack"
import { sameJson } from "@/lib/record"
import { formatMoved } from "@/lib/remote-status"
import { toReviewGroups } from "@/lib/review-groups"
import { openBranchReviewWindow, openWholeStackReviewWindow } from "@/lib/review-window"
import { openSettings } from "@/lib/settings-window"
import { joinNames } from "@/lib/text"
import {
  describeStackBranchPush,
  describeWholeStackApprovalsForPiece,
  describeWholeStackLanding,
  formatReadinessSubject,
  formatWholeStackApprovals,
  stackRootOfReadinessKey,
} from "@/lib/whole-stack"
import { useRowPart } from "@/model/store"
import { formatReplacedRobot } from "@/presenters/actions"
import type { LandPrompt } from "@/presenters/land"
import type { RemoteDrop } from "@/presenters/land"
import { landingRefusalsOf } from "@/presenters/land"
import type { DetailPart, LandingRefused } from "@/presenters/landing"
import {
  describeEdge,
  describeEdgeEvidence,
  describeLandingRefusals,
  describeRefusalDetail,
  describeRegenerate,
  formatLandingFix,
  formatLandsAfter,
  formatShowSubject,
} from "@/presenters/landing"
import { describeTogetherPrice } from "@/presenters/landing-plan"
import { edgeActionItems, formatPerson, startStepHold } from "@/presenters/next-step"
import type { DroppedCommits } from "@/presenters/push-button"
import { describeKeptRobot, formatReason } from "@/presenters/reasons"
import { droppedBy } from "@/presenters/remote-commits"
import { describeMarkedLanding, describeShowCandidates, describeShowStart } from "@/presenters/shown"
import { getBranch, useBranchSync, wholeStackRootIn } from "@/stores/branch-sync"
import { useIndicatorClaim } from "@/stores/indicators"
import { peekBranchRules, usePullRequest, useShownReview, useStackPullRequest } from "@/stores/pull-requests"
import { useSelectedProjectPath } from "@/stores/repository"
import { revealSubject } from "@/stores/reveal-subject"
import type { SafePushAsk, SafePushMode, SafePushPlacement } from "@/stores/safe-push"
import { closeSafePushPopover, openSafePushPopover } from "@/stores/safe-push"
import { pinStackPath } from "@/stores/stack-view"

/** The Select value of the default checks of the target: no merge profile */
const DEFAULT_CHECKS = "\0default"

/**
 * The commits of the branch list that `commits` name, for a move: each in its branch, by its original hash. The popover
 * offers the move only while the list has every one of them
 */
function syncedCommits(commits: readonly StackCommit[]): Commit[] {
  return commits.flatMap(commit => {
    const branch = getBranch(commit.branch)
    const index = branch?.commitIndex[commit.id]
    const synced = index === undefined ? undefined : branch?.commits[index]
    return synced === undefined ? [] : [synced]
  })
}

/**
 * The popover of a start that has something to say before it starts (`presentLand` of the plan Rust answers, `prepare`:
 * S, and each of `Plan.confirmations`: a stack, a profile other than the default checks, a running Safe Push it cancels,
 * one of another subject that lands the same commits it runs beside, approvals Patronus judges only at the start, a push that dismisses approvals, a start without review, a branch its
 * build needs), at the slot it was asked from (`anchor`). Its title is what lands: "Lands
 * oauth with auth and login, which it is built on: 3 branches · 12 commits into master."; below it only what applies,
 * in sentences: why its build fails (the landing needs, with the fix; its start is Start Anyway), the pull request it comments on, the branches that stay, the profile (the branch's own named as the last
 * Safe Push's), the review as Patronus answered it, the running Safe Push it cancels, the ones of other subjects it runs
 * beside (a warning: the one that merges second rebases onto the first or fails), the second way to land a stacked
 * branch alone (the unstack, the move of what it needs; offered, never decided), and of the root of a stack or a branch
 * of one that forks the whole stack in one robot (`WholeStackOption`). The footer says what it waits for or
 * why it can't start, then Dry Run, Cancel and the start, which takes Enter once it can run. A start closes it: the
 * slot shows the push and the start.
 */
export function SafePushPopover({ ask, anchor }: { ask: SafePushAsk; anchor: RefObject<HTMLElement | null> }) {
  const { branchName, mode } = ask
  // the whole stack of a root (`stackReadinessKey`): its stack branch, its pull request
  const root = stackRootOfReadinessKey(branchName)
  const subject = formatReadinessSubject(branchName)
  const [chosenProfile, setChosenProfile] = useState<string | null | undefined>(ask.profileId)
  // a profile chosen while the approvals are missing: the explicit choice of a start without review, whose profile has
  // to skip the code-owner review (the review line says so), as "Safe Push Without Review…" asks it; "Default checks"
  // takes it back
  const [withoutReviewChosen, setWithoutReviewChosen] = useState(false)
  // Safe Push and Request Review…: the picker starts with the code owners of the changes, until the user changes it
  const show = ask.requestReview === true && mode === "rebaseAutosquash"
  const candidates = useShowReviewers(branchName, show)
  const [picked, setPicked] = useState<GitHubUser[] | null>(null)
  const reviewers = picked ?? usersOf(candidates)
  const logins = reviewers.map(user => user.login)
  const read = useSafePushRead(withoutReviewChosen ? { ...ask, bypassReview: true } : ask, chosenProfile, logins)
  const chooseProfile = (id: string | null) => {
    setChosenProfile(id)
    const missing = read?.review.kind === "loaded" && read.review.readiness.kind === "missing"
    setWithoutReviewChosen(ask.bypassReview !== true && id !== null && (missing || withoutReviewChosen))
  }
  const stacked = read !== null && read.ancestors.length > 0
  const independence = useStackIndependence(branchName, mode === "rebaseAutosquash" && stacked)
  // a branch of a stack: the whole stack lands in one Safe Push too, the second way its popover offers
  const wholeStackRoot = useBranchSync(state => (root === null ? wholeStackRootIn(state, branchName) : null))
  const wholeStackNext = useStackNextStep(wholeStackRoot ?? "")
  // a push into the target pushes the stack branch of the whole stack (`push-to-baseline` of its key)
  const wholeStackItem =
    wholeStackRoot === null
      ? undefined
      : getWholeStackStartItems(wholeStackRoot, wholeStackNext).find(item =>
          mode === "dryRun" ? item.id === stackItemId("dry-run") : item.id === stackItemId("safe-push") || item.id === stackItemId("push-to-baseline"),
        )
  const branchPullRequest = usePullRequest(branchName)
  const stackPullRequest = useStackPullRequest(root ?? "")
  const pullRequest = root === null ? branchPullRequest : stackPullRequest
  // the unstack and the move it offers run from here (its status line shows them); any operation on the branch holds the start
  const surface = `safe-push-popover:${branchName}`
  useIndicatorClaim(surface)
  const busy = useRowBusy(branchName)
  const startRef = useRef<HTMLButtonElement>(null)
  const fixRef = useRef<HTMLButtonElement>(null)
  const popupRef = useRef<HTMLDivElement>(null)
  // it closed for the row or the header of another subject ("Show meter"), which has the focus then
  const leavesRef = useRef(false)
  // the edges of its needs as the step of the row has them (`LandingEdge`): the headline of a refusal, and whether every
  // one waits for a running Safe Push (`afterLanding`), whose start beside it fails: Start Anyway goes into "⋯" then
  const needs = useRowPart(branchName, "landing", view => edgesOfStep(view?.step.kind), sameJson)

  // the stack graph shows what the start of a branch lands while the popover is open; the whole stack is all of it
  useEffect(() => {
    if (root !== null) {
      return
    }
    pinStackPath(branchName, true)
    return () => pinStackPath(branchName, false)
  }, [branchName, root])

  const decision = read?.prompt ?? { kind: "wait" as const, what: `Reading ${subject}…` }
  const canStart = (decision.kind === "start" || decision.kind === "confirm") && busy === null
  // the build of what it lands needs a branch outside it (the landing gate's blockers): the reason, the fix, and the start
  // anyway
  const landingRefusals = read?.plan == null ? [] : landingRefusalsOf(read.plan).map(reason => reason.refusal)
  const landingRefused = describeLandingRefusals(landingRefusals, subject)
  const refused = landingRefused !== null
  // Start Anyway of a start that waits for the landing of what it needs: in "⋯", as it fails beside that robot
  const waits = refused && needs.waits
  // a refused start focuses its fix, never Start Anyway: read when Base UI moves the focus in
  const refusedRef = useRef(refused)
  useEffect(() => {
    refusedRef.current = refused
  }, [refused])
  // a start enabled later (its facts loaded): Enter starts it, unless the user moved to a control of the popover; after
  // the frame in which Base UI moves the focus into the popup, which it does after the first effects
  const canStartRef = useRef(canStart)
  useEffect(() => {
    canStartRef.current = canStart
    if (!canStart) {
      return
    }
    const frame = requestAnimationFrame(() => {
      const active = document.activeElement
      const popup = popupRef.current
      if (popup !== null && (active === popup || active === document.body || active === null || !popup.contains(active))) {
        // a refused start offers its fix first, never Start Anyway
        const preferred = refused ? fixRef.current : startRef.current
        preferred?.focus()
      }
    })
    return () => cancelAnimationFrame(frame)
  }, [canStart, refused])

  const answered = independence.state.status === "loaded" ? independence.state.independence : null
  const neededCommits = answered?.kind === "needs" ? answered.parentCommits : []
  // the check reads HEAD, the branch list the last sync: a move takes what the list has, so it waits for every commit
  const neededInList = useBranchSync(state => neededCommits.every(commit => state.branches[commit.branch]?.commitIndex[commit.id] !== undefined))

  // a push of the copy into the target (Push to master): no robot, no Dry Run, no profile, no review
  const byPush = read?.byPush === true
  const target = read?.target ?? ""
  // a merge of the pull request on GitHub (Merge #7, Auto-Merge #7): its words, not a push's
  const merge = read?.plan == null ? null : mergeOf(read.plan.effects)
  const modeName = merge !== null ? formatMergeLabel(merge.number, merge.auto) : byPush ? `Push to ${target}` : formatPushMode(mode)

  const close = () => closeSafePushPopover(branchName)
  /** Closes it for the place of another subject, which takes the focus */
  const leave = () => {
    leavesRef.current = true
    close()
  }
  const start = () => {
    if (read?.plan == null || !canStart) {
      return
    }
    close()
    // the plan the popover showed, every confirmation of it accepted; Start Anyway with the overrides of the refusals it
    // showed, which lift those only
    void startPlanned(read.plan, landingRefused === null ? undefined : { allow: landingRefused.anyway, refusals: landingRefused.refusals, placement: ask.placement })
  }
  // nothing but the remote commits its push drops holds it: listed, with the start that replaces them, over the heads shown
  const replaces = useShownDrops(decision.kind === "refuse" ? decision.replaces : undefined)
  const replaceAndStart = () => {
    if (read?.plan == null || replaces === null) {
      return
    }
    close()
    void startPlanned(read.plan, { allow: landingRefused?.anyway ?? {}, refusals: landingRefused?.refusals ?? [], replaces, placement: ask.placement })
  }
  const dryRun = () => {
    close()
    void requestSafePush(branchName, { mode: "dryRun", via: "click", placement: ask.placement })
  }
  /** The unstack, with its sync: the popover reads the branch alone then, with its review; no start */
  const unstack = () => void restackBranch(branchName, null, { surface })
  /** The move of the needed commits into the branch, then the check again */
  const moveHere = (commits: readonly StackCommit[]) =>
    void moveCommits(syncedCommits(commits), branchName, { surface }).then(moved => {
      if (moved) {
        independence.recheck()
      }
    })

  const landing =
    read === null
      ? null
      : describeStackLanding({
          branchName,
          mode,
          target,
          ancestors: read.ancestors,
          commitCount: read.commitCount,
          children: read.children,
          independence: answered?.kind === "needs" && !neededInList ? { ...answered, movable: false } : answered,
          byPush,
        })
  const commits = read?.commitCount ?? 0
  const wholeStack = read?.wholeStack ?? null
  const title =
    (wholeStack === null ? null : `${describeWholeStackLanding(wholeStack.members, commits, target, mode, wholeStack.landed, byPush)}.`) ??
    landing?.lands ??
    (mode === "dryRun"
      ? `Checks ${branchName} on ${target} without pushing into it: ${formatCommitCount(commits)}.`
      : `${byPush ? "Pushes" : "Lands"} ${branchName} into ${target}: ${formatCommitCount(commits)}.`)
  const merges =
    merge === null ? null : `${describeMerge(subject, read?.plan?.lands.length ?? 1, merge.number, merge.target, merge.method, merge.auto)}: ${formatCommitCount(commits)}.`

  return (
    <Popover open onOpenChange={open => !open && close()}>
      <PopoverContent
        ref={popupRef}
        anchor={anchor}
        align="end"
        collisionPadding={16}
        className="w-[28rem] max-w-[calc(100vw-2rem)] gap-3 p-3"
        // read when Base UI moves the focus in, which may be after the facts loaded; a refused start focuses its fix
        initialFocus={() => (refusedRef.current ? (fixRef.current ?? popupRef.current) : canStartRef.current ? startRef.current : popupRef.current)}
        finalFocus={() => !leavesRef.current}
        aria-label={merge !== null ? `${modeName} of ${subject}` : byPush ? `Push of ${subject} into ${target}` : `${modeName} of ${subject}`}
        data-testid="safe-push-popover"
        data-mode={mode}
        data-decision={decision.kind}
        onKeyDown={event => {
          // Enter on the popup itself (not on a control) starts, as the focused start does; never Start Anyway
          if (event.key === "Enter" && event.target === popupRef.current && landingRefused === null) {
            event.preventDefault()
            start()
          }
        }}
      >
        {/* not the popup's name: that is "Safe Push of auth"; the title is what it lands (pushes) */}
        <h2 className="text-sm font-medium" data-testid="safe-push-lands">
          {merges ?? title}
        </h2>
        {landingRefused !== null && (
          <LandingNeedsLine
            refused={landingRefused}
            edge={needs.edge}
            waits={waits}
            subject={branchName}
            disabled={busy !== null}
            surface={surface}
            fixRef={fixRef}
            onLeave={leave}
          />
        )}
        {show && candidates !== null && (
          <ShowReviewersField branchName={branchName} target={target} candidates={candidates} reviewers={reviewers} onChange={setPicked} disabled={busy !== null} author={null} />
        )}
        {read !== null &&
          (byPush ? (
            <PushLines read={read} />
          ) : (
            <Lines read={read} landing={landing} pullRequest={pullRequest} onProfile={chooseProfile} show={show} withDefault={withoutReviewChosen} />
          ))}
        {byPush && landing?.children != null && <Line testId="safe-push-children">{landing.children}</Line>}
        {mode === "rebaseAutosquash" && !show && !byPush && root === null && <MarkedLine branchName={branchName} />}
        {landing?.alone != null && read !== null && <AloneOption alone={landing.alone} disabled={busy !== null} onUnstack={unstack} onMove={moveHere} />}
        {/* a review after landing reviews one branch: no whole stack beside it */}
        {wholeStackItem !== undefined && wholeStackRoot !== null && !show && <WholeStackOption root={wholeStackRoot} item={wholeStackItem} mode={mode} onSelect={close} />}
        {mode === "rebaseAutosquash" && !show && !byPush && root === null && ask.bypassReview !== true && (
          <ShowOption ask={ask} said={decision.kind === "wait" ? decision.what : decision.kind === "refuse" ? decision.reason : null} />
        )}
        {independence.state.status === "loading" && (
          <p className="flex items-center gap-2 text-muted-foreground" data-testid="safe-push-alone-checking">
            <Spinner className="size-4" />
            {`Checking whether ${branchName} builds alone…`}
          </p>
        )}
        {replaces?.map(drop => (
          <DroppedCommitList key={drop.key} dropped={drop.dropped} reviewOf={formatReadinessSubject(drop.key)} />
        ))}
        <div className="flex flex-wrap items-center justify-end gap-2 pt-1">
          <Status read={read} busy={busy} placement={ask.placement} onPiece={close} onLeave={leave} />
          {mode === "rebaseAutosquash" && !byPush && !show && <DryRunButton blocker={read?.dryRunBlocker ?? null} onClick={dryRun} />}
          <Button size="xs" variant="ghost" onClick={close}>
            Cancel
          </Button>
          {replaces !== null ? (
            <Button size="xs" variant="destructive" disabled={busy !== null} focusableWhenDisabled onClick={replaceAndStart} data-testid="safe-push-replace">
              <ShieldCheckIcon data-icon="inline-start" />
              {landingRefused === null ? `Replace and ${modeName}` : "Replace and Start Anyway"}
            </Button>
          ) : waits ? (
            <MoreActionsMenu
              name={`the ${modeName} of ${subject}`}
              // the items as they are now, never a snapshot of the open: the start is enabled once its plan loaded
              menu={
                <DropdownMenuItems
                  groups={[
                    [
                      {
                        id: "start-anyway",
                        label: "Start Anyway",
                        icon: ShieldCheckIcon,
                        disabled: !canStart,
                        description: `Starts beside the Safe Push of ${needs.edge?.needed ?? "what it needs"}, which fails without this start`,
                        onSelect: start,
                      },
                    ],
                  ]}
                />
              }
            />
          ) : (
            <Button
              ref={startRef}
              size="xs"
              variant={landingRefused !== null ? "outline" : "default"}
              disabled={!canStart}
              focusableWhenDisabled
              onClick={start}
              data-testid="safe-push-start"
            >
              {mode === "dryRun" ? (
                <FlaskConicalIcon data-icon="inline-start" />
              ) : byPush ? (
                <GitMergeIcon data-icon="inline-start" />
              ) : (
                <ShieldCheckIcon data-icon="inline-start" />
              )}
              {landingRefused !== null ? "Start Anyway" : read?.withoutReview === true ? "Safe Push Without Review" : show ? "Safe Push and Request Review" : modeName}
            </Button>
          )}
        </div>
      </PopoverContent>
    </Popover>
  )
}

/** A remote branch whose commits the push of a start drops, as the popover shows it: its commits and its head */
interface ShownDrop extends RemoteDrop {
  readonly remoteTip: string
  readonly dropped: DroppedCommits
}

/** The remote branches of `drops` with their commits as the branch list has them; null while one of them is not there, or without `drops` */
function useShownDrops(drops: readonly RemoteDrop[] | undefined): readonly ShownDrop[] | null {
  const statuses = useBranchSync(
    useShallow(state =>
      (drops ?? []).map(({ key }) => {
        const root = stackRootOfReadinessKey(key)
        return (root === null ? state.branches[key]?.remoteStatus : state.stackBranches[root]?.remoteStatus) ?? null
      }),
    ),
  )
  const shown = (drops ?? []).flatMap((drop, index): ShownDrop[] => {
    const status = statuses[index]
    const dropped = droppedBy(status)
    // the plan counted other commits than the list has: a moment, until both are of one table
    return status?.remoteTip == null || dropped === null || status.commitsBehind !== drop.commits ? [] : [{ ...drop, remoteTip: status.remoteTip, dropped }]
  })
  return shown.length === 0 || shown.length !== drops?.length ? null : shown
}

/** The first edge of the needs of a step (its own, or those another subject lands) and whether every one waits (`afterLanding`); none of another step */
function edgesOfStep(kind: { readonly kind: string; readonly edges?: readonly LandingEdge[] } | undefined): { readonly edge: LandingEdge | null; readonly waits: boolean } {
  const edges = kind?.kind === "afterLanding" || kind?.kind === "needsBranch" || kind?.kind === "landsWith" ? (kind.edges ?? []) : []
  return { edge: edges[0] ?? null, waits: kind?.kind === "afterLanding" }
}

/**
 * Why the build of what the start lands fails: a headline of one line, the first edge of the needs ("Uses 5 names of
 * acp-load-replay in acp_load_replay.rs", "Lands after acp-load-replay" while it waits), then a short detail of one or
 * two lines: the commits by their short hash and the use by file name and line, their whole words in the hover
 * (`describeRefusalDetail`), the fix only where no button runs it, of a wait where the branch it needs lands; then the actions of the edge as buttons, one
 * builder of Rust for every surface (`LandingEdge.actions`: "Land Together", "Show codec", "Restart codec", "Group
 * 1a2b3c4d into flow", "Show Whole Stack"), the first focused; Start Anyway stays below, in "⋯" of a wait
 */
function LandingNeedsLine({
  refused,
  edge,
  waits,
  subject,
  disabled,
  surface,
  fixRef,
  onLeave,
}: {
  refused: LandingRefused
  edge: LandingEdge | null
  waits: boolean
  subject: string
  disabled: boolean
  surface: string
  fixRef: RefObject<HTMLButtonElement | null>
  onLeave: () => void
}) {
  const runners: EdgeRunners = {
    ...edgeRunners(subject, surface),
    showSubject: shown => {
      onLeave()
      revealSubject(shown)
    },
  }
  const headline = edge === null ? null : waits ? formatLandsAfter(edge.needed, false) : describeEdgeEvidence(edge)
  const items = waits ? [] : edge === null ? gateFixItems(refused, surface) : edgeActionItems(edge, refused.refusals, refused.reason, runners)
  // the price of Land Together, as the plan of Landing words it: nobody lands two pieces in one robot blind
  const proposal = useBranchSync(state => (edge === null ? null : (state.landingPlan?.proposals.find(it => it.from === edge.from && it.onto === edge.needed) ?? null)))
  const together = !waits && edge?.actions?.some(action => action.kind === "landTogether") === true
  // short: commits by their hash, the file by its name, the whole of each in its hover; the fix only where no button runs it
  const detail = waits && edge !== null ? describeEdge(edge) : <DetailText parts={describeRefusalDetail(refused.refusals, items.length > 0)} />
  return (
    <div className="flex flex-col gap-1.5" data-testid="safe-push-landing-needs" data-waits={waits ? "true" : undefined}>
      {headline !== null && (
        <Line tone={waits ? "info" : "warning"} testId="safe-push-landing-headline" oneLine>
          {headline}
        </Line>
      )}
      <Line tone={headline === null ? "warning" : "muted"} testId="safe-push-landing-detail">
        {detail}
      </Line>
      {items.length > 0 && (
        <div className="flex flex-wrap gap-1.5">
          {items.map((item, index) => {
            const Icon = item.icon
            return (
              <Button
                key={`${item.id}:${item.label}`}
                ref={index === 0 ? fixRef : undefined}
                size="xs"
                variant="outline"
                disabled={disabled || item.disabled === true}
                onClick={() => item.onSelect(FROM_MENU)}
                data-testid={index === 0 ? "safe-push-landing-fix" : "safe-push-landing-action"}
              >
                {Icon !== undefined && <Icon data-icon="inline-start" />}
                {item.label}
              </Button>
            )
          })}
        </div>
      )}
      {together && proposal !== null && <PriceLine risks={describeTogetherPrice(proposal.price, proposal.forks)} lead="Land Together:" testId="safe-push-together-price" />}
    </div>
  )
}

/** The short detail of a refusal: each shortened piece with its whole in the hover */
function DetailText({ parts }: { parts: readonly DetailPart[] }) {
  return parts.map((part, index) =>
    part.title === undefined ? (
      <span key={index}>{part.text}</span>
    ) : (
      <span key={index} title={part.title} className="underline decoration-dotted underline-offset-2">
        {part.text}
      </span>
    ),
  )
}

/**
 * The fix of a refusal of no edge of the step (the gate of a start the step doesn't name, the whole stack): the restack
 * the gate names ("Stack lane-run on stills-codec"), which leaves the popover open to read the start again
 */
function gateFixItems(refused: LandingRefused, surface: string): MenuItem[] {
  const fix = refused.fix
  const label = formatLandingFix(fix)
  if (fix?.kind !== "restack" || label === null) {
    return []
  }
  return [{ id: "landing-fix", label, icon: Layers2Icon, onSelect: () => void restackBranch(fix.branch, fix.onto, { surface }) }]
}

/**
 * A line of the popover: muted by default, `warning` or `info` with its icon; its text wraps anywhere (a long path, a
 * branch name), never past the popover; `oneLine` cuts it to one line, its whole text in the hover
 */
function Line({
  tone = "muted",
  testId,
  oneLine = false,
  children,
}: {
  tone?: "muted" | "plain" | "warning" | "info" | "success"
  testId?: string
  oneLine?: boolean
  children: ReactNode
}) {
  const icon =
    tone === "warning" ? (
      <TriangleAlertIcon className="mt-0.5 size-4 shrink-0" />
    ) : tone === "info" ? (
      <InfoIcon className="mt-0.5 size-4 shrink-0 text-info" />
    ) : tone === "success" ? (
      <CircleCheckIcon className="mt-0.5 size-4 shrink-0 text-success" />
    ) : null
  return (
    <p className={cn("flex items-start gap-1.5", tone === "warning" ? "text-warning" : tone === "plain" ? "text-foreground" : "text-muted-foreground")} data-testid={testId}>
      {icon}
      <span className={cn("min-w-0 [overflow-wrap:anywhere]", oneLine && "truncate")} title={oneLine && typeof children === "string" ? children : undefined}>
        {children}
      </span>
    </p>
  )
}

/**
 * What applies of the start below its title: the pull requests it retargets out of a virtual branch first (D11), the
 * pull request it comments on or starts beside through the API (a profile), the branches that stay, the profile, the
 * review, the running Safe Push it cancels, a push that dismisses approvals or rules that can't be read
 */
function Lines({
  read,
  landing,
  pullRequest,
  onProfile,
  show,
  withDefault = false,
}: {
  read: SafePushRead
  landing: ReturnType<typeof describeStackLanding> | null
  pullRequest: PullRequest | undefined
  onProfile: (id: string | null) => void
  /** A Safe Push and Request Review…: its review follows the landing */
  show: boolean
  /** A start without review the profile chosen in the popover made: "Default checks" takes it back */
  withDefault?: boolean
}) {
  const { fromPullRequest, profiles, plan } = read
  const branchProfile = profiles?.offered.find(profile => profile.id === profiles.default) ?? null
  // what the start would ask to accept is moot while the step refuses it: the popover says the refusal alone
  const confirmations = read.stepRefuses ? [] : (plan?.confirmations ?? [])
  // the push dismisses approvals of the pull request: the ones Patronus counts refuse the start, others it confirms
  const dismisses = confirmations.find(confirmation => confirmation.kind === "dismissesApprovals") ?? plan?.blockers.find(reason => reason.code === "dismissesApprovals")
  const rulesUnknown = confirmations.find(confirmation => confirmation.kind === "rulesUnknown")
  const rules = rulesUnknown === undefined ? null : peekBranchRules(read.target)
  // a start through the API beside the open pull request (a profile): no comment there, and none of its approvals count
  const beside = plan?.confirmations.find(confirmation => confirmation.kind === "besidePullRequest")
  return (
    <>
      {(read.plan?.effects ?? []).map(effect =>
        effect.kind === "retarget" ? (
          <Line key={effect.number} testId="safe-push-retarget">
            {`Retargets #${effect.number} of ${effect.branch} from ${effect.from} to ${effect.to} first: every pull request of a virtual branch goes into ${effect.to}.`}
          </Line>
        ) : null,
      )}
      {fromPullRequest !== null && (
        <Line testId="safe-push-from-pull-request">
          {`Comments ${fromPullRequest.command} on #${fromPullRequest.number}: Patronus reports there${read.mode === "dryRun" ? "" : " and closes it once merged"}.`}
          {branchProfile !== null && ` The last ${formatPushMode(read.mode)} ran with ${branchProfile.name}: choose it to start through the API.`}
        </Line>
      )}
      {beside?.kind === "besidePullRequest" && (
        <Line testId="safe-push-beside-pull-request">
          {`Starts through the API with the profile, not from #${beside.number}: #${beside.number} gets no comment, and Branch Deck closes it once merged.`}
        </Line>
      )}
      {beside?.kind === "besidePullRequest" && beside.approvalsDontCount && !read.stepRefuses && (
        <Line tone="warning" testId="safe-push-beside-approvals">
          {`Patronus counts none of the approvals of #${beside.number} for a start through the API: unless the profile skips the code-owner review, the Safe Push fails at once.`}
        </Line>
      )}
      {/* only while its approvals matter: next to "No code-owner review needed" it would say what doesn't hold */}
      {read.mode === "rebaseAutosquash" &&
        fromPullRequest !== null &&
        read.wholeStack !== null &&
        read.review.kind === "loaded" &&
        read.review.readiness.kind !== "notRequired" && <Line testId="safe-push-whole-stack-approvals">{`${formatWholeStackApprovals(fromPullRequest.number)}.`}</Line>}
      {read.wholeStack !== null && read.plan?.effects.some(effect => effect.kind === "push") === true && (
        <Line testId="safe-push-stack-branch">{describeStackBranchPush(read.wholeStack.stackBranch, read.wholeStack.members, read.wholeStack.onRemote)}</Line>
      )}
      {read.moved.length > 0 && <Line testId="safe-push-moved">{`${formatMoved(read.moved)}: the push takes them off the remote branch, nothing is lost.`}</Line>}
      {read.wholeStackPullRequest !== null && (
        <Line tone="info" testId="safe-push-whole-stack-pull-request">
          {`${describeWholeStackApprovalsForPiece(read.wholeStackPullRequest.root, read.wholeStackPullRequest.number, read.branchName)}.`}
        </Line>
      )}
      {landing?.children != null && <Line testId="safe-push-children">{landing.children}</Line>}
      {/* beside an open pull request too: the default checks comment on it, a profile starts through the API */}
      {profiles !== null && (profiles.offered.length > 0 || read.withoutReview) && <ProfileField read={read} profiles={profiles} onChange={onProfile} withDefault={withDefault} />}
      {/* the approvals of the pull request a start through the API doesn't count: the warning above says it */}
      {!(beside?.kind === "besidePullRequest" && beside.approvalsDontCount && read.review.kind === "loaded" && read.review.readiness.kind === "approved") && (
        <ReviewLine read={read} pullRequest={pullRequest} show={show} />
      )}
      {read.replaces !== null && !read.stepRefuses && (
        <Line tone="warning" testId="safe-push-replaces">
          {formatReplacedRobot(read.mode, read.subject, read.replaces)}
        </Line>
      )}
      <KeptRobotLines confirmations={confirmations} subject={read.subject} />
      {dismisses !== undefined && (
        <Line tone="warning" testId="safe-push-dismisses">
          {`The push dismisses the approvals of #${dismisses.number}: the rules of the repository dismiss stale reviews when new commits are pushed.`}
        </Line>
      )}
      {rulesUnknown?.kind === "rulesUnknown" && rules !== null && isRulesUnknown(rules) && (
        <Line tone="warning" testId="safe-push-rules-unknown">
          {`Cannot check whether the push keeps the approvals of #${rulesUnknown.number}: ${rules.reason}. Patronus counts them when the robot starts.`}
        </Line>
      )}
      <RegenerateLines confirmations={confirmations} />
    </>
  )
}

/**
 * The running Safe Pushes of other subjects that land the same commits (`Confirmation::KeepsRobotRunning`), a line each:
 * the start runs beside each and keeps it running, the one that merges second rebases onto the first or fails
 */
function KeptRobotLines({ confirmations, subject }: { confirmations: readonly Confirmation[]; subject: string }) {
  return confirmations.map(confirmation =>
    confirmation.kind === "keepsRobotRunning" ? (
      <Line key={formatReason(confirmation.reason)} tone="warning" testId="safe-push-keeps">
        {describeKeptRobot(confirmation.reason, subject)}
      </Line>
    ) : null,
  )
}

/**
 * The generated files the words merged that the copy it lands holds (`Confirmation::Regenerate`), a line each copy: the
 * build of the robot may fail, or the file be stale; Start Anyway lands it as it is
 */
function RegenerateLines({ confirmations }: { confirmations: readonly Confirmation[] }) {
  return confirmations.map(confirmation =>
    confirmation.kind === "regenerate" ? (
      <Line key={confirmation.subject.kind === "branch" ? confirmation.subject.name : confirmation.subject.root} tone="warning" testId="safe-push-regenerate">
        {describeRegenerate(confirmation.files, null)}
      </Line>
    ) : null,
  )
}

/** Why CI did not pass on the commit a push into the target lands, a sentence */
function formatUnchecked(why: Unchecked, subject: string): string {
  switch (why.kind) {
    case "noPullRequest":
      return `${subject} has no open pull request: no CI ran on the commit it lands.`
    case "unlisted":
      return "GitHub doesn't list the pull requests: whether CI passed on the commit it lands is not known."
    case "otherHead":
      return `#${why.number} shows another commit: its CI did not run on the one this push lands.`
    case "failing":
      return `The checks of #${why.number} fail.`
    case "running":
      return `The checks of #${why.number} still run.`
  }
}

/** A confirmation of a push into the target as its line says it; null for a confirmation of a robot */
function pushLineOf(confirmation: Confirmation, subject: string): { readonly testId: string; readonly text: string } | null {
  switch (confirmation.kind) {
    case "unchecked":
      return { testId: "safe-push-checks", text: formatUnchecked(confirmation.why, subject) }
    case "changesRequested":
      return {
        testId: "safe-push-checks",
        text: confirmation.by.length === 0 ? `Changes are requested on #${confirmation.number}.` : `${joinNames(confirmation.by)} requested changes on #${confirmation.number}.`,
      }
    case "routeRule":
      return { testId: "safe-push-route", text: `${formatReason(confirmation.reason)}.` }
    case "checksNotRequired":
      return { testId: "safe-push-checks", text: `Checks of #${confirmation.number} its base doesn't require fail or still run: GitHub merges it all the same.` }
    case "squashOnly":
      return {
        testId: "safe-push-route",
        text: `The repository allows only squash merges: the commit GitHub writes pairs with none of ${subject}, so the update after it may stop on a conflict.`,
      }
    default:
      return null
  }
}

/**
 * What a push of the copy into the target asks before it pushes (Push to master): what CI did not pass on the commit
 * it lands and the changes requested on its pull request (`checks`), what the gate of the route asks (`route`: a rule
 * of the target the user may bypass, the status checks it lands without, a refusal of the server before), each a line;
 * then that it runs no CI of its own. The stack branch of a whole stack is what it pushes
 */
function PushLines({ read }: { read: SafePushRead }) {
  const lines = (read.plan?.confirmations ?? []).flatMap(confirmation => {
    const line = pushLineOf(confirmation, read.subject)
    return line === null ? [] : [line]
  })
  return (
    <>
      {read.wholeStack !== null && <Line testId="safe-push-stack-branch">{`Pushes its stack branch ${read.wholeStack.stackBranch}.`}</Line>}
      {lines.map(line => (
        <Line key={line.text} tone="warning" testId={line.testId}>
          {line.text}
        </Line>
      ))}
      <RegenerateLines confirmations={read.plan?.confirmations ?? []} />
      {lines.some(line => line.testId === "safe-push-checks") && read.plan !== null && mergeOf(read.plan.effects) === null && (
        <Line testId="safe-push-no-ci">{`A push into ${read.target} runs no CI: it lands the commit as it is.`}</Line>
      )}
    </>
  )
}

/**
 * The merge profile: "Default checks" and the profiles the mode allows, the branch's own named as the last Safe Push's,
 * the description Patronus gives; for a start without review the groups by what Patronus says of them (skips the review,
 * unknown, emergency) and no default checks (but `withDefault`: the profile chosen in the popover made it one), the
 * emergency one told in red
 */
function ProfileField({ read, profiles, onChange, withDefault }: { read: SafePushRead; profiles: LandProfiles; onChange: (id: string | null) => void; withDefault: boolean }) {
  const selected = read.profile
  const bypass = read.withoutReview
  const groups = bypass
    ? [
        { label: null, items: withDefault ? [{ id: DEFAULT_CHECKS, name: "Default checks" }] : [] },
        { label: "Skip the code-owner review", items: profiles.offered.filter(it => it.skipsReview === true) },
        { label: profiles.offered.some(it => it.skipsReview === true) ? "Other profiles" : "Profiles", items: profiles.offered.filter(it => it.skipsReview === null) },
        { label: "Emergency", items: profiles.emergency },
      ]
        .map(group => ({ label: group.label, items: group.items.map(it => ({ value: it.id, label: it.name })) }))
        .filter(group => group.items.length > 0)
    : [{ label: null, items: [{ value: DEFAULT_CHECKS, label: "Default checks" }, ...profiles.offered.map(it => ({ value: it.id, label: it.name }))] }]
  const items = groups.flatMap(group => group.items)
  const isEmergency = selected !== null && bypass && profiles.emergency.some(it => it.id === selected.id)
  const value = selected?.id ?? (bypass ? null : DEFAULT_CHECKS)
  return (
    <div className="flex flex-col gap-1.5" data-testid="safe-push-profile-field">
      <label className="flex items-center gap-3">
        <span className="text-muted-foreground">Profile</span>
        <Select items={items} value={value} onValueChange={next => onChange(next === DEFAULT_CHECKS ? null : next)}>
          <SelectTrigger size="sm" className="w-64" data-testid="safe-push-profile">
            <SelectValue placeholder="Choose a profile" />
          </SelectTrigger>
          <SelectContent alignItemWithTrigger={false}>
            {groups.map(group =>
              group.label === null ? (
                group.items.map(item => (
                  <SelectItem key={item.value} value={item.value}>
                    {item.label}
                  </SelectItem>
                ))
              ) : (
                <SelectGroup key={group.label}>
                  <SelectLabel>{group.label}</SelectLabel>
                  {group.items.map(item => (
                    <SelectItem key={item.value} value={item.value}>
                      {item.label}
                    </SelectItem>
                  ))}
                </SelectGroup>
              ),
            )}
          </SelectContent>
        </Select>
      </label>
      {selected !== null && selected.id === profiles.default && (
        <Line testId="safe-push-profile-source">{`The profile of the last ${formatPushMode(read.mode)} of ${read.subject}.`}</Line>
      )}
      {selected?.description != null && <Line testId="safe-push-profile-description">{selected.description}</Line>}
      {selected !== null &&
        (isEmergency ? (
          <p className="flex items-start gap-1.5 text-destructive" data-testid="safe-push-profile-note" data-kind="emergency">
            <TriangleAlertIcon className="mt-0.5 size-4 shrink-0" />
            {`${selected.name} skips all checks of the Safe Push, not only the code-owner review: Patronus pushes into the target without testing it.`}
          </p>
        ) : (
          bypass && (
            <Line testId="safe-push-profile-note">
              {selected.skipsReview === true
                ? `${selected.name} skips the code-owner review: the last Safe Push of the branch ran with it.`
                : `Patronus tells only when the robot starts whether ${selected.name} skips the code-owner review: if it doesn't, the Safe Push fails at once.`}
            </Line>
          )
        ))}
    </div>
  )
}

/** "Approved by Priya Shah for Code Insight; by Alice for Editor Platform." */
function formatApproved(groups: readonly { name: string; approvedBy: Person[] }[]): string {
  const parts = groups.map(group => (group.approvedBy.length === 0 ? `for ${group.name}` : `by ${joinNames(group.approvedBy.map(formatPerson))} for ${group.name}`))
  return `Approved ${parts.join("; ")}.`
}

/** "Patronus doesn't tell yet whose approvals count: Branch Deck can't check review-agent's approval." */
function formatUnknown(readiness: Extract<ReviewReadiness, { kind: "unknown" | "unavailable" }>, pullRequest: PullRequest | undefined): string {
  if (readiness.kind === "unavailable") {
    return `Patronus didn't answer the review check (${readiness.message}): the robot checks the approvals when it starts.`
  }
  const approvers = pullRequest?.reviewers.filter(reviewer => reviewer.state === "approved").map(reviewer => reviewer.login) ?? []
  if (approvers.length === 0) {
    return "Patronus doesn't tell yet whose approvals count: the robot checks them when it starts."
  }
  const names = joinNames(approvers)
  return `Patronus doesn't tell yet whose approvals count: Branch Deck can't check ${approvers.length === 1 ? `${names}'s approval` : `the approvals of ${names}`}.`
}

/**
 * The code-owner review of a Safe Push in one line, as Patronus answered it for the branch as it is: approved (whose
 * approvals count), not needed, judged only at the start, missing but skipped by the profile; on Space, the approvals the
 * merge request needs. Nothing for a dry run, nor while it loads (the footer says so)
 */
function ReviewLine({ read, pullRequest, show }: { read: SafePushRead; pullRequest: PullRequest | undefined; show: boolean }) {
  const { review, profile } = read
  switch (review.kind) {
    case "none":
      return null
    case "unlisted":
      return <Line testId="safe-push-review">GitHub doesn't list the pull requests of the repository: Patronus checks the approvals when the robot starts.</Line>
    case "space": {
      if (!review.required) {
        return null
      }
      const requirement = read.readiness?.requirement ?? null
      const mergeRequest = requirement?.mergeRequest ?? null
      const groups = requirement?.groups.filter(group => group.approved !== true) ?? []
      return (
        <div className="flex flex-col gap-1.5">
          <Line tone="warning" testId="safe-push-review">
            {`Needs review by the code owners: a Safe Push fails without these approvals${mergeRequest === null ? "." : `, which count in ${mergeRequest.reviewKey}.`}`}
            {/* say which system: the approvals count in the GitHub pull request, which can't be opened without its repository */}
            {mergeRequest === null && " They count in the GitHub pull request of the branch, and its GitHub repository is unknown."}
          </Line>
          {groups.length > 0 && (
            <ul className="flex flex-col gap-0.5 pl-5.5 text-foreground" data-testid="safe-push-review-groups">
              {groups.map(group => {
                const files = formatReviewerGroupFiles(group)
                return <li key={group.name}>{files === null ? formatReviewerGroup(group) : `${formatReviewerGroup(group)} · ${files}`}</li>
              })}
            </ul>
          )}
          <div className="flex flex-wrap gap-2">
            {mergeRequest === null ? (
              <Button
                variant="outline"
                size="xs"
                onClick={() => openSettings({ page: "landing", scope: "repository", focus: "githubRepository" })}
                data-testid="safe-push-set-github"
              >
                <SettingsIcon data-icon="inline-start" />
                Set GitHub Repository…
              </Button>
            ) : (
              <Button variant="outline" size="xs" onClick={() => openMergeRequest(mergeRequest.url)}>
                <ExternalLinkIcon data-icon="inline-start" />
                {`Open ${mergeRequest.reviewKey}`}
              </Button>
            )}
            {requirement !== null && <ReviewChanges branchName={read.branchName} requirement={requirement} />}
          </div>
        </div>
      )
    }
    case "loaded": {
      const { readiness } = review
      switch (readiness.kind) {
        case "notRequired":
          return (
            <Line tone="success" testId="safe-push-review">
              {/* beside the reviewers of a review after landing: what the landing needs, not the review */}
              {show ? "No code-owner approval needed before landing." : "No code-owner review needed."}
            </Line>
          )
        case "approved":
          return (
            <Line tone="success" testId="safe-push-review">
              {formatApproved(readiness.groups)}
            </Line>
          )
        case "unknown":
        case "unavailable":
          // a confirmation of the start ("the robot checks the approvals when it starts"), moot while the step refuses it
          if (read.stepRefuses) {
            return null
          }
          return (
            <Line tone="info" testId="safe-push-review">
              {formatUnknown(readiness, pullRequest)}
            </Line>
          )
        case "missing":
          return (
            <div className="flex flex-col gap-1.5">
              <Line tone="warning" testId="safe-push-review">
                {`Starts without the approvals of ${joinNames(readiness.groups.map(group => group.name))}: ${profile === null ? "the profile you choose has to skip" : profile.skipsReview === true ? `${profile.name} skips` : `${profile.name} has to skip`} the code-owner review.`}
              </Line>
              {read.readiness?.requirement != null && <ReviewChanges branchName={read.branchName} requirement={read.readiness.requirement} />}
            </div>
          )
      }
    }
  }
}

/**
 * "Review Changes": the branch in its review window with everything Patronus checks, the reviewer groups as filters; the
 * whole stack in the review window of its stack branch
 */
function ReviewChanges({ branchName, requirement }: { branchName: string; requirement: PatronusReviewRequirement }) {
  const root = stackRootOfReadinessKey(branchName)
  return (
    <Button
      variant="outline"
      size="xs"
      className="w-fit"
      data-testid="safe-push-review-changes"
      onClick={() =>
        void (root === null
          ? openBranchReviewWindow(branchName, { range: "all", groups: toReviewGroups(requirement) })
          : openWholeStackReviewWindow(root, { groups: toReviewGroups(requirement) }))
      }
    >
      <FileDiffIcon data-icon="inline-start" />
      Review Changes
    </Button>
  )
}

/**
 * Dry Run of the popover of a Safe Push: disabled while the step holds a Dry Run back too (`dryRunBlocker`: the answer of
 * Patronus, which runs it; never the approvals or the pull requests), its hover saying why, as the menus do
 */
function DryRunButton({ blocker, onClick }: { blocker: string | null; onClick: () => void }) {
  const button = (
    <Button size="xs" variant="ghost" onClick={onClick} disabled={blocker !== null} focusableWhenDisabled data-testid="safe-push-dry-run">
      <FlaskConicalIcon data-icon="inline-start" />
      Dry Run
    </Button>
  )
  return blocker === null ? (
    button
  ) : (
    <Tooltip>
      <TooltipTrigger render={button} />
      <TooltipContent>{blocker}</TooltipContent>
    </Tooltip>
  )
}

/**
 * What the start waits for, why it can't start (the push alone, the help of the step after a read failed, where they
 * help), or nothing: a line of its own above the buttons
 */
function Status({
  read,
  busy,
  placement,
  onPiece,
  onLeave,
}: {
  read: SafePushRead | null
  busy: string | null
  placement: SafePushPlacement
  onPiece: () => void
  onLeave: () => void
}) {
  const decision = read?.prompt ?? null
  // an operation on the branch: the unstack or the move started here ("Unstacking auth…"), or one started before
  // each state on a line of its own above the buttons, which stay in one row
  if (busy !== null) {
    return (
      <p className="flex basis-full items-center gap-2 text-muted-foreground" data-testid="safe-push-status" aria-busy>
        <Spinner className="size-4" />
        {`${busy}…`}
      </p>
    )
  }
  if (decision === null || decision.kind === "wait") {
    return (
      <p className="flex basis-full items-start gap-2 text-muted-foreground" data-testid="safe-push-status" data-kind="wait">
        <Spinner className="mt-0.5 size-4 shrink-0" />
        {decision?.what ?? "Reading the branch…"}
      </p>
    )
  }
  if (decision.kind === "refuse" || decision.kind === "choose") {
    return (
      <div className="flex min-w-0 basis-full flex-col gap-1.5">
        <p
          className={cn("flex items-start gap-1.5", decision.kind === "refuse" ? "text-warning" : "text-muted-foreground")}
          data-testid="safe-push-status"
          data-kind={decision.kind}
        >
          {decision.kind === "refuse" && <TriangleAlertIcon className="mt-0.5 size-4 shrink-0" />}
          {decision.reason}
        </p>
        {decision.kind === "refuse" && read !== null && <Exits decision={decision} read={read} onLeave={onLeave} />}
        {/* the way out of the read that failed, as the slot of the row offers it: the popover follows its answer */}
        {decision.kind === "refuse" && read?.stepHelp != null && <MenuItemButton item={read.stepHelp} variant="outline" className="w-fit" data-testid="safe-push-step-help" />}
        {decision.kind === "refuse" && read?.wholeStack?.piece != null && (
          <LandInPieces piece={read.wholeStack.piece} mode={read.mode} pushInto={read.byPush ? read.target : null} placement={placement} onSelect={onPiece} onLeave={onLeave} />
        )}
      </div>
    )
  }
  return null
}

/** The users the picker starts with: the code owners Rust chose (`get_show_reviewers`), none while they are read */
function usersOf(candidates: ShowReviewersState | null): GitHubUser[] {
  return candidates?.kind === "loaded" ? candidates.value.reviewers.map(login => ({ login, name: null })) : NO_USERS
}

const NO_USERS: GitHubUser[] = []

/**
 * The reviewers of a Safe Push and Request Review…: what it opens, the chosen ones as chips (the code owners of the
 * changes first, one available member of each owner group), the search of the users of the repository for more, and
 * whom the code owners give or why none; the start asks nobody without one (`noReviewer` of its plan)
 */
function ShowReviewersField({
  branchName,
  target,
  candidates,
  reviewers,
  onChange,
  disabled,
  author,
}: {
  branchName: string
  target: string
  candidates: ShowReviewersState
  reviewers: GitHubUser[]
  onChange: (reviewers: GitHubUser[]) => void
  disabled: boolean
  author: string | null
}) {
  const search = useReviewerSearch(useSelectedProjectPath() ?? "")
  const note = describeShowCandidates(candidates)
  return (
    <div className="flex flex-col gap-1.5" data-testid="safe-push-show">
      <Line testId="safe-push-show-start">{describeShowStart(branchName, target)}</Line>
      <ReviewerPicker
        testIdPrefix="safe-push-show"
        reviewers={reviewers}
        setReviewers={onChange}
        search={search}
        viewerLogin={author}
        disabled={disabled || candidates.kind === "loading"}
        placeholder="Add a reviewer by login or name"
      />
      {candidates.kind === "loading" ? (
        <p className="flex items-center gap-2 text-muted-foreground" data-testid="safe-push-show-candidates" data-kind="loading">
          <Spinner className="size-4" />
          Reading the code owners of the changes…
        </p>
      ) : (
        note !== null && (
          <Line tone={candidates.kind === "failed" ? "warning" : "muted"} testId="safe-push-show-candidates">
            {note}
          </Line>
        )
      )}
    </div>
  )
}

/**
 * What the Safe Push of a branch marked for a review after landing (its draft) does of it: "#12 opens once it merges,
 * asking alice."; none of a branch without a draft
 */
function MarkedLine({ branchName }: { branchName: string }) {
  const review = useShownReview(branchName)
  if (review?.pullRequest.isDraft !== true) {
    return null
  }
  return <Line testId="safe-push-marked">{describeMarkedLanding(review)}</Line>
}

/**
 * "Review after landing: Safe Push and Request Review…" in the popover of a Safe Push of a branch: the same start with a
 * review after landing, its reviewers picked in the popover it opens at the same slot; disabled, it says why under it,
 * as the menus do (the item of the branch menu, `getSafePushRequestReviewItem`), unless the status of the start beside
 * the buttons says the same (`said`: the wait of the step, a refusal), once
 */
function ShowOption({ ask, said }: { ask: SafePushAsk; said: string | null }) {
  const { branchName } = ask
  const actions = useRowPart(branchName, "actions")
  const step = useBranchNextStep(branchName)
  const branch = useBranchSync(state => state.branches[branchName])
  if (branch === undefined) {
    return null
  }
  const item = getSafePushRequestReviewItem(branch, step ?? undefined, actions)
  if (item === null) {
    return null
  }
  const disabled = item.disabled === true
  return (
    <div className="flex flex-col gap-1.5" data-testid="safe-push-show-option">
      <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-muted-foreground">
        Review after landing:
        <Button
          variant="outline"
          size="xs"
          className="w-fit"
          disabled={disabled}
          focusableWhenDisabled
          data-testid="safe-push-show-option-start"
          onClick={() => openSafePushPopover({ ...ask, requestReview: true })}
        >
          <ShieldCheckIcon data-icon="inline-start" />
          {item.label}
        </Button>
      </p>
      {disabled && item.description !== undefined && item.description !== said && <Line testId="safe-push-show-option-reason">{item.description}</Line>}
    </div>
  )
}

/**
 * "Land the whole stack: Safe Push Whole Stack": in the popover of a branch of a stack, the start of its whole stack
 * (`getWholeStackStartItems`, the item of the menus), which opens its own popover (at the header of its island, else at
 * the root's row); its hover what it lands. Disabled, it says why under it, as the menus do.
 */
function WholeStackOption({ root, item, mode, onSelect }: { root: string; item: MenuItem; mode: SafePushMode; onSelect: () => void }) {
  const disabled = item.disabled === true
  const button = (
    <Button
      variant="outline"
      size="xs"
      className="w-fit"
      disabled={disabled}
      focusableWhenDisabled
      data-testid="safe-push-whole-stack"
      onClick={() => {
        onSelect()
        item.onSelect(FROM_MENU)
      }}
    >
      {mode === "dryRun" ? <FlaskConicalIcon data-icon="inline-start" /> : <ShieldCheckIcon data-icon="inline-start" />}
      {item.label}
    </Button>
  )
  return (
    <div className="flex flex-col gap-1.5" data-testid="safe-push-whole-stack-option" data-whole-stack={root}>
      <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-muted-foreground">
        {mode === "dryRun" ? "Check the whole stack:" : "Land the whole stack:"}
        {disabled || item.description === undefined ? (
          button
        ) : (
          <Tooltip>
            <TooltipTrigger render={button} />
            <TooltipContent>{item.description}</TooltipContent>
          </Tooltip>
        )}
      </p>
      {disabled && item.description !== undefined && <Line testId="safe-push-whole-stack-reason">{item.description}</Line>}
    </div>
  )
}

/**
 * "Land it in pieces": the whole stack can't land while the sync didn't build its stack branch, the Safe Push of the
 * last branch of its main line can (`WholeStackRead.piece`), its popover at the same slot; while that start is refused
 * too (it needs its own pull request first), the way to its row, which says why
 */
function LandInPieces({
  piece,
  mode,
  pushInto,
  placement,
  onSelect,
  onLeave,
}: {
  piece: string
  mode: SafePushMode
  /** The target a push of the copy lands the piece in (Push to master); null: a robot lands it */
  pushInto: string | null
  placement: SafePushPlacement
  onSelect: () => void
  onLeave: () => void
}) {
  const step = useBranchNextStep(piece)
  if (step !== null && startStepHold(step, mode, false).refuses !== null) {
    const subject = { kind: "branch", name: piece } as const
    return (
      <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-muted-foreground" data-testid="safe-push-pieces">
        Land it in pieces:
        <Button
          variant="outline"
          size="xs"
          className="w-fit"
          onClick={() => {
            onLeave()
            revealSubject(subject)
          }}
        >
          <GitBranchIcon data-icon="inline-start" />
          {formatShowSubject(subject)}
        </Button>
      </p>
    )
  }
  return (
    <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-muted-foreground" data-testid="safe-push-pieces">
      Land it in pieces:
      <Button
        variant="outline"
        size="xs"
        className="w-fit"
        onClick={() => {
          onSelect()
          void requestSafePush(piece, { mode, via: "click", placement })
        }}
      >
        {pushInto === null ? <ShieldCheckIcon data-icon="inline-start" /> : <GitMergeIcon data-icon="inline-start" />}
        {pushInto === null ? `${formatPushMode(mode)} ${piece}` : `Push ${piece} to ${pushInto}`}
      </Button>
    </p>
  )
}

/** The ways out of a refusal: Retry of a read that failed, the push alone, and what Rust names (`Exit`), one button each */
function Exits({ decision, read, onLeave }: { decision: Extract<LandPrompt, { kind: "refuse" }>; read: SafePushRead; onLeave: () => void }) {
  const [retrying, setRetrying] = useState(false)
  const { retries } = decision
  // the popover has the pieces, the remote commits and the approvals on lines of their own
  const own = new Set<Exit["kind"]>(["pushAlone", "showReview", ...(read.wholeStack?.piece != null ? (["landInPieces"] as const) : [])])
  const items = decision.exits.flatMap(exit => {
    // a page of the browser opens beside the popover; anything else takes the user elsewhere in the app
    const stays = exit.kind === "openRobot" || exit.kind === "openPullRequest"
    return own.has(exit.kind) ? [] : exitItems([exit], read.branchName, EXIT_STARTS).map(item => ({ item, stays }))
  })
  if (retries === undefined && decision.exits.every(exit => exit.kind !== "pushAlone") && items.length === 0) {
    return null
  }
  const retry = async (fact: LandFact) => {
    setRetrying(true)
    await retryLandFact(fact, read.branchName)
    setRetrying(false)
  }
  return (
    <div className="flex flex-wrap gap-1.5" data-testid="safe-push-exits">
      {retries !== undefined && (
        <Button variant="outline" size="xs" disabled={retrying} onClick={() => void retry(retries)} data-testid="safe-push-retry">
          {retrying ? <Spinner data-icon="inline-start" /> : <RefreshCwIcon data-icon="inline-start" />}
          Retry
        </Button>
      )}
      {decision.exits.some(exit => exit.kind === "pushAlone") && <PushAlone branchName={read.branchName} />}
      {items.map(({ item, stays }) => (
        <MenuItemButton
          key={item.id}
          variant="outline"
          item={{
            ...item,
            onSelect: context => {
              if (!stays) {
                onLeave()
              }
              item.onSelect(context)
            },
          }}
        />
      ))}
    </div>
  )
}

/** The push alone, where it is the step before the start (it dismisses the approvals Patronus counts): ask for the review again after it */
function PushAlone({ branchName }: { branchName: string }) {
  const [pushing, setPushing] = useState(false)
  const push = async () => {
    setPushing(true)
    await pushAlone(branchName)
    setPushing(false)
  }
  return (
    <Button variant="outline" size="xs" className="w-fit" disabled={pushing} onClick={() => void push()} data-testid="safe-push-push-only">
      {pushing ? <Spinner data-icon="inline-start" /> : null}
      Push Branch
    </Button>
  )
}

/** The second way: the branch alone, its reason muted (a use of a name of the stack in `warning`), its action after it */
function AloneOption({ alone, disabled, onUnstack, onMove }: { alone: StackAlone; disabled: boolean; onUnstack: () => void; onMove: (commits: readonly StackCommit[]) => void }) {
  const warning = alone.kind === "unstack" && alone.warning
  return (
    <div className="flex flex-col gap-1.5" data-testid="safe-push-alone" data-action={alone.kind} data-warning={warning || undefined}>
      <Line tone={warning ? "warning" : "muted"}>{alone.text}</Line>
      {alone.kind === "unstack" ? (
        // names, not a compiler, found the use: the unstack stays an offer, a link
        <Button variant={warning ? "link" : "outline"} size="xs" className={warning ? "h-auto w-fit px-0" : "w-fit"} disabled={disabled} onClick={onUnstack}>
          {!warning && <Layers2Icon data-icon="inline-start" />}
          {`Unstack from ${alone.parent}`}
        </Button>
      ) : (
        <Button variant="outline" size="xs" className="w-fit" disabled={disabled} onClick={() => onMove(alone.commits)}>
          <ArrowDownToLineIcon data-icon="inline-start" />
          {alone.label}
        </Button>
      )}
    </div>
  )
}
