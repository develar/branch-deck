import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { RefreshIcon } from "@/components/shared/PlatformIcons"
import { ShortcutHint } from "@/components/shared/ShortcutHint"
import { useAppCommand } from "@/hooks/useAppCommand"
import { useSyncAvailability } from "@/hooks/useSyncAvailability"
import { useShownLook } from "@/hooks/useTheme"
import { formatKbds } from "@/lib/menu"
import { describeSyncStep } from "@/lib/sync-step"
import { viewVersionKey } from "@/model/store"
import { branchSyncStore, syncBranches, syncIfChanged, useBranchSync, useStaleNeeds } from "@/stores/branch-sync"

const SYNC_KBD = formatKbds(["mod", "r"])

/**
 * Header button of Sync (⌘R), the one indicator of a running sync: its spinner, and its tooltip names the step. A
 * failed sync turns it `destructive` with the error as its tooltip, next to the page alert; an invalid repository or a
 * missing branch prefix disables it with the reason as its tooltip. The menu item (⌘R) does what the button does:
 * nothing it can't, and while a sync runs only a check once it is done. Its label shows in the classic look from 1152px
 * of the header; the IDE look shows the icon alone, as a toolbar of IntelliJ does.
 */
export function SyncButton() {
  const isSyncing = useBranchSync(state => state.isSyncing)
  const syncCount = useBranchSync(state => state.syncCount)
  const viewVersion = useBranchSync(state => viewVersionKey(state.viewVersion))
  const staleNeeds = useStaleNeeds()
  const syncError = useBranchSync(state => state.syncError)
  const syncStep = useBranchSync(state => state.syncStep)
  const { canSync, reason } = useSyncAvailability()
  const labelled = useShownLook() === "classic"

  // "Sync" menu item (⌘R); the store, not the render: the handler is replaced after a render
  useAppCommand("sync_branches", () => {
    if (!canSync) {
      return
    }
    if (branchSyncStore.getState().isSyncing) {
      // a commit elsewhere during a long sync that started before it: synced after it, not lost
      void syncIfChanged()
    } else {
      void syncBranches("manual")
    }
  })

  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            size={labelled ? "sm" : "icon-sm"}
            // a narrow header (its `@container`) keeps the icon alone, as an action of the title bar does (`ActionButton`)
            className={labelled ? "w-7 px-0 has-data-[icon=inline-start]:pl-0 @6xl:w-auto @6xl:px-3 @6xl:has-data-[icon=inline-start]:pl-2" : undefined}
            variant={syncError ? "destructive" : "ghost"}
            aria-label="Sync"
            // a running sync keeps the full colour beside its spinner, as Update does; a repository that can't sync dims it
            disabled={isSyncing || !canSync}
            // the tooltip stays reachable while the button is disabled
            focusableWhenDisabled
            aria-busy={isSyncing || undefined}
            data-testid="sync-button"
            data-sync-count={syncCount}
            // the version of the session's view: a test waits for the patch of a sync by its change
            data-view-version={viewVersion ?? undefined}
            // `stale` while the landing needs of tips a sync moved are computed, the steps on the needs before (no word of
            // the page says it; none else, so the snapshots of the page stay as they were); a test waits for the fresh
            // ones before it reads a step
            data-landing-needs={staleNeeds ? "stale" : undefined}
            onClick={() => void syncBranches("manual")}
          />
        }
      >
        {isSyncing ? (
          <Spinner data-icon={labelled ? "inline-start" : undefined} />
        ) : (
          <RefreshIcon data-icon={labelled ? "inline-start" : undefined} className={syncError ? undefined : "text-icon-foreground"} />
        )}
        {labelled && <span className="sr-only @6xl:not-sr-only">Sync</span>}
      </TooltipTrigger>
      <TooltipContent
        data-testid="sync-tooltip"
        description={reason ?? (isSyncing ? describeSyncStep(syncStep) : `${syncError === null ? "" : `${syncError} · `}Sync branches · Shortcut: ${SYNC_KBD}`)}
      >
        {reason !== null ? (
          reason
        ) : isSyncing ? (
          // the shortcut does nothing while it runs
          describeSyncStep(syncStep)
        ) : syncError ? (
          <div className="flex flex-col gap-0.5">
            <span>{syncError}</span>
            <ShortcutHint kbd={SYNC_KBD} className="opacity-70">
              Sync branches
            </ShortcutHint>
          </div>
        ) : (
          <ShortcutHint kbd={SYNC_KBD}>Sync branches</ShortcutHint>
        )}
      </TooltipContent>
    </Tooltip>
  )
}
