import { cn } from "cn"
import { ChevronRightIcon } from "lucide-react"
import { Kbd } from "@/components/ui/kbd"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { RobotRing } from "@/components/branch/RobotProgress"
import { useStackStates } from "@/hooks/useStackStates"
import { formatBranchCount, formatBranchesAndCommits } from "@/lib/branch"
import { formatKbds } from "@/lib/menu"
import { getStackStateChips } from "@/lib/stack-state"
import { textColorClassName } from "@/lib/ui-types"
import { structureIn, useBranchSync } from "@/stores/branch-sync"
import { requestReveal } from "@/stores/commit-move"

/** "⌥←" on macOS, "Alt+←" elsewhere */
function stackKeyLabel(collapse: boolean): string {
  return formatKbds(["alt", collapse ? "arrowleft" : "arrowright"])
}

interface StackSummary {
  activeBranchCount: number
  activeCommitCount: number
  totalBranchCount: number
  totalCommitCount: number
  parkedCount: number
  firstParked: string | null
}

/** The size of the stack on `root`, split into active (`main`) and parked (`parked`) descendants; null for a branch nothing is stacked on */
function useStackSummary(root: string): StackSummary | null {
  // a string, so the store notifies only when the summary changes
  const key = useBranchSync(state => {
    const descendants = structureIn(state, root).descendants.flatMap(name => state.branches[name] ?? [])
    const self = state.branches[root]
    if (descendants.length === 0 || self === undefined) {
      return ""
    }
    const active = descendants.filter(branch => branch.structure.section === "main")
    const parked = descendants.filter(branch => branch.structure.section === "parked")
    return JSON.stringify({
      activeBranchCount: active.length + 1,
      activeCommitCount: active.reduce((sum, branch) => sum + branch.commitCount, self.commitCount),
      totalBranchCount: descendants.length + 1,
      totalCommitCount: descendants.reduce((sum, branch) => sum + branch.commitCount, self.commitCount),
      parkedCount: parked.length,
      firstParked: parked[0]?.name ?? null,
    } satisfies StackSummary)
  })
  return key === "" ? null : (JSON.parse(key) as StackSummary)
}

function ParkedChipLink({ root, count, target }: { root: string; count: number; target: string }) {
  const text = `${count} parked`
  return (
    <Tooltip lazy>
      <TooltipTrigger
        render={
          <button
            type="button"
            aria-label={`Show ${text} of ${root} in Parked`}
            data-testid="stack-chip-parked"
            className="inline-flex h-5 shrink-0 items-center rounded-2xl px-1 text-xs text-muted-foreground tabular-nums outline-none hover:text-foreground focus-visible:bd-focus"
            onClick={event => {
              event.stopPropagation()
              requestReveal({ branchName: target, commitIds: [] })
            }}
          />
        }
      >
        {`· ${text}`}
      </TooltipTrigger>
      <TooltipContent>{`Show ${target} in Parked`}</TooltipContent>
    </Tooltip>
  )
}

export interface StackChipProps {
  root: string
  /** The stack is collapsed into its root */
  collapsed: boolean
  /** The branches of the stack the table shows, the root included; under a filter some of them */
  shown: number
  /** A filter shows its matches in their stacks: the stack doesn't collapse */
  filtered: boolean
  onToggle: () => void
}

/**
 * The header of a stack on its root row, after the name: "22 branches", which collapses the stack into its root and
 * expands it ("22 branches · 1 to fix" while collapsed: the strongest state of the hidden rows by their nodes, in the
 * colour of the node, and what lands beside it with its ring, "· 1 to fix · 1 landing"); "3 of 22 branches" under a
 * filter. When all descendants are parked, renders a clickable "2 parked" link to Parked without a collapse chevron;
 * when some descendants are parked, counts only active branches on the chevron and shows a clickable "· 1 parked" link
 * beside it.
 */
export function StackChip({ root, collapsed, shown, filtered, onToggle }: StackChipProps) {
  const summary = useStackSummary(root)
  const hasActiveDescendants = summary !== null && summary.activeBranchCount > 1
  // the root row shows its own node: the states are of the active branches stacked on it, which a collapse hides
  const states = useStackStates(root, { withRoot: false, section: "main", enabled: hasActiveDescendants })
  if (summary === null) {
    return null
  }
  if (!hasActiveDescendants) {
    const totalSize = formatBranchesAndCommits(summary.totalBranchCount, summary.totalCommitCount)
    const parkedText = `${summary.parkedCount} parked`
    return (
      <Tooltip lazy>
        <TooltipTrigger
          render={
            <button
              type="button"
              aria-label={`Stack of ${root}: ${parkedText}`}
              data-testid="stack-chip"
              data-stack="parked"
              className="inline-flex h-5 shrink-0 items-center rounded-2xl px-1 text-xs text-muted-foreground tabular-nums outline-none hover:text-foreground focus-visible:bd-focus"
              onClick={event => {
                event.stopPropagation()
                if (summary.firstParked !== null) {
                  requestReveal({ branchName: summary.firstParked, commitIds: [] })
                }
              }}
            />
          }
        >
          {parkedText}
        </TooltipTrigger>
        <TooltipContent>{`Stack of ${root} · ${totalSize} · ${parkedText} · Show in Parked`}</TooltipContent>
      </Tooltip>
    )
  }
  const size = formatBranchesAndCommits(summary.activeBranchCount, summary.activeCommitCount)
  const chips = states === null ? [] : getStackStateChips(states.state)
  const description = [`Stack of ${root}`, size, ...chips.map(chip => chip.text)].join(" · ")
  const parkedLink = summary.parkedCount > 0 && summary.firstParked !== null ? <ParkedChipLink root={root} count={summary.parkedCount} target={summary.firstParked} /> : null
  if (filtered) {
    const chip = (
      <Tooltip lazy>
        <TooltipTrigger
          render={<span className="inline-flex h-5 shrink-0 items-center px-1 text-xs text-muted-foreground tabular-nums" data-testid="stack-chip" data-stack="filtered" />}
        >
          {`${shown} of ${formatBranchCount(summary.activeBranchCount)}`}
        </TooltipTrigger>
        <TooltipContent>{`${description} · The filter shows the matches of the stack`}</TooltipContent>
      </Tooltip>
    )
    return parkedLink === null ? (
      chip
    ) : (
      <span className="inline-flex shrink-0 items-center">
        {chip}
        {parkedLink}
      </span>
    )
  }
  const attention = collapsed ? (chips[0] ?? null) : null
  // work in flight never hides behind a stronger state: a fix of one branch beside the landing of another
  const landing = collapsed ? (chips.find(chip => chip.ring && chip !== attention) ?? null) : null
  const chip = (
    <Tooltip lazy>
      <TooltipTrigger
        render={
          <button
            type="button"
            aria-expanded={!collapsed}
            aria-label={`Stack of ${root}: ${size}`}
            data-testid="stack-chip"
            data-stack={collapsed ? "collapsed" : "expanded"}
            className="inline-flex h-5 shrink-0 items-center gap-0.5 rounded-2xl px-1 text-xs text-muted-foreground tabular-nums outline-none hover:text-foreground focus-visible:bd-focus"
            onClick={event => {
              // the row toggles its commits on click
              event.stopPropagation()
              onToggle()
            }}
          />
        }
      >
        <ChevronRightIcon aria-hidden className={cn("size-3.5 shrink-0 transition-transform duration-150", !collapsed && "rotate-90")} />
        {formatBranchCount(summary.activeBranchCount)}
        {attention !== null && (
          <span className={cn("ml-1 inline-flex items-center gap-1", textColorClassName(attention.color))} data-testid="stack-chip-attention">
            {"· "}
            {attention.ring && <RobotRing className="size-3" />}
            {attention.text}
          </span>
        )}
        {landing !== null && (
          <span className={cn("ml-1 inline-flex items-center gap-1", textColorClassName(landing.color))} data-testid="stack-chip-landing">
            {"· "}
            <RobotRing className="size-3" />
            {landing.text}
          </span>
        )}
      </TooltipTrigger>
      <TooltipContent description={`${description} · ${collapsed ? "Expand Stack" : "Collapse Stack"} · Shortcut: ${stackKeyLabel(!collapsed)}`}>
        {description}
        {" · "}
        {collapsed ? "Expand Stack" : "Collapse Stack"}
        <Kbd>{stackKeyLabel(!collapsed)}</Kbd>
      </TooltipContent>
    </Tooltip>
  )
  return parkedLink === null ? (
    chip
  ) : (
    <span className="inline-flex shrink-0 items-center">
      {chip}
      {parkedLink}
    </span>
  )
}
