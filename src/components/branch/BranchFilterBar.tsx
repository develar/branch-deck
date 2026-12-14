import { Button } from "@/components/ui/button"
import { Kbd } from "@/components/ui/kbd"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { BranchGraphHelpPopover } from "@/components/branch/BranchGraphHelpPopover"
import { FilterChip, FilterChips } from "@/components/shared/FilterChips"
import { CollapseAllIcon, ExpandAllIcon } from "@/components/shared/PlatformIcons"
import { SearchField } from "@/components/shared/SearchField"
import { useChipCounts, useHasFilterBar } from "@/hooks/useBranchFilter"
import { useShownLook } from "@/hooks/useTheme"
import type { BranchFilterChip } from "@/lib/branch-filter"
import { CHIP_LABELS, CHIPS, formatNoMatch } from "@/lib/branch-filter"
import { formatKbds } from "@/lib/menu"
import { clearBranchFilter, setFilterText, toggleFilterChip, useBranchFilter } from "@/stores/branch-filter"
import { useStaleNeeds } from "@/stores/branch-sync"

/** The key of the previous row of your move, as F2 is the next one */
const PREVIOUS_KBD = formatKbds(["shift", "f2"])

export interface BranchFilterBarProps {
  /** ↓ in the search: the focus moves to the first branch row */
  onFocusRows: () => void
  /** Escape in the empty search: the focus moves to the table, whose keys then work */
  onLeave: () => void
  /** Expand all visible branch rows */
  onExpandAll?: () => void
  /** Collapse all expanded branch rows */
  onCollapseAll?: () => void
}

/**
 * The filter bar at the top of the branch table: a search ("/" focuses it from anywhere in the window, Escape clears
 * it, then leaves it) and the state chips with their counts of all branches by the node of each row (All, Your Move,
 * Landing, Waiting, In Master, the words of the landing overview; one at a time, the chosen one again goes back to All),
 * a chip shown while it counts a branch or is chosen. Hidden in a table
 * of fewer than `FILTER_BAR_MIN_BRANCHES` branches, unless a filter is active.
 */
export function BranchFilterBar({ onFocusRows, onLeave, onExpandAll, onCollapseAll }: BranchFilterBarProps) {
  const filter = useBranchFilter()
  const counts = useChipCounts()
  const isShown = useHasFilterBar(counts.all)
  // the nodes keep the needs before while those of tips a sync moved are computed: the counts are of that answer
  const staleNeeds = useStaleNeeds()
  const ide = useShownLook() === "ide"

  if (!isShown) {
    return null
  }
  return (
    <div
      data-testid="branch-filter"
      className="ide-bar flex min-h-(--bd-bar-h) flex-wrap items-center gap-x-(--bd-bar-gap-x) gap-y-(--bd-bar-gap-y) px-(--bd-bar-x) py-(--bd-bar-y) not-ide:border-b"
      aria-busy={staleNeeds || undefined}
      data-landing-needs={staleNeeds ? "stale" : undefined}
    >
      <SearchField value={filter.text} onValueChange={setFilterText} label="Filter branches" onLeave={onLeave} onArrowDown={onFocusRows} className="w-(--bd-search-w) max-w-60" />
      <FilterChips label="Branch state" value={filter.chip} fallback="all" onValueChange={chip => toggleFilterChip(chip as BranchFilterChip)}>
        {CHIPS.filter(chip => chip === "all" || counts[chip] > 0 || filter.chip === chip).map(chip => {
          const choice = (
            <FilterChip key={chip} value={chip} count={counts[chip]} data-chip={chip}>
              {CHIP_LABELS[chip]}
            </FilterChip>
          )
          // F2 steps through these rows from anywhere in the window: the chip is where the key is told
          return chip === "yourMove" && counts.yourMove > 0 ? (
            <Tooltip key={chip}>
              <TooltipTrigger render={choice} />
              <TooltipContent description={`Go to the next one · Shortcut: F2; the previous one · Shortcut: ${PREVIOUS_KBD}`}>
                Go to the next one
                <Kbd>F2</Kbd>, the previous one
                <Kbd>{PREVIOUS_KBD}</Kbd>
              </TooltipContent>
            </Tooltip>
          ) : (
            choice
          )
        })}
      </FilterChips>
      <div className="ml-auto flex shrink-0 items-center gap-0.5">
        {/* the help of the graph: here in the IDE look, after the column head "Branch Name" in the classic look */}
        {ide && <BranchGraphHelpPopover />}
        {onExpandAll !== undefined && (
          <Tooltip>
            <TooltipTrigger render={<Button size="icon-xs" variant="ghost" aria-label="Expand all" data-testid="expand-all-branches" onClick={onExpandAll} />}>
              <ExpandAllIcon className="size-4 text-icon-foreground" />
            </TooltipTrigger>
            <TooltipContent description={false}>Expand all</TooltipContent>
          </Tooltip>
        )}
        {onCollapseAll !== undefined && (
          <Tooltip>
            <TooltipTrigger render={<Button size="icon-xs" variant="ghost" aria-label="Collapse all" data-testid="collapse-all-branches" onClick={onCollapseAll} />}>
              <CollapseAllIcon className="size-4 text-icon-foreground" />
            </TooltipTrigger>
            <TooltipContent description={false}>Collapse all</TooltipContent>
          </Tooltip>
        )}
      </div>
    </div>
  )
}

/** The row of a table the filter left empty: what found nothing, and Clear Filter */
export function BranchFilterEmptyRow({ columnCount }: { columnCount: number }) {
  const filter = useBranchFilter()
  return (
    <tr data-testid="branch-filter-empty">
      <td colSpan={columnCount} className="px-(--bd-empty-x) py-4">
        <div className="flex items-center gap-3 text-(length:--bd-row-name-text) text-muted-foreground">
          <span className="min-w-0 truncate">{formatNoMatch(filter)}</span>
          <Button variant="link" size="xs" className="h-auto px-0" onClick={clearBranchFilter}>
            Clear Filter
          </Button>
        </div>
      </td>
    </tr>
  )
}
