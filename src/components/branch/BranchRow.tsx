import { lazy, memo, Suspense, useEffect } from "react"
import type { DragEvent, MouseEvent } from "react"
import { cn } from "cn"
import { TriangleAlertIcon, XIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { ActiveBranchExpanded } from "@/components/branch/ActiveBranchExpanded"
import { BranchActions } from "@/components/branch/BranchActions"
import { ColumnTrack } from "@/components/branch/BranchColumns"
import { StackOnDropChip } from "@/components/branch/BranchDropZones"
import { BranchNameCell } from "@/components/branch/BranchNameCell"
import { BranchRowElement } from "@/components/branch/BranchRowElement"
import { BranchRowStatus } from "@/components/branch/BranchRowStatus"
import { LandedChip } from "@/components/branch/LandedChip"
import { LandingSpanLabel } from "@/components/branch/LandingSpanLabel"
import { PullRequestChip } from "@/components/branch/PullRequestChip"
import { PassedParentLabel } from "@/components/branch/StackBaseLabel"
import { StackChip } from "@/components/branch/StackChip"
import { LaneCell, LaneGutter } from "@/components/branch/StackLanes"
import { BranchFixupBadge } from "@/components/commit/SquashFixupsButton"
import { InlineRowProgressBar } from "@/components/shared/InlineForm"
import { acceptanceOf, beginCommitDrag, dropTargetState, getBranchDropFacts, useCommitDropTarget } from "@/hooks/useCommitDrag"
import { moveCommits } from "@/hooks/useMoveCommits"
import { useRowOperation } from "@/hooks/useRowOperation"
import { formatBranchesAndCommits } from "@/lib/branch"
import { TRACK_GROUP_CLASS } from "@/lib/branch-columns"
import { moveDrop } from "@/lib/branch-drop"
import { inTableOrder } from "@/lib/branch-selection"
import { formatCommitCount } from "@/lib/commit"
import { countRender } from "@/lib/render-counts"
import type { LaneSegments, StackLanes } from "@/lib/stack-lanes"
import { branchRowDivider, dividerAttributes, laneContentInsetClass, rowBelowDivider } from "@/lib/stack-lanes"
import { useRowPart } from "@/model/store"
import { getBranchCommits, getBranchTableOrder, getDraggableBranchOrder, useBranchRowFacts, useParkedState } from "@/stores/branch-sync"
import {
  clearBranchSelection,
  endCommitDrag,
  getSelectedBranches,
  requestReveal,
  selectBranches,
  startCommitDrag,
  useCommitMove,
  useIsBranchSelected,
  useRevealRequest,
} from "@/stores/commit-move"
import type { InlineActionType } from "@/stores/inline-row-action"
import { closeInline, portalTargetIdFor, useActiveInlineForRow, useInlineProcessing } from "@/stores/inline-row-action"
import { getShownBranchTableOrder, toggleSideStackCollapsed, toggleStackCollapsed } from "@/stores/stack-collapse"

const InlineRenameBranchInput = lazy(() => import("@/components/branch/InlineRenameBranchInput").then(it => ({ default: it.InlineRenameBranchInput })))
const InlineParkBranchInput = lazy(() => import("@/components/branch/InlineParkBranchInput").then(it => ({ default: it.InlineParkBranchInput })))
const InlineNeedInput = lazy(() => import("@/components/branch/InlineNeedInput").then(it => ({ default: it.InlineNeedInput })))
const InlineIssueReferenceInput = lazy(() => import("@/components/branch/InlineIssueReferenceInput").then(it => ({ default: it.InlineIssueReferenceInput })))
const InlineAmendChangesInput = lazy(() => import("@/components/branch/InlineAmendChangesInput").then(it => ({ default: it.InlineAmendChangesInput })))
const InlineUngroupConfirm = lazy(() => import("@/components/branch/InlineUngroupConfirm").then(it => ({ default: it.InlineUngroupConfirm })))
const InlineCloseStackPullRequest = lazy(() => import("@/components/branch/InlineCloseStackPullRequest").then(it => ({ default: it.InlineCloseStackPullRequest })))
const InlineShownReviewers = lazy(() => import("@/components/branch/InlineShownReviewers").then(it => ({ default: it.InlineShownReviewers })))
const InlineCloseShownReview = lazy(() => import("@/components/branch/InlineCloseShownReview").then(it => ({ default: it.InlineCloseShownReview })))
const InlineMarkShownReview = lazy(() => import("@/components/branch/InlineMarkShownReview").then(it => ({ default: it.InlineMarkShownReview })))
const InlineUnapplyConfirm = lazy(() => import("@/components/branch/InlineUnapplyConfirm").then(it => ({ default: it.InlineUnapplyConfirm })))
const MergeConflictViewer = lazy(() => import("@/components/conflict/MergeConflictViewer").then(it => ({ default: it.MergeConflictViewer })))

const columnCount = 4

const inlineFormTypes: ReadonlySet<InlineActionType> = new Set([
  "issue-reference",
  "rename",
  "amend-changes",
  "unapply",
  "ungroup",
  "close-stack-pull-request",
  "shown-reviewers",
  "close-shown-review",
  "mark-shown-review",
  "cancel-shown-review",
  "park",
  "need",
])

export interface BranchRowProps {
  name: string
  /** Levels nested: under the row of its issue and under the branches it stacks on (`data-depth`) */
  depth?: number
  /** Under the row of its issue: one indent step, with the guide of the family */
  familyIndent?: 0 | 1
  /** Its place in the graph: its node and the lines of its stack */
  lanes: StackLanes
  /** The segments of a landing span in the row (`landingSegments`), in the colour of the robot; null outside one */
  landing?: LaneSegments | null
  /** Shows the issue the branch belongs to next to its name (no issue row above it) */
  showIssueKey?: boolean
  /** Not a match of the filter, shown because a match stacks on it: faded, still interactive (`data-dimmed`) */
  dimmed?: boolean
  /** The next rows are the members of its issue family: the family guide runs beside its expanded commits into theirs */
  familyBelow?: boolean
  /** A stack root: the branches of its stack the table shows, itself included (`StackChip`); undefined for another row */
  stackShown?: number
  /** `side`: the root of a side stack (`sideStackSizes`), whose chip collapses it alone, for the session */
  stackKind?: "stack" | "side"
  /** A stack root collapsed into its row: the branches stacked on it are hidden */
  stackCollapsed?: boolean
  /** A filter shows its matches: the stack doesn't collapse */
  stackFiltered?: boolean
  /** The root of an island: the push of its stack (Push with Children) shows in the island header, not in the row */
  stackPushInHeader?: boolean
  /** This row is the currently active/highlighted row in the branch tree */
  active?: boolean
  onActivate?: (name: string) => void
  expanded: boolean
  onToggleExpanded: (name: string) => void
  setExpanded: (name: string, expanded: boolean) => void
}

/**
 * Rows of one active branch: the branch row, then (if open) the inline form row, the amend conflict row and the expanded commits row.
 * Reads what it shows of its own branch only (`Branch.row`): a sync event for another branch does not re-render it, and
 * one that changes only its status renders its status (`BranchRowStatus`), which reads the branch by its name.
 */
export const BranchRow = memo(function BranchRow({
  name,
  depth = 0,
  familyIndent = 0,
  lanes,
  landing = null,
  showIssueKey = false,
  dimmed = false,
  familyBelow = false,
  stackShown,
  stackKind = "stack",
  stackCollapsed = false,
  stackFiltered = false,
  stackPushInHeader = false,
  active = false,
  onActivate,
  expanded,
  onToggleExpanded,
  setExpanded,
}: BranchRowProps) {
  countRender(`row:${name}`)
  const branch = useBranchRowFacts(name)
  const parked = useParkedState(name)
  // the node of a branch whose robot runs has the ring of the Safe Push slot, whatever the node says (`LandingNode.ring`)
  const robotRuns = useRowPart(name, "landing", step => step?.node.ring ?? false)
  const activeInline = useActiveInlineForRow(name)
  // commits and branches dragged from elsewhere move here; the rows of the branch below its row are the target too. A
  // dragged branch is stacked here instead when dropped on the chip over the Actions cell (`StackOnDropChip`); a row of
  // the Parked card leaves a drag of branches that land to the card, which parks them (`moveDrop`)
  const dropTarget = useCommitDropTarget(
    name,
    drag => void moveCommits(drag.commits, name),
    drag => acceptanceOf(moveDrop(drag.branches, name, getBranchDropFacts())),
  )
  const isDragged = useCommitMove(state => state.drag?.branches.includes(name) === true)
  const selected = useIsBranchSelected(name)
  // an operation works on the branch: the row takes no other action meanwhile; the form below it shows its own
  const processing = useRowOperation(name) !== undefined
  const formProcessing = useInlineProcessing(name) !== null

  // commits just moved here: show them (the commit list selects them); a request without commits is done here
  const reveal = useRevealRequest(name)
  const isRevealTarget = reveal !== null && branch !== undefined
  const revealsCommits = reveal !== null && reveal.commitIds.length > 0
  const revealFocuses = reveal?.focus === true
  useEffect(() => {
    if (!isRevealTarget) {
      return
    }
    setExpanded(name, true)
    const row = document.querySelector<HTMLElement>(`tr[data-testid=branch-row][data-branch-name="${CSS.escape(name)}"]`)
    row?.scrollIntoView({ behavior: "smooth", block: "nearest" })
    if (revealFocuses) {
      row?.focus({ preventScroll: true })
    }
    if (!revealsCommits) {
      requestReveal(null)
    }
  }, [isRevealTarget, revealsCommits, revealFocuses, name, setExpanded])

  if (branch === undefined) {
    return null
  }

  const toggle = () => onToggleExpanded(name)
  // Cmd/Ctrl-click and Shift-click select branches; a plain click expands the row and clears the selection
  const onRowClick = (event: MouseEvent) => {
    if (event.metaKey || event.ctrlKey) {
      selectBranches(name, "toggle", getBranchTableOrder())
    } else if (event.shiftKey) {
      // the rows shown: a filter or a collapsed stack hides the others
      selectBranches(name, "range", getShownBranchTableOrder())
    } else {
      clearBranchSelection()
      toggle()
    }
  }
  // also during a sync: the targets wait for it with the reason the menu gives (`moveDrop`), a drop takes the commits as
  // the sync left them
  const canDrag = branch.commitCount > 0 && !processing
  const onDragStart = (event: DragEvent) => {
    // the selection when the row is in it (a row of the Parked card too), else the row alone: the selection stays, and
    // nothing above the row shows or goes, so it doesn't move from under the pointer
    const selection = getSelectedBranches()
    const names = selection.includes(name) ? inTableOrder(selection, getDraggableBranchOrder()) : [name]
    const commits = getBranchCommits(names)
    const label = names.length === 1 ? `${name} · ${formatCommitCount(commits.length)}` : formatBranchesAndCommits(names.length, commits.length)
    beginCommitDrag(event, commits.length, label)
    startCommitDrag({ sourceKeys: names, branches: names, commits })
  }
  const isDropOver = dropTarget.canDrop && dropTarget.isOver
  // the rows below the branch row: a drop on them is a drop on the branch
  const blockDropClass = isDropOver ? "bg-primary/5" : undefined
  // the expanded commits sit on the lane of the branch: its line runs down from the node to them; a collapsed row shows
  // none, in an island too. A failure hides them; a stack problem keeps them, as the commits to fix are among them
  const commitsOnLane = expanded && branch.commitCount > 0 && !branch.commitsHidden
  // the lines beside the inline form and the amend conflict, and where their content starts
  const gutter = <LaneGutter name={name} lanes={lanes} commitsBelow={commitsOnLane} familyIndent={familyIndent} landing={landing} />
  const insetClass = laneContentInsetClass(familyIndent)
  // inside its unit the divider above a row starts at the tree, so the unit reads as one block
  const below = dividerAttributes(rowBelowDivider(familyIndent))

  return (
    <>
      <BranchRowElement
        data-testid="branch-row"
        name={name}
        rowId={name}
        depth={depth}
        lane={lanes.lane}
        dimmed={dimmed}
        divider={branchRowDivider(depth, familyIndent)}
        expanded={expanded}
        processing={processing}
        group
        className={cn(
          expanded && !selected && (active ? "not-ide:data-[state=open]:bg-muted/40" : "data-[state=open]:bg-muted/40"),
          // the dragged rows fade; of the targets only the one under the pointer shows, not every row of the table
          isDragged && "opacity-50",
          isDropOver && "bg-primary/10 outline-2 -outline-offset-2 outline-primary outline-solid hover:bg-primary/10",
        )}
        dragging={isDragged}
        dropTarget={dropTargetState(dropTarget)}
        dropProps={dropTarget.dropProps}
        selected={selected}
        active={active}
        onFocus={() => onActivate?.(name)}
        onDragStart={canDrag ? onDragStart : undefined}
        onDragEnd={endCommitDrag}
        onToggle={event => {
          onActivate?.(name)
          onRowClick(event)
        }}
      >
        <BranchNameCell
          name={name}
          commitCount={branch.commitCount}
          lanes={
            <LaneCell
              lanes={lanes}
              name={name}
              familyIndent={familyIndent}
              lineDown={lanes.down || commitsOnLane}
              collapsedBelow={stackCollapsed && !commitsOnLane}
              ring={robotRuns}
              highlight={landing}
              commitsBelow={commitsOnLane}
            />
          }
          issueKey={showIssueKey ? branch.issueKey : null}
          fixups={<BranchFixupBadge branch={name} />}
          mark={
            stackShown === undefined ? undefined : (
              <StackChip
                root={name}
                collapsed={stackCollapsed}
                shown={stackShown}
                filtered={stackFiltered}
                onToggle={() => (stackKind === "side" ? toggleSideStackCollapsed(name, !stackCollapsed) : toggleStackCollapsed(name, !stackCollapsed))}
              />
            )
          }
          summary={branch.summary}
          descriptionTitle={branch.descriptionTitle}
          descriptionLead={branch.descriptionLead}
          nameIssueKey={branch.nameIssueKey}
          parkedNote={parked?.with === null ? parked.note : null}
          expanded={expanded}
          canExpand={branch.commitCount > 0 || branch.hasError}
          onToggleExpanded={toggle}
        />
        {/* hidden slot keeps td column indices (2=Status, 3=Actions) stable while commit counts render inline beside the name */}
        <td className="hidden" aria-hidden />
        {/*
          the tracks of the Status column, so each chip kind keeps its column across the rows of every card: the state of
          the branch (its robot, else the status text), the pull request chip, then the Landed chip, the robot of a
          branch built on it that lands it, or "on master" of a branch built elsewhere
        */}
        <td className="hidden w-px px-(--bd-cell-x) py-(--bd-cell-y) whitespace-nowrap sm:table-cell">
          <div className={cn("flex items-center", TRACK_GROUP_CLASS.status)}>
            <ColumnTrack track="state">
              <BranchRowStatus name={name} wholeStackInHeader={stackPushInHeader} />
            </ColumnTrack>
            <ColumnTrack track="pr">
              <PullRequestChip branchName={name} />
            </ColumnTrack>
            <ColumnTrack track="landed" className="gap-(--bd-row-gap)">
              <LandedChip branchName={name} />
              <LandingSpanLabel name={name} fallback={<PassedParentLabel branch={branch} />} />
            </ColumnTrack>
          </div>
        </td>
        <td className="relative w-px py-(--bd-cell-y) pr-(--bd-cell-x) pl-(--bd-actions-start) whitespace-nowrap">
          <BranchActions branch={branch} setExpanded={setExpanded} stackPushInHeader={stackPushInHeader} />
          <StackOnDropChip name={name} rowOver={isDropOver} />
        </td>
      </BranchRowElement>

      {activeInline !== null && inlineFormTypes.has(activeInline.type) && (
        <tr className={blockDropClass} data-branch-of={name} {...below} {...dropTarget.dropProps}>
          <td id={portalTargetIdFor(name)} colSpan={columnCount} className={cn("relative overflow-hidden p-0", insetClass)}>
            {gutter}
            {formProcessing && <InlineRowProgressBar className="right-0 left-(--bd-row-inset) w-auto" />}
            <Suspense fallback={null}>
              {activeInline.type === "issue-reference" && <InlineIssueReferenceInput key={`issue-reference:${name}`} branchName={name} />}
              {activeInline.type === "rename" && <InlineRenameBranchInput key={`rename:${name}`} branchName={name} />}
              {activeInline.type === "amend-changes" && <InlineAmendChangesInput key={`amend-changes:${name}`} branchName={name} />}
              {activeInline.type === "unapply" && <InlineUnapplyConfirm key={`unapply:${name}`} branchName={name} />}
              {activeInline.type === "ungroup" && <InlineUngroupConfirm key={`ungroup:${name}`} branchName={name} />}
              {activeInline.type === "close-stack-pull-request" && <InlineCloseStackPullRequest key={`close-stack-pull-request:${name}`} root={name} />}
              {activeInline.type === "shown-reviewers" && <InlineShownReviewers key={`shown-reviewers:${name}`} branchName={name} />}
              {activeInline.type === "close-shown-review" && <InlineCloseShownReview key={`close-shown-review:${name}`} branchName={name} />}
              {activeInline.type === "mark-shown-review" && <InlineMarkShownReview key={`mark-shown-review:${name}`} branchName={name} />}
              {activeInline.type === "cancel-shown-review" && <InlineCloseShownReview key={`cancel-shown-review:${name}`} branchName={name} cancel />}
              {activeInline.type === "park" && <InlineParkBranchInput key={`park:${name}`} branchName={name} />}
              {activeInline.type === "need" && <InlineNeedInput key={`need:${name}`} branchName={name} />}
            </Suspense>
          </td>
        </tr>
      )}

      {activeInline?.type === "amend-conflict" && activeInline.conflictInfo && (
        <tr data-branch-of={name} {...below}>
          <td colSpan={columnCount} className={cn("relative p-0", insetClass)}>
            {gutter}
            {/* destructive: the amend failed on a conflict */}
            <div className="flex flex-col gap-3 border-b border-border bg-destructive/5 bd-padding-content">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2 text-sm">
                  <TriangleAlertIcon className="size-4 shrink-0 text-destructive" />
                  <span className="font-medium text-destructive">Cannot amend: conflicts with subsequent commits</span>
                </div>
                <Tooltip>
                  <TooltipTrigger render={<Button size="icon-xs" variant="ghost" aria-label="Dismiss the amend conflict" onClick={closeInline} />}>
                    <XIcon />
                  </TooltipTrigger>
                  <TooltipContent description={false}>Dismiss</TooltipContent>
                </Tooltip>
              </div>
              <Suspense fallback={null}>
                <MergeConflictViewer conflict={activeInline.conflictInfo} branchName={name} onto="the amended commit" />
              </Suspense>
            </div>
          </td>
        </tr>
      )}

      {expanded && (
        <tr data-testid="branch-commits-row" className={blockDropClass} data-branch-of={name} {...below} {...dropTarget.dropProps}>
          {/* the cell positions the lines of the lanes, the rail pads itself */}
          <td colSpan={columnCount} className="relative p-0">
            <ActiveBranchExpanded
              name={name}
              familyIndent={familyIndent}
              lanes={lanes}
              landing={landing}
              familyBelow={familyBelow}
              highlightTipCommit={activeInline?.type === "amend-changes"}
            />
          </td>
        </tr>
      )}
    </>
  )
})
