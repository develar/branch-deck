import { lazy, Suspense, useEffect, useState } from "react"
import type { KeyboardEvent, ReactNode } from "react"
import { cn } from "cn"
import { ChevronRightIcon, FileDiffIcon, GitBranchIcon, PackageCheckIcon, UserPlusIcon, XIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Card } from "@/components/ui/card"
import { Kbd } from "@/components/ui/kbd"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { PatronusChip } from "@/components/branch/PatronusChip"
import { PullRequestChip } from "@/components/branch/PullRequestChip"
import { CommitSubject, CommitSubjectLine } from "@/components/commit/CommitSubject"
import { CopyButton } from "@/components/shared/CopyButton"
import { RelativeTime } from "@/components/shared/RelativeTime"
import { useShownLook } from "@/hooks/useTheme"
import { useWindowFocus } from "@/hooks/useWindowFocus"
import type { LandedBranch, LandedCommit } from "@/lib/bindings"
import { formatShortHash } from "@/lib/hash"
import { landedBranchName, landedCommitter, landedCountLabel, sharedCommitter } from "@/lib/landed"
import { dismissLanded } from "@/lib/landed-run"
import { hasKeyModifier } from "@/lib/preview-keys"
import { openCommitIdsReview } from "@/lib/review-window"
import { getViewEpoch, useRowPart } from "@/model/store"
import { presentAction } from "@/presenters/actions"
import { useBranchFilter } from "@/stores/branch-filter"
import { useBaselineStatus } from "@/stores/branch-sync"
import { openInline, useActiveInlineForRow } from "@/stores/inline-row-action"
import { markLandedSeen, useLandedIsland } from "@/stores/landed"
import { useSelectedProjectPath } from "@/stores/repository"

const InlineMarkShownReview = lazy(() => import("@/components/branch/InlineMarkShownReview").then(it => ({ default: it.InlineMarkShownReview })))

/**
 * What landed in the baseline with an update (here or elsewhere): a toast passes, the news stays until the user has seen
 * it, through the next sync at least 10 s later (the session decides it), or dismissed it; Activity keeps it. A row per
 * branch with the count, the robot or pull request that merged it and the committer (once in the header when every
 * branch has the same one); it expands to the commits, each with the baseline commit that carries it. In the classic
 * look an island above the branches; in the IDE look a collapsible tree group pinned at the top of the branch tree under
 * `BranchFilterBar`, its rows those the filter matches (a structural swap, docs/design/ui-theme.md "Looks").
 */
export function LandedCard() {
  const report = useLandedIsland()
  const repositoryPath = useSelectedProjectPath()
  const status = useBaselineStatus()
  const tree = useShownLook() === "ide"
  const filterText = useBranchFilter().text.trim().toLowerCase()
  const [groupOpen, setGroupOpen] = useState(true)
  const landedAt = report.length === 0 ? 0 : Math.max(...report.map(branch => branch.landedAt))
  // the user sees the island while the window has focus: the session hides it at a sync after that
  useEffect(() => {
    if (repositoryPath !== undefined && landedAt !== 0) {
      markLandedSeen(repositoryPath, landedAt, getViewEpoch(repositoryPath))
    }
  }, [repositoryPath, landedAt])
  useWindowFocus(() => {
    if (repositoryPath !== undefined && landedAt !== 0) {
      markLandedSeen(repositoryPath, landedAt, getViewEpoch(repositoryPath))
    }
  })
  if (report.length === 0 || repositoryPath === undefined) {
    return null
  }
  if (!tree) {
    return <LandedIsland report={report} landedAt={landedAt} upstream={upstreamOf(status)} onDismiss={() => void dismissLanded(repositoryPath)} />
  }

  const visibleRows = filterText === "" ? report : report.filter(branch => landedBranchName(branch).toLowerCase().includes(filterText))
  if (visibleRows.length === 0) {
    return null
  }

  const upstream = upstreamOf(status)
  const committer = sharedCommitter(visibleRows)
  const dismiss = () => void dismissLanded(repositoryPath)
  const isOpen = groupOpen || filterText !== ""
  return (
    <div className="border-b border-divider px-1.5 py-1" data-testid="landed-card">
      <div className="group flex min-h-(--bd-row-h) items-center justify-between gap-2 rounded-(--bd-section-head-radius) bg-info/6 px-1.5 py-(--bd-cell-y) transition-colors hover:bg-info/10">
        <button
          type="button"
          className="flex min-w-0 flex-1 cursor-pointer items-center justify-start gap-1.5 text-left outline-none focus-visible:bd-focus"
          aria-expanded={isOpen}
          data-testid="landed-header"
          onClick={() => setGroupOpen(open => !open)}
        >
          <ChevronRightIcon className={cn("size-3.5 shrink-0 text-muted-foreground", isOpen && "rotate-90")} />
          <PackageCheckIcon className="size-3.5 shrink-0 text-info" />
          <h2 className="truncate text-[13px] font-semibold text-foreground">{`Landed in ${upstream}`}</h2>
          <span className="truncate text-xs text-muted-foreground tabular-nums">
            {`${visibleRows.length} · ${committer === undefined ? "" : `by ${committer} · `}`}
            <RelativeTime time={landedAt * 1000} />
          </span>
        </button>
        <Tooltip>
          <TooltipTrigger
            render={
              <Button
                size="icon-xs"
                variant="ghost"
                className="size-(--bd-row-control-h) text-muted-foreground opacity-(--bd-idle-icon-opacity) group-hover:opacity-100 focus-visible:opacity-100"
                aria-label="Dismiss"
                data-testid="landed-dismiss"
                onClick={dismiss}
              />
            }
          >
            <XIcon />
          </TooltipTrigger>
          <TooltipContent description={false}>Dismiss</TooltipContent>
        </Tooltip>
      </div>
      {isOpen && (
        <ul className="mt-0.5 flex flex-col">
          {visibleRows.map(branch => (
            <LandedBranchRow key={branch.name ?? ""} branch={branch} showCommitter={committer === undefined} onReview={index => void reviewLanded(branch, index)} />
          ))}
        </ul>
      )}
    </div>
  )
}

/** The branch the report landed in: the upstream of the update, else the baseline */
function upstreamOf(status: ReturnType<typeof useBaselineStatus>): string {
  return status?.update?.upstream ?? status?.baselineBranch ?? "the baseline"
}

/** The island of the classic look above the branches: the header, then a row per branch between dividers */
function LandedIsland({ report, landedAt, upstream, onDismiss }: { report: readonly LandedBranch[]; landedAt: number; upstream: string; onDismiss: () => void }) {
  const committer = sharedCommitter(report)
  return (
    <Card className="animate-in gap-0 divide-y divide-border py-0 duration-300 fade-in-0 slide-in-from-top-2" data-testid="landed-card">
      <div className="flex items-center justify-between gap-3 px-4 py-2.5 sm:px-6">
        <div className="flex min-w-0 items-center gap-2" data-testid="landed-header">
          <PackageCheckIcon className="size-4 shrink-0 text-info" />
          <h2 className="truncate text-sm font-semibold text-foreground">{`Landed in ${upstream}`}</h2>
          <span className="shrink-0 text-xs text-muted-foreground">
            {`· ${committer === undefined ? "" : `by ${committer} · `}`}
            <RelativeTime time={landedAt * 1000} />
          </span>
        </div>
        <Tooltip>
          <TooltipTrigger render={<Button size="icon-xs" variant="ghost" aria-label="Dismiss" data-testid="landed-dismiss" onClick={onDismiss} />}>
            <XIcon />
          </TooltipTrigger>
          <TooltipContent description={false}>Dismiss</TooltipContent>
        </Tooltip>
      </div>
      <ul className="divide-y divide-border">
        {report.map(branch => (
          <LandedBranchRow key={branch.name ?? ""} branch={branch} showCommitter={committer === undefined} onReview={index => void reviewLanded(branch, index)} />
        ))}
      </ul>
    </Card>
  )
}

export interface LandedBranchRowProps {
  branch: LandedBranch
  showCommitter: boolean
  /** In a list (Activity): the paddings of a list there, not of the island */
  compact?: boolean
  /** What the row shows of the branch's pull request and robot: the chips of the main window's stores by default */
  renderLinks?: (name: string) => ReactNode
  /**
   * Review Changes of the branch (D on its row) and of a commit of it (`index`, D on its row): the island, whose commits
   * are reachable; none in Activity
   */
  onReview?: (index: number) => void
}

/**
 * The review of what landed of `branch` as a list of commits named by the branch, at its commit `index`: each commit as
 * the baseline has it, else (squashed upstream) as it was here
 */
function reviewLanded(branch: LandedBranch, index: number): Promise<boolean> {
  const ids = branch.commits.map(commit => commit.upstream?.id ?? commit.id)
  return openCommitIdsReview(ids, landedBranchName(branch), index)
}

/** D on a row of the island reviews it, as on every row with changes */
function reviewKey(onReview: (() => void) | undefined): ((event: KeyboardEvent) => void) | undefined {
  return onReview === undefined
    ? undefined
    : event => {
        if (event.code === "KeyD" && !hasKeyModifier(event)) {
          event.preventDefault()
          onReview()
        }
      }
}

/** A branch of a landed report: the count, the review chips and the committer; it expands to the commits */
export function LandedBranchRow({ branch, showCommitter, compact = false, renderLinks = renderChips, onReview }: LandedBranchRowProps) {
  const [expanded, setExpanded] = useState(false)
  // a row of an island in the classic look, a tree row of IntelliJ in the IDE look
  const tree = useShownLook() === "ide"
  const committer = showCommitter ? landedCommitter(branch) : undefined
  const links = branch.name !== null && <div className={cn("flex shrink-0 items-center", tree ? "gap-1" : "gap-2")}>{renderLinks(branch.name)}</div>
  const actions = (
    <>
      {onReview !== undefined && <ReviewChangesButton label={`Review Changes of ${landedBranchName(branch)}`} testId="landed-branch-review" onClick={() => onReview(0)} />}
      {/* the island's rows only: Activity keeps what landed before */}
      {onReview !== undefined && branch.name !== null && <MarkShownReviewButton name={branch.name} />}
      {committer !== undefined && <span className={cn("hidden shrink-0 text-xs text-muted-foreground sm:inline", tree && "pl-1")}>{`by ${committer}`}</span>}
    </>
  )
  return (
    <li data-testid="landed-branch" data-branch-name={branch.name ?? undefined}>
      <div
        className={
          tree
            ? cn(
                "group flex min-h-(--bd-row-h) items-center gap-1.5 rounded-(--bd-section-head-radius) transition-colors hover:bg-action-hover",
                compact ? "px-2 py-(--bd-cell-y)" : "py-(--bd-cell-y) pr-1.5 pl-6",
                expanded && "bg-muted/40",
              )
            : cn("flex items-center gap-3", compact ? "px-3 py-2" : "px-4 py-2.5 sm:px-6")
        }
      >
        <button
          type="button"
          className={cn(
            "flex min-w-0 flex-1 cursor-pointer items-center text-left outline-none focus-visible:bd-focus",
            tree ? "justify-start gap-1.5 rounded-[4px]" : "gap-2 rounded-lg",
          )}
          aria-expanded={expanded}
          onClick={() => setExpanded(!expanded)}
          onKeyDown={reviewKey(onReview === undefined ? undefined : () => onReview(0))}
        >
          <ChevronRightIcon
            className={cn("shrink-0 text-muted-foreground transition-transform", tree ? "size-3.5 duration-150" : "size-4 duration-200", expanded && "rotate-90")}
          />
          {tree && <GitBranchIcon className="size-3.5 shrink-0 text-muted-foreground" />}
          <span className={cn("truncate font-medium", tree && "text-[13px]", branch.name === null && "text-muted-foreground")}>{landedBranchName(branch)}</span>
          <span className={cn("shrink-0 text-muted-foreground", tree && "text-xs tabular-nums")} data-testid="landed-count">
            {landedCountLabel(branch)}
          </span>
        </button>
        {tree ? (
          <div className="ml-auto flex shrink-0 items-center gap-1">
            {links}
            {actions}
          </div>
        ) : (
          <>
            {links}
            {actions}
          </>
        )}
      </div>
      {onReview !== undefined && branch.name !== null && <LandedInlineForm name={branch.name} />}
      {expanded && (
        <ul
          className={cn(
            "flex flex-col",
            tree ? cn("gap-0.5 py-1", compact ? "pr-2 pl-7" : "pr-2 pl-11") : cn("gap-1 bg-muted/50 py-2", compact ? "pr-3 pl-9" : "pr-4 pl-12 sm:pr-6"),
          )}
          data-testid="landed-commits"
        >
          {branch.commits.map((commit, index) => (
            <LandedCommitRow key={commit.id} commit={commit} compact={compact} onReview={onReview === undefined ? undefined : () => onReview(index)} />
          ))}
        </ul>
      )}
    </li>
  )
}

/** The actions Rust offers a branch that landed and left the table (`landed:<name>`) */
function landedActionsKey(name: string): string {
  return `landed:${name}`
}

/**
 * Request Review After Landing… of a branch that landed and left the table, as Rust offers it (`landed:<name>`): the
 * review after landing opened now on what landed, its reviewers picked under the row; disabled with why, its hover the
 * words of the blocker (no Patronus or GitHub, its review there already, nothing tells what landed it)
 */
function MarkShownReviewButton({ name }: { name: string }) {
  const actions = useRowPart(landedActionsKey(name), "actions")
  const item = presentAction(actions, "mark-shown-review", { onSelect: () => openInline("mark-shown-review", name) }, { subject: name, operations: {}, named: {} })
  if (item === null) {
    return null
  }
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            size="icon-xs"
            variant="ghost"
            className={ROW_ICON_ACTION}
            aria-label={`${item.label} of ${name}`}
            data-testid="landed-branch-mark-review"
            disabled={item.disabled === true}
            focusableWhenDisabled
            onClick={() => openInline("mark-shown-review", name)}
          />
        }
      >
        <UserPlusIcon />
      </TooltipTrigger>
      <TooltipContent description={false}>{item.description ?? item.label}</TooltipContent>
    </Tooltip>
  )
}

/** An icon action of a landed row, in the height of the controls of a row; quiet until the row is hovered in the IDE look */
const ROW_ICON_ACTION =
  "size-(--bd-row-control-h) shrink-0 text-muted-foreground opacity-(--bd-idle-icon-opacity) transition-opacity group-focus-within:opacity-100 group-hover:opacity-100"

/** The form under the row of a branch of the island: Request Review After Landing… of it */
function LandedInlineForm({ name }: { name: string }) {
  const active = useActiveInlineForRow(name)
  return active?.type === "mark-shown-review" ? (
    <div className="px-4 pb-3 sm:px-6">
      <Suspense fallback={null}>
        <InlineMarkShownReview key={`mark-shown-review:${name}`} branchName={name} actionsKey={landedActionsKey(name)} />
      </Suspense>
    </div>
  ) : null
}

/** The chips of the branch's pull request and robot, from the stores of the main window */
function renderChips(name: string): ReactNode {
  return (
    <>
      <PullRequestChip branchName={name} />
      <PatronusChip branchName={name} />
    </>
  )
}

/** The review of a branch or a commit of the island, a button of its row */
function ReviewChangesButton({ label, testId, onClick }: { label: string; testId: string; onClick: () => void }) {
  return (
    <Tooltip>
      <TooltipTrigger render={<Button size="icon-xs" variant="ghost" className={ROW_ICON_ACTION} aria-label={label} data-testid={testId} onClick={onClick} />}>
        <FileDiffIcon />
      </TooltipTrigger>
      <TooltipContent className="flex items-center gap-1.5" description="Shortcut: D">
        Review Changes
        <Kbd>D</Kbd>
      </TooltipContent>
    </Tooltip>
  )
}

function LandedCommitRow({ commit, compact, onReview }: { commit: LandedCommit; compact: boolean; onReview: (() => void) | undefined }) {
  const upstream = commit.upstream
  return (
    <li
      className="group flex items-center gap-3 rounded-md text-xs outline-none focus-visible:bd-focus"
      data-testid="landed-commit"
      tabIndex={onReview === undefined ? undefined : 0}
      onKeyDown={reviewKey(onReview)}
    >
      {/* a popover list has one line per commit */}
      <span className={cn("min-w-0 flex-1", compact && "flex")}>{compact ? <CommitSubjectLine subject={commit.subject} /> : <CommitSubject subject={commit.subject} />}</span>
      {upstream === null ? (
        <span className="shrink-0 text-muted-foreground">squashed upstream</span>
      ) : (
        <span className="flex shrink-0 items-center gap-2 text-muted-foreground">
          <span className="font-mono" data-testid="landed-upstream-hash">
            {formatShortHash(upstream.id)}
          </span>
          <CopyButton text={() => upstream.id} tooltip="Copy the baseline commit" />
          <span className="hidden sm:inline">
            {`${upstream.committer} · `}
            <RelativeTime time={upstream.time * 1000} />
          </span>
        </span>
      )}
      {onReview !== undefined && <ReviewChangesButton label={`Review Changes of ${formatShortHash(upstream?.id ?? commit.id)}`} testId="landed-commit-review" onClick={onReview} />}
    </li>
  )
}
