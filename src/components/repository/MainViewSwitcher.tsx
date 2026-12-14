import { Kbd, KbdGroup } from "@/components/ui/kbd"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { useShownLook } from "@/hooks/useTheme"
import { formatKbds, kbdLabel } from "@/lib/menu"
import { useBranchSync } from "@/stores/branch-sync"
import type { MainView } from "@/stores/main-view"
import { MAIN_VIEWS, showMainView, useMainView } from "@/stores/main-view"

/** The underline tabs of a tool window of IntelliJ, the views in the IDE look */
const TAB_GROUP = "flex h-full shrink-0 items-stretch gap-0.5 rounded-none border-0 bg-transparent p-0"
const TAB =
  "relative h-full rounded-none border-0 bg-transparent px-2.5 text-[13px] font-normal text-muted-foreground shadow-none hover:bg-action-hover hover:text-foreground aria-pressed:bg-transparent aria-pressed:font-medium aria-pressed:text-foreground aria-pressed:after:absolute aria-pressed:after:inset-x-1 aria-pressed:after:bottom-0 aria-pressed:after:h-[2.5px] aria-pressed:after:rounded-t-[2px] aria-pressed:after:bg-primary data-[state=on]:bg-transparent data-[state=on]:font-medium data-[state=on]:text-foreground data-[state=on]:after:absolute data-[state=on]:after:inset-x-1 data-[state=on]:after:bottom-0 data-[state=on]:after:h-[2.5px] data-[state=on]:after:rounded-t-[2px] data-[state=on]:after:bg-primary"

/**
 * Branches · Reviews · Landing · Overview in the header strip (`openspec/specs/repository/main-views/spec.md`), one
 * `ToggleGroup` (`aria-pressed`, roving arrow keys): one outlined row of pills in the classic look, the underline tabs of
 * a tool window of IntelliJ in the IDE look (a structural swap, docs/design/ui-theme.md "Looks"). Shows the branch count
 * beside `Branches` and collapses labels to icons on narrow header containers (`< @lg`) so minimum-width toolbars never
 * crowd or shift when async Patronus/GitHub answers arrive.
 */
export function MainViewSwitcher() {
  const view = useMainView()
  const branchCount = useBranchSync(state => state.branchOrder.length)
  const tabs = useShownLook() === "ide"

  return (
    <ToggleGroup
      aria-label="View"
      variant={tabs ? "default" : "outline"}
      size="sm"
      spacing={0}
      value={[view]}
      onValueChange={next => {
        const chosen = next.find(it => it !== view)
        if (chosen !== undefined) {
          showMainView(chosen as MainView)
        }
      }}
      className={tabs ? TAB_GROUP : "shrink-0"}
      data-testid="main-view-switcher"
    >
      {MAIN_VIEWS.map(entry => {
        const count = entry.view === "branches" ? branchCount : 0
        return (
          <Tooltip key={entry.view}>
            <TooltipTrigger render={<ToggleGroupItem value={entry.view} aria-label={entry.label} data-testid={`main-view-${entry.view}`} className={tabs ? TAB : undefined} />}>
              {/* a pill keeps its icon beside the name, a tab shows the icon only in place of the name */}
              <entry.icon data-icon="inline-start" className={tabs ? "@lg:hidden" : undefined} />
              <span className="hidden items-center gap-1.5 @lg:inline-flex">
                <span>{entry.label}</span>
                {count > 0 && <span className="text-xs font-normal text-muted-foreground tabular-nums">{count}</span>}
              </span>
            </TooltipTrigger>
            <TooltipContent description={entry.kbds === undefined ? false : `Shortcut: ${formatKbds(entry.kbds)}`}>
              <span className="flex items-center gap-1.5">
                {entry.label}
                {entry.kbds !== undefined && (
                  <KbdGroup>
                    {entry.kbds.map(kbd => (
                      <Kbd key={kbd}>{kbdLabel(kbd)}</Kbd>
                    ))}
                  </KbdGroup>
                )}
              </span>
            </TooltipContent>
          </Tooltip>
        )
      })}
    </ToggleGroup>
  )
}
