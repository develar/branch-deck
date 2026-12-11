import { lazy, Suspense, useState } from "react"
import { cn } from "cn"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { PatronusChip } from "@/components/branch/PatronusChip"
import { PullRequestChip } from "@/components/branch/PullRequestChip"
import { ActivityButton } from "@/components/repository/ActivityButton"
import { LandingIndicator } from "@/components/repository/LandingIndicator"
import { MainMenuButton } from "@/components/repository/MainMenuButton"
import { MainViewSwitcher } from "@/components/repository/MainViewSwitcher"
import { PatronusStatusLine } from "@/components/repository/PatronusStatusLine"
import { PullRequestStatusLine } from "@/components/repository/PullRequestStatusLine"
import { RepositorySelector } from "@/components/repository/RepositorySelector"
import { SettingsButton } from "@/components/repository/SettingsButton"
import { SyncButton } from "@/components/repository/SyncButton"
import { UnattendedModeButton } from "@/components/repository/UnattendedModeButton"
import { UpdateProjectButton, UpdateStateLine } from "@/components/repository/UpdateProjectButton"
import { RelativeTime } from "@/components/shared/RelativeTime"
import { WindowTitleBar } from "@/components/shared/WindowTitleBar"
import { useAppCommand } from "@/hooks/useAppCommand"
import { useHasFilterBar } from "@/hooks/useBranchFilter"
import { readsLater } from "@/lib/time"
import { hasCustomTitleBar } from "@/lib/title-bar"
import { useBranchSync } from "@/stores/branch-sync"
import { useRepository, useSelectedProjectPath, useSelectedRepositoryState } from "@/stores/repository"
import { useAppSettings } from "@/stores/settings/appSettings"
import { closeRefusedUpdate, runUpdateProject, useRefusedUpdate } from "@/stores/update-project"

const UpdateBlockedDialog = lazy(() => import("@/components/repository/UpdateBlockedDialog").then(it => ({ default: it.UpdateBlockedDialog })))

/** The review status of a branch in the landing overview: its pull request and its Patronus robot (the shield only) */
function renderReviewChips(branchName: string) {
  return (
    <>
      <PullRequestChip branchName={branchName} />
      <PatronusChip branchName={branchName} compact />
    </>
  )
}

/** The toolbar of the main window, its title bar (`WindowTitleBar`) */
export function ConfigurationHeader() {
  const isSyncing = useBranchSync(state => state.isSyncing)
  const branchCount = useBranchSync(state => state.branchOrder.length)
  const hasFilterBar = useHasFilterBar(branchCount)
  const pathValidation = useRepository(state => state.pathValidation)
  const hasSelectedProject = useSelectedProjectPath() !== undefined
  const lastSyncTime = useSelectedRepositoryState("lastSyncTime")
  const refusedUpdate = useRefusedUpdate()
  const unattended = useAppSettings(state => state.unattended)
  // mounted on the first refusal and kept, so the dialog animates and returns the focus when it closes
  const [isRefusedDialogMounted, setRefusedDialogMounted] = useState(false)
  if (refusedUpdate !== null && !isRefusedDialogMounted) {
    setRefusedDialogMounted(true)
  }
  // the menu item Update Project (⌘T); for a local baseline the update says there is nothing to update from
  useAppCommand("update_project", () => {
    if (pathValidation.valid) {
      void runUpdateProject()
    }
  })

  return (
    <>
      <WindowTitleBar
        data-testid="configuration-header"
        end={
          // actions: incoming and the way into master together, separated by an IDE toolbar divider from sync status and
          // utility icons (Sync, Activity, Unattended, Settings)
          <>
            {pathValidation.valid && (
              // hidden while empty: an empty flex item would still take a gap
              <div className="flex items-center gap-1 empty:hidden">
                <UpdateProjectButton />
                {/* of the selected repository, as Activity: the Welcome screen has no work on its way */}
                {hasSelectedProject && (
                  <LandingIndicator
                    renderPullRequest={renderReviewChips}
                    footer={
                      <>
                        <UpdateStateLine />
                        <PullRequestStatusLine />
                        <PatronusStatusLine />
                      </>
                    }
                  />
                )}
              </div>
            )}
            {pathValidation.valid && hasSelectedProject && <span aria-hidden className="mx-0.5 h-4 w-px shrink-0 bg-divider" />}
            {pathValidation.valid && hasSelectedProject && (
              // stays as it is while a sync runs, so nothing moves: the spinner of Sync next to it says the sync. In the
              // room of its widest text, its digits of one width, so its aging moves nothing either: the repository
              // selector, which gives way on a narrow window, keeps its width from "just now" to "59 minutes ago".
              // The widest text is a pseudo-element under the shown one, so it is no text of the page; `formatRelativeTime`
              // says at most two digits of minutes. Each is one run of text, as one rounds to 1/64 px apart from two.
              // The room is there before the first sync, empty: the header stands at its end, so the time that came with
              // it moved Activity and the landing indicator from under a still pointer. From 768 px of the header (@3xl); while
              // Unattended Mode is on, from 992 px (62rem) between ☰ and the window buttons of a custom title bar: below it
              // there, the mark of the mode beside Settings takes its room, which the minimum window lacks for both
              <span
                className={cn(
                  "hidden px-1 text-xs whitespace-nowrap text-muted-foreground tabular-nums after:invisible after:col-start-1 after:row-start-1 after:content-['Last_synced_00_minutes_ago']",
                  unattended && hasCustomTitleBar ? "@min-[62rem]:grid" : "@3xl:grid",
                )}
              >
                {lastSyncTime && (
                  <span className="col-start-1 row-start-1 justify-self-end" data-testid="last-sync-time">
                    <LastSyncTime lastSyncTime={lastSyncTime} />
                  </span>
                )}
              </span>
            )}
            {/* a failed sync shows as the red Sync with the error in its tooltip, next to the page alert */}
            <SyncButton />
            {/* the log of the selected repository, empty or not */}
            {pathValidation.valid && hasSelectedProject && <ActivityButton />}
            {/* of the app, not of the repository: the mark of the mode while it is on, in every state of the window */}
            <UnattendedModeButton />
            <SettingsButton />
          </>
        }
      >
        {/* the main menu replaces the native menu bar where the row is the title bar on Windows and Linux */}
        {hasCustomTitleBar && <MainMenuButton />}
        {/* repository info: gives way to the actions on a narrow window, the repository selector first. A container of
            its own: the names of the views and the count show where its room holds them beside the selector, whatever
            the title bar takes of the row (the traffic lights, or ☰ and the window buttons) */}
        <div className="@container flex h-full min-w-0 flex-1 items-center gap-2">
          <RepositorySelector disabled={isSyncing} />
          {/* where the user is: the view of the repository (Branches · Reviews · Landing), in the tool window of the IDE too */}
          {hasSelectedProject && pathValidation.valid && (
            <>
              <span aria-hidden className="h-4 w-px shrink-0 bg-divider" />
              <MainViewSwitcher />
            </>
          )}

          {/* the filter bar says it from FILTER_BAR_MIN_BRANCHES on ("All 35") */}
          {hasSelectedProject && branchCount > 0 && !hasFilterBar && pathValidation.valid && (
            <span className="hidden text-xs whitespace-nowrap text-muted-foreground @lg:flex" data-testid="branch-count">
              {branchCount} {branchCount === 1 ? "branch" : "branches"}
            </span>
          )}
        </div>
      </WindowTitleBar>
      {isRefusedDialogMounted && (
        <Suspense fallback={null}>
          <UpdateBlockedDialog check={refusedUpdate} onClose={closeRefusedUpdate} />
        </Suspense>
      )}
    </>
  )
}

/**
 * "Last synced 18 minutes ago", or "Checked just now" once the check of a focus found nothing a sync reads changed since,
 * in any window of the session (`RepositoryView.inputsCheckedAt`): the branches are as current as a sync would make
 * them, which the age of the sync alone hides.
 * A check in the minute of the sync (a focus during the sync of the start checks once after it) says nothing "Last
 * synced just now" does not (`readsLater`)
 */
function LastSyncTime({ lastSyncTime }: { lastSyncTime: number }) {
  const checkedAt = useBranchSync(state => state.inputsCheckedAt)
  if (checkedAt === null || !readsLater(checkedAt, lastSyncTime)) {
    return <RelativeTime time={lastSyncTime} prefix="Last synced " />
  }
  return (
    <Tooltip>
      <TooltipTrigger render={<span />}>
        <RelativeTime time={checkedAt} prefix="Checked " />
      </TooltipTrigger>
      <TooltipContent description="Nothing a sync reads changed since the last sync">
        {"Nothing a sync reads changed since the last sync, "}
        <RelativeTime time={lastSyncTime} />
      </TooltipContent>
    </Tooltip>
  )
}
