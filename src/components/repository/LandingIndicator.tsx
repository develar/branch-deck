import { cn } from "cn"
import { Button } from "@/components/ui/button"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { RobotRing } from "@/components/branch/RobotProgress"
import { LaneNodeDot } from "@/components/branch/StackLanes"
import { useLandingOverview } from "@/hooks/useLandingOverview"
import type { LandingOverview } from "@/lib/landing-overview"
import { formatLandingTitle, getLandingBarSegments, isLandingOverviewEmpty, landingBarFill } from "@/lib/landing-overview"
import { useBranchSync, useStaleNeeds } from "@/stores/branch-sync"
import { showMainView } from "@/stores/main-view"
import { useSelectedProjectPath, useSelectedRepositoryState } from "@/stores/repository"

/**
 * The header button of the work on its way into master ([Landing Overview](../../../openspec/specs/repository/landing-overview/spec.md)):
 * the node of the most urgent move (in the ring of a running Safe Push), the moves that are the user's, a bar of the
 * work by where it is on its way. Its tooltip says the counts in words; a click shows the Overview view, which has the
 * room of the window. Empty and disabled while nothing is on the way and nothing ran in the
 * last day. As wide whatever the answers say: the place of the count stays at 0 and the bar shows one kind too, so an
 * answer of Patronus or GitHub moves no control of the header. It keeps its place while it has nothing to open: the
 * header stands at its end, so the first item that came (a robot or a pull request from another window or from brd)
 * moved Update and its Stop Waiting from under a still pointer
 */
export function LandingIndicator() {
  const overview = useLandingOverview()
  // the needs of tips a sync moved are computed: the rows keep the nodes of the needs before, so the counts are of that
  // answer, which the button says is being checked again (no word: the number stays where it is)
  const staleNeeds = useStaleNeeds()
  const loadingRows = useIsLoadingRows()
  const title = formatLandingTitle(overview)
  if (isLandingOverviewEmpty(overview)) {
    // the rows of a repository synced before are still to come, or nothing is on the way: the button holds its place
    return <LandingIndicatorPlace busy={loadingRows} label={loadingRows ? "On the way to master: checking…" : title} />
  }
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            variant="ghost"
            size="sm"
            aria-label={title}
            aria-busy={staleNeeds || undefined}
            data-testid="landing-indicator"
            data-landing-needs={staleNeeds ? "stale" : undefined}
            data-urgent={overview.urgent ?? undefined}
            onClick={() => showMainView("overview")}
          />
        }
      >
        <span aria-hidden className="relative flex size-4 items-center justify-center" data-testid="landing-indicator-node">
          {overview.safePushRuns && <RobotRing className="absolute inset-0 size-4 text-primary" />}
          <LaneNodeDot kind={overview.urgent ?? "waiting"} />
        </span>
        {overview.moves > 0 ? (
          <span className="tabular-nums" data-testid="landing-moves">
            {overview.moves}
          </span>
        ) : (
          // the place of one digit: the first move that comes moves nothing
          <span aria-hidden className="invisible tabular-nums">
            0
          </span>
        )}
        <LandingBar overview={overview} />
      </TooltipTrigger>
      <TooltipContent description={false}>{title}</TooltipContent>
    </Tooltip>
  )
}

/**
 * The sync of a repository that had branches the last time hasn't given the rows yet (the table loads where it will be,
 * `BranchTableLoading`): the header button will come
 */
function useIsLoadingRows(): boolean {
  const selected = useSelectedProjectPath()
  const lastBranchCount = useSelectedRepositoryState("lastBranchCount") ?? 0
  return useBranchSync(state => state.branchOrder.length === 0 && state.syncedRepositoryPath !== selected) && lastBranchCount > 0
}

/**
 * The button with nothing to open, while the rows load (`busy`) or nothing is on the way: as wide as it will be. Empty,
 * it shows nothing, its node in its box; the node of the rows that load says that something will come
 */
function LandingIndicatorPlace({ busy, label }: { busy: boolean; label: string }) {
  return (
    <Button variant="ghost" size="sm" disabled aria-busy={busy || undefined} aria-label={label} data-testid={busy ? "landing-indicator-loading" : "landing-indicator-empty"}>
      <span aria-hidden className={cn("relative flex size-4 items-center justify-center", !busy && "invisible")}>
        <LaneNodeDot kind="waiting" />
      </span>
      <span aria-hidden className="invisible tabular-nums">
        0
      </span>
      <span aria-hidden className="h-(--bd-landing-bar-h) w-(--bd-landing-bar-w)" />
    </Button>
  )
}

/**
 * A segment per kind of the work on its way, its width the commits; one kind fills it, nothing on the way leaves it
 * empty. Separate rounded segments in the classic look, one track in the IDE look (a structural swap)
 */
function LandingBar({ overview }: { overview: LandingOverview }) {
  const segments = getLandingBarSegments(overview.onTheWay)
  return (
    <span
      aria-hidden
      className="flex h-(--bd-landing-bar-h) w-(--bd-landing-bar-w) gap-(--bd-landing-bar-gap) overflow-hidden ide:rounded-full ide:bg-muted"
      data-testid="landing-bar"
    >
      {segments.map(segment => (
        <span
          key={segment.kind}
          data-kind={segment.kind}
          className={cn("h-full min-w-0.5 basis-0 not-ide:rounded-sm", landingBarFill(segment.kind))}
          style={{ flexGrow: segment.weight }}
        />
      ))}
    </span>
  )
}
