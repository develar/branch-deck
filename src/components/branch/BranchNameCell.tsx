import type { ReactNode } from "react"
import { cn } from "cn"
import { ChevronRightIcon, FolderClosedIcon, FolderOpenIcon } from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { LinkedText } from "@/components/commit/LinkedText"
import { BranchIcon } from "@/components/shared/PlatformIcons"
import { useRowTooltipDelay, useShownLook } from "@/hooks/useTheme"
import type { IssueLead } from "@/lib/bindings"
import { getBranchSummary, getSimpleBranchName } from "@/lib/branch"
import { formatCommitCount } from "@/lib/commit"
import type { SplitSubject } from "@/lib/commit"

export interface BranchNameCellProps {
  name: string
  /** Inline commit count shown beside the branch name ("1 commit", "4 commits") */
  commitCount?: number
  summary?: string
  /** The title of the branch's description, shown as written instead of the summary */
  descriptionTitle?: string | null
  /** The title split at the issue key it starts with (Rust's `descriptionLead`): a row that shows the key leaves it out */
  descriptionLead?: IssueLead | null
  /** The issue key the name starts with (Rust's `nameIssueKey`), which the name shows */
  nameIssueKey?: string | null
  /** Why a parked branch stays local, its note, shown instead of the summary (`ParkedNoteSummary`) */
  parkedNote?: string | null
  expanded: boolean
  canExpand?: boolean
  /** Archived branches: show only the last path segment */
  simplified?: boolean
  /** The lanes of the branch table (`LaneCell`), before the chevron button; the cell is their positioning box */
  lanes?: ReactNode
  /** The issue of the branch, shown as a chip next to the name */
  issueKey?: string | null
  /** The fixups to squash into commits of the branch, after the issue (`BranchFixupBadge`) */
  fixups?: ReactNode
  /** A mark after the name, e.g. "New" on a branch archived in this session */
  mark?: ReactNode
  onToggleExpanded: () => void
}

export function BranchNameCell({
  name,
  commitCount,
  summary = "",
  descriptionTitle = null,
  descriptionLead = null,
  nameIssueKey = null,
  parkedNote = null,
  expanded,
  canExpand = true,
  simplified = false,
  lanes,
  issueKey = null,
  fixups,
  mark,
  onToggleExpanded,
}: BranchNameCellProps) {
  const note = parkedNote === "" ? null : parkedNote
  const shownSummary = note === null ? getBranchSummary(summary, descriptionTitle, issueKey ?? nameIssueKey, descriptionLead) : null
  // the folder that opens the commits in the classic look; the merged branch icon and chevron of an IntelliJ tree row in
  // the IDE look, which a row without commits keeps as its icon (a structural swap, docs/design/ui-theme.md "Looks")
  const tree = useShownLook() === "ide"
  const FolderIcon = expanded ? FolderOpenIcon : FolderClosedIcon
  const content = (
    <div className="flex min-h-(--bd-row-control-h) min-w-0 items-center gap-(--bd-row-gap)">
      {lanes}
      <div className="flex min-w-0 flex-1 items-center gap-(--bd-row-gap) overflow-x-clip">
        {canExpand && !tree && (
          <Tooltip lazy>
            <TooltipTrigger
              render={
                <Button
                  variant="ghost"
                  size="icon-xs"
                  className="shrink-0 text-muted-foreground aria-expanded:text-foreground"
                  // every row has one: the label names the branch
                  aria-label={`${expanded ? "Collapse" : "Expand"} ${name}`}
                  aria-expanded={expanded}
                  onClick={event => {
                    event.stopPropagation()
                    onToggleExpanded()
                  }}
                />
              }
            >
              <FolderIcon />
            </TooltipTrigger>
            <TooltipContent description={false}>{expanded ? "Collapse" : "Expand"}</TooltipContent>
          </Tooltip>
        )}
        {canExpand && tree && (
          <Tooltip lazy>
            <TooltipTrigger
              render={
                <Button
                  variant="ghost"
                  size="icon-xs"
                  className="group/expand relative size-5 shrink-0 text-muted-foreground hover:bg-transparent hover:text-foreground active:bg-transparent aria-expanded:bg-transparent aria-expanded:text-foreground"
                  // every row has one: the label names the branch
                  aria-label={`${expanded ? "Collapse" : "Expand"} ${name}`}
                  aria-expanded={expanded}
                  onClick={event => {
                    event.stopPropagation()
                    onToggleExpanded()
                  }}
                />
              }
            >
              <BranchIcon
                className={cn("text-muted-foreground transition-opacity duration-100", expanded ? "opacity-0" : "group-hover:opacity-0 group-focus-visible/expand:opacity-0")}
              />
              <ChevronRightIcon
                className={cn(
                  "absolute size-3.5 text-foreground transition-[opacity,transform] duration-150",
                  expanded ? "rotate-90 opacity-100" : "opacity-0 group-hover:opacity-100 group-focus-visible/expand:opacity-100",
                )}
              />
            </TooltipTrigger>
            <TooltipContent description={false}>{expanded ? "Collapse" : "Expand"}</TooltipContent>
          </Tooltip>
        )}
        {!canExpand && tree && (
          <span className="flex size-5 shrink-0 items-center justify-center text-muted-foreground">
            <BranchIcon />
          </span>
        )}
        {/* an issue key in the name is a link, but the name keeps the foreground colour */}
        <LinkedText
          text={simplified ? getSimpleBranchName(name) : name}
          className="max-w-full shrink-0 truncate text-(length:--bd-row-name-text) leading-(--bd-row-name-leading) font-medium"
          linkClassName="text-foreground hover:underline"
        />
        {commitCount !== undefined && (
          <span className="shrink-0 text-xs text-muted-foreground tabular-nums" data-testid="branch-commit-count">
            {formatCommitCount(commitCount)}
          </span>
        )}
        {issueKey !== null && <BranchIssueBadge issueKey={issueKey} />}
        {fixups}
        {mark}
        {/* the rest of the row; below 6rem the summary would be a letter or two, so it drops out */}
        {(note !== null || shownSummary !== null) && (
          <span className="@container min-w-0 flex-1" data-testid="branch-summary-slot">
            {note !== null ? (
              <ParkedNoteSummary note={note} className="hidden @min-[6rem]:block" />
            ) : (
              shownSummary !== null && <BranchSummary summary={shownSummary} className="hidden @min-[6rem]:block" />
            )}
          </span>
        )}
      </div>
    </div>
  )
  if (lanes !== undefined) {
    // the lane column starts at --bd-lane-start; its lines span the cell
    return <td className="relative w-full max-w-0 py-(--bd-cell-y) pr-(--bd-tree-end) pl-(--bd-lane-start)">{content}</td>
  }
  // the archived table has no lanes
  return <td className="w-full max-w-0 py-(--bd-cell-y) pr-(--bd-tree-end) pl-(--bd-tree-x)">{content}</td>
}

/** The issue of a branch as a chip next to its name. */
export function BranchIssueBadge({ issueKey }: { issueKey: string }) {
  return (
    <Badge variant="outline" className="shrink-0" data-testid="branch-issue-key">
      <LinkedText text={issueKey} linkClassName="text-muted-foreground hover:underline" />
    </Badge>
  )
}

/**
 * The note of a parked branch in the place of its summary, its issue keys and web addresses as links; cut to the width
 * of the row, its hover tells it whole (a text tooltip, which lets the clicks through to the links under it), an uncut
 * one opens none
 */
function ParkedNoteSummary({ note, className }: { note: string; className: string }) {
  const delay = useRowTooltipDelay()
  return (
    <Tooltip
      lazy
      onOpenChange={(open, eventDetails) => {
        const trigger = eventDetails.trigger
        if (open && trigger !== undefined && trigger.scrollWidth <= trigger.clientWidth) {
          eventDetails.cancel()
        }
      }}
    >
      <TooltipTrigger delay={delay} render={<span className={cn("truncate text-xs text-muted-foreground", className)} data-testid="branch-summary" />}>
        <LinkedText text={note} />
      </TooltipTrigger>
      <TooltipContent className="max-w-sm break-words">{note}</TooltipContent>
    </Tooltip>
  )
}

/** The summary of a branch (`getBranchSummary`) with its issue links; a prefix is dimmed as in the commit rows. */
export function BranchSummary({ summary: { prefix, text }, className }: { summary: SplitSubject; className?: string }) {
  return (
    <span className={cn("truncate text-xs text-muted-foreground", className)} data-testid="branch-summary">
      {prefix != null && <span className="font-mono">{`${prefix} `}</span>}
      <LinkedText text={text} />
    </span>
  )
}
