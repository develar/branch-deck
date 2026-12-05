import type { Locator, Page } from "@playwright/test"
import type { Version } from "../../../src/lib/bindings"
import { expect } from "../fixtures/base-test"
import { findBranchRow } from "./branch-helpers"
import type { SyncOverrides, TestRepositoryBuilder } from "./test-repository"
import { resizeReportsDelivered, waitForStepFacts } from "./wait-helpers"

/** The epoch of the view the main window holds, from `data-view-version` (`epoch:seq`) of Sync; undefined without one */
export async function viewEpoch(page: Page): Promise<string | undefined> {
  return (await page.getByTestId("sync-button").getAttribute("data-view-version"))?.split(":")[0]
}

/**
 * Waits until the main window holds another session than the one of `epoch`, the session of `repo` under the prefix
 * `team`, which synced itself as it opened (the repository was synced before): test-branch shows, Sync is idle, the
 * window asked for no sync since `syncs` began recording, and the branch is built under the new prefix
 */
export async function expectTeamSessionSyncedOnOpen(page: Page, repo: TestRepositoryBuilder, epoch: string | undefined, syncs: Record<string, unknown>[]): Promise<void> {
  await expect.poll(() => viewEpoch(page)).not.toBe(epoch)
  await expect(findBranchRow(page, "test-branch")).toBeVisible()
  await expect(page.getByTestId("sync-button")).toBeEnabled()
  expect(syncs).toEqual([])
  expect(await repo.revision("team/virtual/test-branch")).toMatch(/^[0-9a-f]{40}$/)
}

/**
 * Sync branches and wait for specific elements to appear, the sync as long as the test lets it take: a sync of a test
 * repository takes 1 s alone and 7 s at 30 workers (review-plan.spec.ts), so a wait of its own (15 s) failed the setup of
 * a test whose budget had room for it
 * @param waitForSelectors - Optional selectors to wait for after starting sync
 */
export async function syncBranches(page: Page, waitForSelectors?: string[]): Promise<void> {
  // Click sync button to load branches
  const syncButton = page.locator('[data-testid="sync-button"]')

  // Wait for the button to be enabled: the first sync of the page may still run
  await expect(syncButton).toBeEnabled({ timeout: 0 })

  await syncButton.click()

  // If specific selectors are provided, wait for them
  if (waitForSelectors && waitForSelectors.length > 0) {
    // Wait for all specified selectors in parallel
    await Promise.all(
      waitForSelectors.map(selector =>
        page.waitForSelector(selector, { timeout: 0 }).catch(err => {
          console.error(`[Sync] Failed to find selector: ${selector}`, err.message)
          throw err
        }),
      ),
    )
    // what the selectors name comes with the first patches of the sync: the rest moves it until the sync ends
    await expect(syncButton).toBeEnabled({ timeout: 0 })
  } else {
    // Default behavior: wait for sync to complete
    // Wait for sync to complete (button becomes enabled again)
    await expect(syncButton).toBeEnabled({ timeout: 0 })

    // Wait for sync results - look for either branch rows or unassigned commits
    // This replaces the need for an arbitrary timeout as it waits for actual content
    await page.waitForFunction(
      () => {
        const branchRows = document.querySelectorAll('[data-testid="branch-row"]').length
        const unassignedSection = Array.from(document.querySelectorAll("h2")).find(h => h.textContent?.includes("Unassigned Commits"))
        const emptyState = document.querySelector('[data-testid="empty-state-alert"]')
        console.log(
          `[Sync waitForFunction] Branch rows: ${branchRows}, Unassigned section: ${unassignedSection ? "found" : "not found"}, Empty state: ${emptyState ? "found" : "not found"}`,
        )
        return branchRows > 0 || unassignedSection !== null || emptyState !== null
      },
      { timeout: 0 },
    )
  }
}

/**
 * Wait for branches to finish loading
 */
export async function waitForBranchesLoaded(page: Page, timeout = 10000): Promise<void> {
  // Wait for branch rows to appear
  await page.waitForSelector('[data-testid="branch-row"]', { timeout })
}

/**
 * Wait for a specific branch to finish syncing (no progress bar)
 */
export async function waitForBranchSyncComplete(page: Page, branchName: string): Promise<void> {
  const branchRow = page.locator(`[data-testid="branch-row"][data-branch-name="${branchName}"]`)

  // Wait for the branch row to be visible
  await expect(branchRow).toBeVisible()

  // Wait for the progress bar to disappear (sync complete)
  const statusCell = branchRow.locator("td").nth(2) // Third cell is status
  await expect(statusCell.locator('[role="progressbar"]')).not.toBeVisible()

  // Now wait for the status badge to appear and verify it's not "syncing"
  const statusBadge = statusCell.getByTestId("branch-status")
  await expect(statusBadge).toBeVisible()

  // Verify the status is not "syncing" - it should be "created", "updated", etc.
  const statusText = await statusBadge.textContent()
  expect(statusText?.toLowerCase()).not.toBe("syncing")
}

/**
 * Get unassigned commits within the unassigned card
 */
export function getUnassignedCommits(page: Page) {
  // Find the unassigned commits card - it contains "Unassigned Commits" text
  const unassignedCard = page.locator(".overflow-hidden").filter({ hasText: "Unassigned Commits" })

  // Find commits within the unassigned card
  return unassignedCard.locator("[data-row-id]")
}

/** The number of finished syncs; read it before the action that starts the sync to wait for */
export async function finishedSyncCount(page: Page): Promise<number> {
  return Number(await page.locator('[data-testid="sync-button"]').getAttribute("data-sync-count"))
}

/**
 * Wait for a sync that finishes after `finishedSyncCount` returned `previousCount`. Watching the button go disabled
 * and enabled again misses a sync that is over before the first check, which happens under parallel load. The sync
 * takes what the machine lets it (a reword and its sync past 10 s at load 160 on 18 cores, its patches coming all the
 * while), so the wait is the test's, as that of an answer (`nextAnswer`), not a bound of its own
 */
export async function waitForSyncComplete(page: Page, previousCount: number, timeout = 0): Promise<void> {
  const syncButton = page.locator('[data-testid="sync-button"]')
  await expect(syncButton).not.toHaveAttribute("data-sync-count", String(previousCount), { timeout })
  await expect(syncButton).toBeEnabled({ timeout })
}

/**
 * Waits until the branch view stands where what its rows show puts it: the sync after `previousCount` ended (the
 * `finishedSyncCount` read before the action that started it, so a later sync is waited for too, never a count the
 * page already passed), no step and no push waits for a fact (`waitForStepFacts` over the next-step slots and the push
 * tracks: a first push shows once Patronus and GitHub answered whether its landing pushes it), and the observer of the
 * columns reported the frame of the last answer (`resizeReportsDelivered`). What that `ResizeObserver` writes (the
 * widths of the tracks `--bd-track-*`, `data-wide`) and every box it moves is read after it, never at the first row of
 * a running sync, as `syncAndWaitForBranches` returns: while the sync runs a track only widens ("syncing 3/7…"), and a
 * step says "Checking…" until its facts came (docs/design/e2e-testing.md, "Under load"). `heldFacts`: the test holds
 * an answer of the fakes (`holdRemoteAnswers`), so no wait for the facts
 */
export async function waitForBranchLayout(page: Page, previousCount: number, { heldFacts = false }: { heldFacts?: boolean } = {}): Promise<void> {
  await waitForSyncComplete(page, previousCount)
  if (!heldFacts) {
    await waitForStepFacts(page.getByTestId("next-step-slot").or(page.locator("[data-track=push]")))
  }
  await resizeReportsDelivered(page)
}

/**
 * Presses Sync while the syncs of the session are held until `releaseHeldSync` (`sync` of the held answers): the sync
 * runs, its button busy, while the test acts. The count of the finished syncs before it
 */
export async function pressSyncHeld(page: Page, repo: TestRepositoryBuilder): Promise<number> {
  const previousCount = await finishedSyncCount(page)
  await repo.holdRemoteAnswers({ hold: ["sync"] })
  const syncButton = page.getByTestId("sync-button")
  await syncButton.click()
  await expect(syncButton).toHaveAttribute("aria-busy", "true")
  return previousCount
}

/**
 * Releases the sync `pressSyncHeld` held and waits for its end: it is the one sync since `previousCount`, so what the
 * test did meanwhile ran no sync of its own
 */
export async function releaseHeldSync(page: Page, repo: TestRepositoryBuilder, previousCount: number): Promise<void> {
  await repo.holdRemoteAnswers({ release: ["sync"] })
  await waitForSyncComplete(page, previousCount)
  expect(await finishedSyncCount(page)).toBe(previousCount + 1)
}

/**
 * Runs an action that runs a command and then the sync of its result (a move, a rename, an undo), and waits for that
 * sync to finish: what the assertions after it read comes with the sync, and under load the command and the sync
 * together take longer than one assertion waits.
 */
export async function runAndWaitForSync(page: Page, action: () => Promise<unknown>): Promise<void> {
  const previousCount = await finishedSyncCount(page)
  await action()
  await waitForSyncComplete(page, previousCount)
}

/**
 * The `count`-th answer of the page's next `command` (`/invoke/<command>`), however long the test lets it take; ask for it before
 * the action that starts the command. It is the event of one step of a chain of commands, each of which takes seconds
 * under load (Update Project: the fetch, the update, then the sync), so the assertion after it waits only for the page
 * to show the answer, never for the whole chain within its 5 s. A command with a channel (`execute`, a push) answers as
 * a stream of its events with its answer last: the answer is the end of that stream, not its first bytes, so a stream
 * that began before the call (an `execute` that waits for the lock) counts too
 */
export function nextAnswer(page: Page, command: string, count = 1, timeout = 0): Promise<unknown> {
  let answered = 0
  // the request finishes with the last byte of its answer: a stream that began before this call ends after it too
  return page.waitForEvent("requestfinished", { predicate: request => request.url().endsWith(`/invoke/${command}`) && ++answered === count, timeout })
}

/**
 * The answer of the `execute` of an intent of `kinds` (`land`, `createPullRequest`, `rewrite`), however long the test
 * lets it take; ask for it before the release that lets the operation go on. An operation the session admitted behind
 * a held sync, a lock or an update runs its whole chain after the release (the sync, the push, the start or the
 * creation), seconds under load, past the 5 s of a look at its toast or chip; the stream of its `execute` began long
 * before, and ends with its answer. By the kind of its intent, not by count: the `execute` of the update it waited
 * behind answers during that chain too
 */
export function intentAnswer(page: Page, kinds: string | readonly string[]): Promise<unknown> {
  const wanted = typeof kinds === "string" ? [kinds] : kinds
  return page.waitForEvent("requestfinished", {
    predicate: request => request.url().endsWith("/invoke/execute") && wanted.includes((request.postDataJSON() as { intent?: { kind?: string } } | null)?.intent?.kind ?? ""),
    timeout: 0,
  })
}

/** Runs `action`, which starts `command` at the end of a chain of commands, and waits for the answer of that command */
export async function runAndWaitForAnswer(page: Page, command: string, action: () => Promise<unknown>): Promise<void> {
  const answered = nextAnswer(page, command)
  await action()
  await answered
}

/**
 * Presses Update Project with `press` (its button, the menu item, the palette) and waits for the answer of the update
 * (`execute` of the intent `updateProject`), which comes after the fetch of the baseline and brings the state of the
 * button; an applied update answers once the sync the session asked after it ended. `toast`: what the update shows as
 * it ends, before that sync (the toast of an applied update), waited for beside the answer: a toast without an action
 * stays 5 s, and the sync after it takes longer under load, so a look at it after the answer may come too late
 */
export async function runAndWaitForUpdate(page: Page, press: () => Promise<unknown>, toast?: Locator): Promise<void> {
  const answered = nextAnswer(page, "execute")
  await press()
  await Promise.all([answered, toast === undefined ? undefined : expect(toast).toBeVisible({ timeout: 0 })])
}

/**
 * Presses Update Project and waits, however long the test lets it take, until its progress stands at `step` where a
 * hold of the test keeps it (`fetch`: the fetch lock, `waiting`: the repository lock). The update fetches and checks
 * before it waits for the lock, git work of seconds under load (its check lasted past the 5 s of a look in a loaded run)
 */
export async function pressUpdateUntilStep(page: Page, step: "fetch" | "waiting"): Promise<void> {
  await page.getByTestId("update-project-button").click()
  await expect(page.getByTestId("update-progress")).toHaveAttribute("data-step", step, { timeout: 0 })
}

/** Waits until the page listens to `event`: one fired before a lazy page registered its listener is lost */
export async function waitForTauriListener(page: Page, event: string): Promise<void> {
  await expect
    .poll(() => page.evaluate(name => (window as unknown as { __e2eTauriListenerCount: (event: string) => number }).__e2eTauriListenerCount(name), event))
    .toBeGreaterThan(0)
}

/**
 * Fires the Tauri event listeners of the page mock, e.g. `tauri://focus` (the window gained focus, auto-sync listens to
 * it). `label` names the window of the event, for a listener of one window: `tauri://destroyed` of `review`.
 */
export async function emitTauriEvent(page: Page, event: string, payload: unknown = null, label: string | null = null): Promise<void> {
  await page.evaluate(
    ([event, payload, label]) => {
      ;(window as unknown as { __e2eEmitTauriEvent: (event: string, payload: unknown, label: string | null) => void }).__e2eEmitTauriEvent(
        event as string,
        payload,
        label as string | null,
      )
    },
    [event, payload, label] as const,
  )
}

/**
 * Turns "Auto-sync on Focus" on, where a test turned it off (it is on by default), as its item of the File menu does:
 * the native menu sends its new state to the main window
 */
export async function enableAutoSyncOnFocus(page: Page): Promise<void> {
  await emitTauriEvent(page, "auto_sync_on_focus_toggled", true)
}

/** Syncs as the Sync menu item (⌘R) does, also under a dialog, and waits for that sync */
export async function syncFromMenu(page: Page): Promise<void> {
  const syncResponse = page.waitForResponse(response => response.url().endsWith("/invoke/sync"))
  await emitTauriEvent(page, "sync_branches")
  await syncResponse
  await expect(page.locator('[data-testid="sync-button"]')).toBeEnabled()
}

/** What the session answered a gained focus of the window (`set_window_focus`): null when it asked nothing */
export interface FocusAnswer {
  outcome: string
  version: { epoch: number; seq: number }
}

/**
 * Gives the window the focus and waits for what the session answers (`set_window_focus`, which syncs by Auto-sync on
 * Focus and only when what a sync reads changed, a reword behind the app's back) and for its last patch in the page
 */
export async function focusWindow(page: Page): Promise<FocusAnswer | null> {
  const answer = (await focusWindowAnswer(page)) as FocusAnswer | null
  if (answer !== null) {
    await waitForViewVersion(page, answer.version)
  }
  return answer
}

/**
 * Gives the window the focus and answers the error the session refused it with: a focus after a sync that failed or
 * waited for git, which finds what that sync read, answers its error without a run
 */
export async function focusWindowRefused(page: Page): Promise<{ code: string; message: string }> {
  const answer = (await focusWindowAnswer(page)) as { status?: string; error?: { code: string; message: string } } | null
  expect(answer?.status).toBe("error")
  return answer!.error!
}

/** Gives the window the focus and answers the body of the session's answer to it (`set_window_focus`) */
async function focusWindowAnswer(page: Page): Promise<unknown> {
  const focusResponse = page.waitForResponse(response => response.url().endsWith("/invoke/set_window_focus") && (response.request().postDataJSON() as { focused: boolean }).focused)
  await emitTauriEvent(page, "tauri://focus")
  return (await focusResponse).json()
}

/**
 * The first view of the session of the page's repository (`data-view-version` of Sync), however long the open of the
 * session takes: the first wave of a loaded run (14 cold workers, a load of 60 to 100) got it 5 to 15 s after its
 * subscription, past the 5 s of a look at what it shows (the base-test diagnostics time it)
 */
export async function waitForSessionView(page: Page): Promise<void> {
  await expect(page.getByTestId("sync-button")).toHaveAttribute("data-view-version", /\d+:\d+/, { timeout: 0 })
}

/** Waits until the page holds the view of its session at `version` or past it (`data-view-version` of Sync) */
export async function waitForViewVersion(page: Page, version: { epoch: number; seq: number }): Promise<void> {
  const syncButton = page.locator('[data-testid="sync-button"]')
  await expect
    .poll(async () => {
      const shown = await syncButton.getAttribute("data-view-version")
      if (shown === null) {
        return false
      }
      const [epoch, seq] = shown.split(":").map(Number)
      return epoch !== version.epoch || seq! >= version.seq
    })
    .toBe(true)
  await expect(syncButton).toBeEnabled()
}

/**
 * The session of `repo` committed its last sync and derived over it the view of its robots and their landing needs, and
 * the page holds that view: the patches a sync sends after its end (the landing needs of the tips it moved, for which
 * every next step waits meanwhile) came. The view as the server has it (`get_snapshot` in the app of the repository,
 * outside the page)
 */
export async function waitForSettledSession(page: Page, repo: TestRepositoryBuilder): Promise<void> {
  let settled: Version | null = null
  await expect
    .poll(async () => {
      const view = await repo.sessionView()
      const fresh = view !== null && !view.cached && view.patronus.state.kind === "fresh" && view.patronus.landingNeeds.kind === "fresh"
      settled = fresh ? view.version : null
      return fresh
    })
    .toBe(true)
  await waitForViewVersion(page, settled!)
}

/**
 * Moves the clock of the sessions of `repo` by `ms` (`advanceBackendClock`), with `focus` a focus of that window after
 * it (`focusWindow`, which paces the next move by the session's answer), again after each look, until `done` holds,
 * however long the test lets it take: never one move and a 5 s look. A move right after an answer of a fake comes
 * before the session ended what it read: a fake answers (and counts the call) before the session applies the answer,
 * seconds later under load, and the session counts the age of a list, which a poll or a focus waits for, from the end
 * of the list, past a move made before, and takes a focus into a list in flight; then one move asks nothing.
 * `asked`, the calls of the fake the move is for: once they grew since the last move, the answer is on its way and the
 * clock moves no more. `done` is a state the move brings (a count past the one before it, not "more than one"): one that
 * holds already moves nothing
 */
export async function moveClockUntil(
  repo: TestRepositoryBuilder,
  ms: number,
  done: () => Promise<boolean>,
  { focus, asked }: { focus?: Page; asked?: () => Promise<number> } = {},
): Promise<void> {
  // the calls at the last move, before the first none
  let calls: number | null = null
  await expect
    .poll(
      async () => {
        if (await done()) {
          return true
        }
        if (asked !== undefined) {
          const now = await asked()
          if (calls !== null && now > calls) {
            return false
          }
          calls = now
        }
        await repo.advanceBackendClock(ms)
        if (focus !== undefined) {
          await focusWindow(focus)
        }
        return done()
      },
      { timeout: 0 },
    )
    .toBe(true)
}

/** Gives the window the focus and waits for the sync it starts, which a focus starts only when what a sync reads changed */
export async function syncOnWindowFocus(page: Page): Promise<void> {
  const answer = await focusWindow(page)
  expect(answer?.outcome).toBe("synced")
}

/** What the next sync reports of `branch`: on the remote as it is (`SyncOverrides.remote`) */
export function pushedRemote(branch: string): SyncOverrides {
  return { remote: { [branch]: { remoteExists: true, unpushedCommits: [], myUnpushedCount: 0, commitsBehind: 0, fastForward: true } } }
}

/** What the next sync reports of `branch`: on the remote, which lacks only the newest of the commits the sync found unpushed */
export function oneCommitUnpushedRemote(branch: string): SyncOverrides {
  return { remote: { [branch]: { remoteExists: true, keepUnpushed: 1, myUnpushedCount: 1, commitsBehind: 0, fastForward: true } } }
}
