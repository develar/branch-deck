import { Activity as KeepMounted, lazy, Suspense, useEffect, useLayoutEffect, useRef, useState } from "react"
import pDebounce from "p-debounce"
import { useDefaultLayout } from "react-resizable-panels"
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable"
import { BranchCreator } from "@/components/branch/BranchCreator"
import { DragTargetBar } from "@/components/branch/DragTargetBar"
import { CommandPalette } from "@/components/command-palette/CommandPalette"
import { Container } from "@/components/layout/Container"
import { ActivityPanel } from "@/components/repository/ActivityPanel"
import { ConfigurationHeader } from "@/components/repository/ConfigurationHeader"
import { DockStatus } from "@/components/repository/DockStatus"
import { ACTIVITY_PANEL_MIN_WIDTH, useActivityPanel } from "@/hooks/useActivityPanel"
import { useActivityWindowLink } from "@/hooks/useActivityWindowLink"
import { useAppCommand } from "@/hooks/useAppCommand"
import { useAutoUpdate } from "@/hooks/useAutoUpdate"
import { useBuildReplaced } from "@/hooks/useBuildReplaced"
import { KeptViewContext } from "@/hooks/useCloseWhenViewHides"
import { useInstallAgentCli } from "@/hooks/useInstallAgentCli"
import { useMenuSync } from "@/hooks/useMenuSync"
import { useRepositoryConfigChanges } from "@/hooks/useRepositoryConfigChanges"
import { useRevealBranchEvent } from "@/hooks/useRevealBranchEvent"
import { useReviewRuns } from "@/hooks/useReviewRuns"
import { useReviewStatusRefresh } from "@/hooks/useReviewStatusRefresh"
import { useSyncOnOpen } from "@/hooks/useSyncOnOpen"
import { useWindowFocus } from "@/hooks/useWindowFocus"
import { notifyError } from "@/lib/errors"
import type { SettingsNotSavedMessage } from "@/lib/settings-close"
import { SETTINGS_WINDOW, SETTINGS_WINDOW_SIZE } from "@/lib/settings-window"
import type { SettingsTarget } from "@/lib/settings-window"
import { showToast } from "@/lib/toast-message"
import { openSubWindow } from "@/lib/window-management"
import { MIN_ISLANDS_WIDTH } from "@/lib/zoom"
import { tellReadFailures } from "@/model/auth-facts"
import { setSessionWindowFocus } from "@/model/store"
import { useCreatePullRequestBranch } from "@/stores/create-pull-request-dialog"
import { useDiskUsageDialogOpen } from "@/stores/disk-usage-dialog"
import { mainViewStore, showMainView, useMainView } from "@/stores/main-view"
import { useOnboardingTracking } from "@/stores/onboarding"
import { useSetupTracking } from "@/stores/setup"
import { useDeniedRequests } from "@/stores/unattended"

/**
 * The focus of the main window, told to the session of its repository when the window gains and loses it (the last
 * state of a quick succession only): Rust decides whether a focus syncs, by Auto-sync on Focus (on by default) and only
 * when what a sync reads changed since its last sync; during a sync, it checks once after it
 */
const debouncedWindowFocus = pDebounce((focused: boolean) => setSessionWindowFocus(focused), 100)

/** Opens the Settings window, or brings it to the front at `target` */
function openSettingsWindow(target: SettingsTarget): void {
  openSubWindow({ windowId: SETTINGS_WINDOW, url: "/settings", title: "Settings", width: SETTINGS_WINDOW_SIZE.width, height: SETTINGS_WINDOW_SIZE.height, data: target }).catch(
    (error: unknown) => notifyError("Cannot open Settings", error),
  )
}

// the statistics and their charts (Recharts): loaded the first time Landing shows, then kept mounted
const LandingView = lazy(() => import("@/components/landing/LandingView").then(it => ({ default: it.LandingView })))
const ReviewsView = lazy(() => import("@/components/reviews/ReviewsView").then(it => ({ default: it.ReviewsView })))
const OverviewView = lazy(() => import("@/components/landing/OverviewView").then(it => ({ default: it.OverviewView })))

// loaded on the first open, then kept mounted (a dialog animates and returns the focus when it closes)
const CreatePullRequestDialog = lazy(() => import("@/components/branch/CreatePullRequestDialog").then(it => ({ default: it.CreatePullRequestDialog })))
const DiskUsageDialog = lazy(() => import("@/components/disk/DiskUsageDialog").then(it => ({ default: it.DiskUsageDialog })))
const DeniedRequestsDialog = lazy(() => import("@/components/unattended/DeniedRequestsDialog").then(it => ({ default: it.DeniedRequestsDialog })))

/** The width of the Activity side panel until its divider is dragged: the search and a line of an entry */
const ACTIVITY_PANEL_WIDTH = "24rem"

/**
 * The views keep what the user left (`openspec/specs/repository/main-views/spec.md`): each stays mounted (React's `Activity`, here
 * `KeepMounted`), so the rows, their forms and their selection live on; the scroll position and the focused element of
 * the branches are kept at the switch and given back on the return, as `display: none` drops the focus. The focus moves
 * into a view only when it was inside the one that hid, so a click on the switcher keeps it on the switcher. WebKit
 * drops the focus of a hidden element only at a later layout, so until then the keys of the window went to it (P to the
 * row of a hidden push button): a focus the switch hid (in the view or in one of its popups, which close with it) goes
 * to the heading of the view that shows, or nowhere until the heading of a view loaded for its first show takes it.
 */
function useKeptViewPlace() {
  const view = useMainView()
  const branches = useRef<HTMLElement>(null)
  const reviews = useRef<HTMLElement>(null)
  const reviewsHeading = useRef<HTMLHeadingElement>(null)
  const landing = useRef<HTMLElement>(null)
  const landingHeading = useRef<HTMLHeadingElement>(null)
  const overview = useRef<HTMLElement>(null)
  const overviewHeading = useRef<HTMLHeadingElement>(null)
  const kept = useRef<{ element: HTMLElement | null; scrollTop: number; moveFocus: boolean }>({ element: null, scrollTop: 0, moveFocus: false })
  // at the switch, before React hides the view: what the user leaves
  useEffect(
    () =>
      mainViewStore.subscribe((state, previous) => {
        if (state.view === previous.view) {
          return
        }
        const active = document.activeElement instanceof HTMLElement && document.activeElement !== document.body ? document.activeElement : null
        const left = { branches, reviews, landing, overview }[previous.view].current
        const moveFocus = active === null || (left?.contains(active) ?? false)
        if (previous.view === "branches") {
          kept.current = { element: moveFocus ? active : kept.current.element, scrollTop: branches.current?.scrollTop ?? 0, moveFocus }
        } else {
          kept.current = { ...kept.current, moveFocus }
        }
      }),
    [],
  )
  const isFirst = useRef(true)
  useLayoutEffect(() => {
    if (isFirst.current) {
      isFirst.current = false
      return
    }
    const active = document.activeElement
    // laid out now: an element of the view that hid has no box
    const hidden = active instanceof HTMLElement && active !== document.body && active.getClientRects().length === 0 ? active : null
    if (view === "branches") {
      if (branches.current !== null) {
        branches.current.scrollTop = kept.current.scrollTop
      }
      if (kept.current.moveFocus && kept.current.element?.isConnected === true) {
        kept.current.element.focus({ preventScroll: true })
      } else {
        hidden?.blur()
      }
    } else if (kept.current.moveFocus || hidden !== null) {
      const heading = { reviews: reviewsHeading, landing: landingHeading, overview: overviewHeading }[view].current
      if (heading === null) {
        hidden?.blur()
      } else {
        heading.focus({ preventScroll: true })
      }
    }
  }, [view])
  return { view, branches, reviews, reviewsHeading, landing, landingHeading, overview, overviewHeading }
}

/**
 * The main window: the toolbar on the canvas, then the islands in their own scroller, so the toolbar stays where the
 * title bar is and a row scrolled into view never lands under it; beside them the Activity side panel, an island of its
 * own with its divider, where the window has room for it.
 */
export function IndexPage() {
  // the repository of the window, its sync when the window opens it, and its review status: whichever view shows
  useReviewStatusRefresh()
  useSyncOnOpen()
  useOnboardingTracking()
  // a failed read of the sign-ins, told once per failure with Retry, which has the session read its fact `auth` again
  useEffect(() => tellReadFailures(), [])
  // "Auto-sync on Focus": the item of the native menu, and the sync when the window gets the focus
  useMenuSync()
  // the session checks what a sync reads (a `git config` of the prefix too) and answers `prefix_changed` when the
  // window must subscribe again (`src/model/store.ts`)
  useWindowFocus(
    () => void debouncedWindowFocus(true),
    () => void debouncedWindowFocus(false),
  )
  // "Settings…" (⌘,) of every window and the buttons that open a page of it: only this window opens it, with the
  // current settings as its snapshot
  useAppCommand<SettingsTarget | null>("open_settings", target => openSettingsWindow(target ?? {}))
  // a save of a field the close of Settings did not finish: the toast outlives the window, Open Settings on the field; a
  // failure as an error, a write still without an answer as progress, as Rust may still apply it
  useAppCommand<SettingsNotSavedMessage>("settings_not_saved", ({ kind, title, description, target }) => {
    const action = { children: "Open Settings", onClick: () => openSettingsWindow(target) }
    if (kind === "failed") {
      notifyError(title, description, action)
    } else {
      showToast({ type: "info", title, description, action })
    }
  })
  // a write of Settings → Repository: the sync, the branch prefix, the pull requests it changes
  useRepositoryConfigChanges()
  // startup update check and the "Check for Updates…" menu item
  useAutoUpdate()
  // the "Install Agent CLI…" menu item
  useInstallAgentCli()
  // the Setup dot: the main window also reads the CLIs now and then
  useSetupTracking({ readTools: true })
  // the review window: the actions it asks to run at the rows of their subjects (the forms of a row)
  useReviewRuns()
  // Show in Branch Deck of a notification of the IDE
  useRevealBranchEvent()
  // Restart to Update of a binary replaced while the app runs
  useBuildReplaced()
  // "Activity" of every window: the log of the selected repository in the side panel, or in its window, and what the
  // window asks for
  const area = useRef<HTMLDivElement>(null)
  const isActivityPanelShown = useActivityPanel(area)
  const { defaultLayout, onLayoutChanged } = useDefaultLayout({ id: "activity-panel", storage: localStorage, onlySaveAfterUserInteractions: true })
  useActivityWindowLink()
  // Branches · Reviews · Landing · Overview (⌘1 to ⌘4): the native View menu, ☰ and its keys, the palette
  const { view, branches, reviews, reviewsHeading, landing, landingHeading, overview, overviewHeading } = useKeptViewPlace()
  const [isLandingLoaded, setLandingLoaded] = useState(false)
  if (view === "landing" && !isLandingLoaded) {
    setLandingLoaded(true)
  }
  const [isReviewsLoaded, setReviewsLoaded] = useState(false)
  if (view === "reviews" && !isReviewsLoaded) {
    setReviewsLoaded(true)
  }
  const [isOverviewLoaded, setOverviewLoaded] = useState(false)
  if (view === "overview" && !isOverviewLoaded) {
    setOverviewLoaded(true)
  }
  useAppCommand("show_branches", () => showMainView("branches"))
  useAppCommand("show_reviews", () => showMainView("reviews"))
  useAppCommand("show_landing", () => showMainView("landing"))
  useAppCommand("show_overview", () => showMainView("overview"))
  // "Create Pull Request…" of a branch (the review window mounts the same dialog in its own window)
  const createPullRequestOpen = useCreatePullRequestBranch() !== null
  const [isCreatePullRequestLoaded, setCreatePullRequestLoaded] = useState(false)
  if (createPullRequestOpen && !isCreatePullRequestLoaded) {
    setCreatePullRequestLoaded(true)
  }
  // "Show Disk Usage…" of the palette
  const diskUsageOpen = useDiskUsageDialogOpen()
  const [isDiskUsageLoaded, setDiskUsageLoaded] = useState(false)
  if (diskUsageOpen && !isDiskUsageLoaded) {
    setDiskUsageLoaded(true)
  }
  // "Show Denied Requests…" of the toast of Unattended Mode turned off
  const deniedRequestsOpen = useDeniedRequests() !== null
  const [isDeniedRequestsLoaded, setDeniedRequestsLoaded] = useState(false)
  if (deniedRequestsOpen && !isDeniedRequestsLoaded) {
    setDeniedRequestsLoaded(true)
  }
  return (
    <div className="flex h-dvh flex-col" data-testid="app-container">
      <ConfigurationHeader />
      {/* the running robots and what needs the user, in the Dock */}
      <DockStatus />
      <div ref={area} className="min-h-0 flex-1">
        <ResizablePanelGroup orientation="horizontal" defaultLayout={isActivityPanelShown ? defaultLayout : undefined} onLayoutChanged={onLayoutChanged}>
          <ResizablePanel id="main" minSize={`${MIN_ISLANDS_WIDTH}px`}>
            {/* each view in its own scroller, each kept mounted (`useKeptViewPlace`) */}
            <KeepMounted mode={view === "branches" ? "visible" : "hidden"}>
              <KeptViewContext value="branches">
                <main ref={branches} className="h-full overflow-y-auto bg-view" data-testid="branches-view">
                  <Container>
                    <BranchCreator />
                  </Container>
                  {/* after the content, out of its gaps: its room at the end moves no row */}
                  <DragTargetBar />
                </main>
              </KeptViewContext>
            </KeepMounted>
            <KeepMounted mode={view === "reviews" ? "visible" : "hidden"}>
              <KeptViewContext value="reviews">
                <main ref={reviews} className="h-full overflow-y-auto bg-view">
                  <Container>
                    {isReviewsLoaded && (
                      <Suspense fallback={null}>
                        <ReviewsView visible={view === "reviews"} headingRef={reviewsHeading} />
                      </Suspense>
                    )}
                  </Container>
                </main>
              </KeptViewContext>
            </KeepMounted>
            <KeepMounted mode={view === "landing" ? "visible" : "hidden"}>
              <KeptViewContext value="landing">
                <main ref={landing} className="h-full overflow-y-auto bg-view">
                  <Container>
                    {isLandingLoaded && (
                      <Suspense fallback={null}>
                        <LandingView visible={view === "landing"} headingRef={landingHeading} />
                      </Suspense>
                    )}
                  </Container>
                </main>
              </KeptViewContext>
            </KeepMounted>
            <KeepMounted mode={view === "overview" ? "visible" : "hidden"}>
              <KeptViewContext value="overview">
                <main ref={overview} className="h-full overflow-y-auto bg-view">
                  <Container>
                    {isOverviewLoaded && (
                      <Suspense fallback={null}>
                        <OverviewView visible={view === "overview"} headingRef={overviewHeading} />
                      </Suspense>
                    )}
                  </Container>
                </main>
              </KeptViewContext>
            </KeepMounted>
          </ResizablePanel>
          {isActivityPanelShown && (
            <>
              {/* the gap between the islands in the classic look, a hairline in the IDE look */}
              <ResizableHandle className="w-(--bd-island-gap) bg-island-gap" />
              <ResizablePanel id="activity" defaultSize={ACTIVITY_PANEL_WIDTH} minSize={`${ACTIVITY_PANEL_MIN_WIDTH}px`} maxSize="50">
                <div className="h-full pr-(--bd-canvas-x) pb-(--bd-canvas-bottom)">
                  <ActivityPanel />
                </div>
              </ResizablePanel>
            </>
          )}
        </ResizablePanelGroup>
      </div>
      <CommandPalette />
      <Suspense fallback={null}>{isCreatePullRequestLoaded && <CreatePullRequestDialog />}</Suspense>
      <Suspense fallback={null}>{isDiskUsageLoaded && <DiskUsageDialog />}</Suspense>
      <Suspense fallback={null}>{isDeniedRequestsLoaded && <DeniedRequestsDialog />}</Suspense>
    </div>
  )
}
