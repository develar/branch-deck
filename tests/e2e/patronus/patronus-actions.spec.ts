// @spec openspec/specs/branch/patronus/spec.md
import type { Locator, Page } from "@playwright/test"
import type { PatronusMergeRequest, PatronusProfile, PatronusReviewRequirement, PatronusRobot, PullRequest } from "../../../src/lib/bindings"
import type { ReviewRunRequest } from "../../../src/lib/review-runs"
import { test, expect, expectErrorLog } from "../fixtures/test-fixtures"
import {
  expandBranch,
  expectNothingToPush,
  findBranchRow,
  getBranchCommitRow,
  getLandingNode,
  getMoreButton,
  getPushButton,
  getRowWait,
  pushFromRowMenu,
  verifyBranchState,
  verifyCommitCount,
} from "../helpers/branch-helpers"
import { readClipboard } from "../helpers/clipboard-helpers"
import type { Box } from "../helpers/header-helpers"
import { boxOf } from "../helpers/header-helpers"
import {
  availableRobots,
  missingApprovals,
  passedChecks,
  robot,
  robotChecks,
  robotUrl,
  setupRobots,
  setupRobotsWith,
  startRequest,
  setupApprovalsDismissedByPush,
  willFail,
} from "../helpers/patronus-helpers"
import {
  availablePullRequests,
  createPullRequestDialog,
  getOpenedUrls,
  gitHubRequests,
  gitHubWrites,
  pullRequest,
  repoPath,
  reviewer,
  stepSessionClockUntil,
  unavailablePullRequests,
} from "../helpers/pull-request-helpers"
import { confirmForcePush, expectPushedToRemote, holdRemotePushes, pushedBefore, pushedBranches, pushedToast, remotePushes, virtualBranch } from "../helpers/push-helpers"
import { addRecentProject, switchRepository } from "../helpers/repository-switch-helpers"
import { hoverStatusChip, leaveLandingOverview, openBranchPreview, openLandingOverview, pushBranchFromRow } from "../helpers/review-status-helpers"
import { pressAndExpectReviewOpened } from "../helpers/review-window-helpers"
import { chooseProfile, expectPopoverWithoutReview, openSafePushWithKey, openSafePushWithProfile, popoverStart, safePushPopover, slotSafePush } from "../helpers/safe-push-helpers"
import { clickContextMenuItem, openContextMenu, openSubmenu } from "../helpers/selection-helpers"
import { pressAndExpectSettingsOpened } from "../helpers/settings-helpers"
import type { SetupRepoOptions } from "../helpers/setup-options"
import { getEmittedEvents } from "../helpers/sub-window-helpers"
import {
  emitTauriEvent,
  intentAnswer,
  moveClockUntil,
  nextAnswer,
  pressSyncHeld,
  pressUpdateUntilStep,
  releaseHeldSync,
  runAndWaitForAnswer,
  runAndWaitForSync,
  runAndWaitForUpdate,
  syncFromMenu,
} from "../helpers/sync-helpers"
import type { HeldAnswer, PatronusLog, RemoteCommit, SyncOverrides, TestRepositoryBuilder } from "../helpers/test-repository"
import { closeToast, unfoldToast } from "../helpers/toast-helpers"
import { animationsEnded, expectClosed, holdIntent, recordCommand, recordRewrites, openTooltip, resizeReportsDelivered, waitForStepFacts } from "../helpers/wait-helpers"

// the `issue_links` template: 7 branches, none pushed
/** Whom a push waits for while another process holds the repository lock: here the test server */
const WAITING_FOR_HOLDER = /^Waiting for `[^`]+` \(pid \d+, for \d+ s\)/

const RUNNING = robot("JIRA-456", "running-robot")
const FAILED = robot("ABC-123", "failed-robot", { status: "failure", finishTime: 1704142800 })
/** A Safe Push of JIRA-456 running on a commit the branch moved past */
const OLDER = robot("JIRA-456", "running-robot", { sourceRevision: "older-commit" })

/** The merge profiles Patronus offers on master (`patronusProfiles`) */
const PROFILES: PatronusProfile[] = [
  { id: "broad", name: "Broad Change", description: "All the tests", allowedPushModes: [], skipsReview: null },
  { id: "dry-only", name: "Dry Only", description: null, allowedPushModes: ["dryRun"], skipsReview: null },
]

function chip(page: Page, branchName: string) {
  return findBranchRow(page, branchName).getByTestId("patronus-chip")
}

/** The toast whose text has `text` */
function toastWith(page: Page, text: string): Locator {
  return page.locator("[data-slot=toast]", { hasText: text })
}

/** Push Branch of the More actions menu of `branchName` is disabled, its tooltip `reason`; the menu closed after */
async function expectPushHeldInMenu(page: Page, branchName: string, reason: string) {
  await findBranchRow(page, branchName)
    .getByRole("button", { name: `More actions for ${branchName}` })
    .click()
  const push = page.getByRole("menu", { name: `More actions for ${branchName}` }).getByRole("menuitem", { name: "Push Branch P" })
  await expect(push).toBeDisabled()
  await push.hover()
  await expect(openTooltip(page).filter({ hasText: "is running" })).toHaveText(reason)
  await page.keyboard.press("Escape")
}

/** "Safe Push" of the branch menu (the right-click): a click, which starts at once when there is nothing to say */
async function safePushFromMenu(page: Page, branchName: string) {
  await findBranchRow(page, branchName).click({ button: "right" })
  await page.getByRole("menuitem", { name: "Safe Push S", exact: true }).click()
}

/** The commit someone else pushed onto the remote branch of JIRA-456, which a push of the branch would drop */
const THEIR_COMMIT: RemoteCommit = { subject: "Fix the pool", author: "Ann <ann@example.com>", timestamp: 1704178800, files: { "pool.txt": "pool\n" } }

/**
 * Once the push held at the remote (`holdRemotePushes`) arrived there: what the fake Patronus had done by then (its
 * log), the order of the push and of the cancel, restart or start around it; then the push goes on
 */
async function patronusAtPush(repo: TestRepositoryBuilder, held: Awaited<ReturnType<typeof holdRemotePushes>>): Promise<PatronusLog> {
  await held.arrived()
  const log = await repo.getPatronusLog()
  await held.release()
  return log
}

/** The robots, the cancels and the restarts of the fake's log, and the source branches of its starts */
async function patronusActions(repo: TestRepositoryBuilder) {
  const log = await repo.getPatronusLog()
  return { cancels: log.cancels, restarts: log.restarts, starts: log.starts.map(start => start.sourceBranch) }
}

/** The issue_links repository with `robots` and the profiles; every start goes to the fake, every push to the remote */
async function setupStarts(
  page: Page,
  setupRepo: (template: string, options: SetupRepoOptions) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<unknown>,
  ...robots: PatronusRobot[]
): Promise<TestRepositoryBuilder> {
  return setupStartsWith(page, setupRepo, syncAndWaitForBranches, {}, ...robots)
}

/** `setupStarts` with more `options` of the repository */
async function setupStartsWith(...[page, setupRepo, syncAndWaitForBranches, options, ...robots]: Parameters<typeof setupRobotsWith>): Promise<TestRepositoryBuilder> {
  return setupRobotsWith(page, setupRepo, syncAndWaitForBranches, { patronusProfiles: { profiles: PROFILES }, ...options }, ...robots)
}

/** What the fake did for a start of JIRA-456 that replaces its running robot `OLDER`: canceled it, started a new one */
const REPLACED = { cancels: [OLDER.id], restarts: [], starts: [startRequest("JIRA-456").sourceBranch] }

/** What the next sync reports: the commits of JIRA-456 on its remote branch, rebuilt since on a newer baseline; a start pushes nothing */

/**
 * A Safe Push of an older commit of JIRA-456 runs; the remote branch has its commits, an earlier build of them: the sync
 * rebuilt them since. The commit the remote has
 */
async function setupOlderWithPushedCommits(
  page: Page,
  setupRepo: (template: string, options: SetupRepoOptions) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<unknown>,
): Promise<{ repo: TestRepositoryBuilder; earlier: string }> {
  const repo = await setupRobotsWith(page, setupRepo, syncAndWaitForBranches, {}, OLDER)
  const { "JIRA-456": earlier } = await pushedBefore(page, repo, ["JIRA-456"], { earlierBuild: true })
  return { repo, earlier: earlier! }
}

/** The commit of the remote branch of JIRA-456 */
async function remoteTipOfJira(repo: TestRepositoryBuilder): Promise<string | undefined> {
  return (await repo.getRemoteBranches())[virtualBranch("JIRA-456")]
}

/** The test id of the control at the middle of `box`, where a click left the pointer */
function underThePointer(page: Page, box: { x: number; y: number; width: number; height: number }): Promise<string | null> {
  return page.evaluate(
    ([x, y]) => document.elementFromPoint(x!, y!)?.closest("[data-testid=safe-push-button], [data-testid=cancel-start]")?.getAttribute("data-testid") ?? null,
    [box.x + box.width / 2, box.y + box.height / 2],
  )
}

/** Cancel of the start that runs in the slot of `branchName`, beside its step */
function cancelStart(page: Page, branchName: string): Locator {
  return findBranchRow(page, branchName).getByRole("button", { name: "Cancel", exact: true })
}

/** Whether `point` is in `box` */
function contains(box: { x: number; y: number; width: number; height: number }, point: { x: number; y: number }): boolean {
  return point.x >= box.x && point.x <= box.x + box.width && point.y >= box.y && point.y <= box.y + box.height
}

/**
 * `height` px high, the issue_links repository whose ABC-123 has `FAILED`, which needs review: its card offers Safe Push;
 * Patronus answers `details` of it too
 */
async function setupNeedsReview(
  page: Page,
  setupRepo: Parameters<typeof setupRobots>[1],
  syncAndWaitForBranches: Parameters<typeof setupRobots>[2],
  height: number,
  details: Record<string, unknown> = {},
): Promise<{ repo: TestRepositoryBuilder; robot: Locator }> {
  await page.setViewportSize({ width: 960, height })
  const repo = await setupStarts(page, withMissingApprovals(setupRepo, details), syncAndWaitForBranches, FAILED)
  const robot = chip(page, "ABC-123")
  await expect(robot).toHaveText("Needs review")
  return { repo, robot }
}

/**
 * The robot card hangs from the chip in the Status column, which moves left as Cancel widens the step track of the
 * row: the card followed it 97 px from under the pointer that pressed its Safe Push, and at 700 px closed. Presses Safe
 * Push in the card of ABC-123 (a robot that needs review: its card offers Safe Push) while another holder has the
 * repository lock, its push held at the remote, until Cancel comes in the row and the chip moved: the card held
 * still, the pressed point in Safe Push. The robot chip, the card and its box held
 */
async function pressSafePushInTheRobotCard(
  page: Page,
  setupRepo: Parameters<typeof setupRobots>[1],
  syncAndWaitForBranches: Parameters<typeof setupRobots>[2],
  height: number,
): Promise<{ repo: TestRepositoryBuilder; robot: Locator; card: Locator; held: Box; pushes: Awaited<ReturnType<typeof holdRemotePushes>> }> {
  const { repo, robot } = await setupNeedsReview(page, setupRepo, syncAndWaitForBranches, height)
  const card = await openRobotCard(page, robot)
  const button = card.getByTestId("safe-push-button")
  const chipBefore = await boxOf(robot)
  // the start in the backend: the merge profiles its check reads right before it asks for the repository lock
  const pushes = await holdRemotePushes(repo)
  await repo.holdRemoteAnswers({ hold: ["profiles"] })
  await repo.holdRepositoryLock(true)
  const pressed = await boxOf(button)
  const point = { x: pressed.x + pressed.width / 2, y: pressed.y + pressed.height / 2 }
  // the click rests the pointer on the middle of the button
  await button.click()
  await repo.arrival("profiles")
  await repo.holdRemoteAnswers({ release: ["profiles"] })
  await expect(cancelStart(page, "ABC-123")).toBeVisible()
  await expect(button).toHaveAccessibleName(WAITING_FOR_HOLDER)
  expect((await boxOf(robot)).x, "the chip moved left").toBeLessThan(chipBefore.x)
  expect(contains(await boxOf(button), point), "the press point is in Safe Push").toBe(true)
  return { repo, robot, card, held: await boxOf(card), pushes }
}

/**
 * The robot card of `robot` opened by a hover, as it stands: its open zooms it in; why its robot failed is in it as it
 * opens (the session read it ahead), and the details that come a frame or more later stand past its actions
 */
async function openRobotCard(page: Page, robot: Locator): Promise<Locator> {
  const card = await hoverStatusChip(page, robot, "patronus-popover")
  await animationsEnded(card)
  await expect(card.getByTestId("patronus-problems")).toBeVisible()
  return card
}

/**
 * The card of ABC-123 (a robot that needs review: its card offers Safe Push) opened `height` px high with the details of
 * its robot held (its checks): why it failed stands above Safe Push as the card opens, read ahead, and the card asks
 * Patronus no problems again; the pointer on Safe Push, the checks come past it, and Safe Push keeps its box
 */
async function expectReasonFirstAndSafePushStaysAsRobotDetailsCome(
  page: Page,
  setupRepo: Parameters<typeof setupRobots>[1],
  syncAndWaitForBranches: Parameters<typeof setupRobots>[2],
  placement: CardPlacement,
): Promise<void> {
  const { repo, robot } = await setupNeedsReview(page, setupRepo, syncAndWaitForBranches, placement.height, robotChecks(FAILED.id, [["Fast Tests", "FAILURE"], ...passedChecks(9)]))
  const asked = (await repo.getPatronusLog()).requests.problems
  expect(asked, "the session read why the robot failed ahead").toContain(FAILED.id)
  // the details held: the card opens without them
  await repo.holdRemoteAnswers({ hold: ["robotChecks"] })
  if (placement.side === "clamped-bottom") {
    await shortenToClampAtTheBottom(page, robot)
  }
  const card = await hoverStatusChip(page, robot, "patronus-popover")
  await animationsEnded(card)
  await expectCardPlaced(card, placement)
  await repo.arrival("robotChecks")
  const problems = card.getByTestId("patronus-problems")
  await expect(problems).toHaveText("Changes require review approval")
  await expect(card.getByTestId("patronus-checks")).toHaveCount(0)
  const button = card.getByTestId("safe-push-button")
  // the reason, then what to do about it: not among the details that came late
  await expect(card.getByTestId("patronus-late-details").getByTestId("patronus-problems")).toHaveCount(0)
  expect((await boxOf(problems)).y, "the problems stand above Safe Push").toBeLessThan((await boxOf(button)).y)
  await button.hover()
  const before = await boxOf(button)
  await repo.holdRemoteAnswers({ release: ["robotChecks"] })
  await expect(card.getByTestId("patronus-checks")).toHaveText("1 failing (Fast Tests), 9 passed")
  expect(await boxOf(button)).toEqual(before)
  await expect(card).toBeVisible()
  expect((await repo.getPatronusLog()).requests.problems, "the card asked no problems again").toEqual(asked)
}

/**
 * Where a robot card stands, `height` px high: under its chip, beside it (neither above nor below has the room), beside it
 * shifted against an edge of the window (`clamped`: it hangs by that edge, `data-hang`; 360 px high the top one, as its
 * end aligned with the chip would leave the window), or over it (`over`: the row of the robot at the bottom of the window)
 */
interface CardPlacement {
  readonly height: number
  readonly side: "under" | "beside" | "clamped" | "clamped-bottom" | "over"
}

const UNDER: CardPlacement = { height: 700, side: "under" }
const BESIDE: CardPlacement = { height: 420, side: "beside" }
const CLAMPED: CardPlacement = { height: 360, side: "clamped" }
const OVER: CardPlacement = { height: 700, side: "over" }
/** Opened 700 px high, then the window cut so the card beside its chip is shifted up against its bottom */
const CLAMPED_BOTTOM: CardPlacement = { height: 700, side: "clamped-bottom" }

/**
 * Cuts the window so the card of `chip`, as high as it opens now (measured by an open under the chip), stands beside the
 * chip shifted up against the bottom of the window: neither above nor below the chip has its room, and its start aligned
 * with the chip's top leaves the window by less than its end aligned with the chip's bottom would, so the positioner keeps
 * the start and shifts the card up (the window between the chip's top plus bottom and the chip's top plus the card)
 */
async function shortenToClampAtTheBottom(page: Page, chip: Locator): Promise<void> {
  const card = await hoverStatusChip(page, chip, "patronus-popover")
  await animationsEnded(card)
  const cardHeight = (await boxOf(card)).height
  await page.mouse.move(0, 0)
  await expectClosed(card)
  const { y: top, height } = await boxOf(chip)
  const bottom = top + height
  expect(bottom, "the chip high enough for a card shifted up").toBeLessThan(cardHeight + COLLISION_PADDING)
  await page.setViewportSize({ width: 960, height: Math.floor((top + bottom + top + cardHeight + COLLISION_PADDING) / 2) })
}

/** The gap a positioner keeps between a popup and the edge of the window (`collisionPadding` of Base UI) */
const COLLISION_PADDING = 5

/**
 * The card stands as `placement` says: the side its positioner chose (`data-side`), and the edge it hangs by; a clamped
 * card stands against an edge of the window and hangs by it
 */
async function expectCardPlaced(card: Locator, placement: CardPlacement): Promise<void> {
  const side = await card.getAttribute("data-side")
  const hang = await card.getAttribute("data-hang")
  const box = await boxOf(card)
  const height = card.page().viewportSize()?.height ?? 0
  const where = `${placement.side}: data-side ${side}, data-hang ${hang}, the card at ${JSON.stringify(box)} in a window ${height} px high`
  if (placement.side === "clamped" || placement.side === "clamped-bottom") {
    const atTop = Math.abs(box.y - COLLISION_PADDING) < 1
    const atBottom = Math.abs(box.y + box.height - (height - COLLISION_PADDING)) < 1
    expect(["left", "right"], where).toContain(side)
    expect(atTop || atBottom, `${where}: against an edge of the window`).toBe(true)
    if (placement.side === "clamped-bottom") {
      expect(atBottom, `${where}: against the bottom of the window`).toBe(true)
    }
    expect(hang, where).toBe(atBottom ? "bottom" : "top")
    return
  }
  // beside its chip the card hangs by its top edge, or by its bottom one once aligned by its end
  const expected = {
    under: [["bottom"], ["top"]],
    beside: [
      ["left", "right"],
      ["top", "bottom"],
    ],
    over: [["top"], ["bottom"]],
  } as const
  const [sides, edges] = expected[placement.side]
  expect(sides as readonly string[], where).toContain(side)
  expect(edges as readonly string[], where).toContain(hang)
}

/** The middle of `box`, where a hover rests the pointer */
function middleOf(box: Box): { x: number; y: number } {
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 }
}

/** The branches of the `issue_links` template */
const ISSUE_LINKS_BRANCHES = ["feature-auth", "feature-api", "feature-ui", "feature-db", "feature-docs", "ABC-123", "JIRA-456"]

/**
 * A robot that failed for missing approvals, of pull request #7 or of none (`withPullRequest`), standing as `placement`
 * says, why it failed held at the fake from the start: its card opened while that is still to come, the pointer on its
 * Restart, disabled until then. As the problems come, they and the notice of the review come past the actions, among the
 * late details. A robot of pull request #7 keeps its Restart under the pointer; one without a pull request offers Safe
 * Push instead, in the place of Restart. Over its chip every branch has such a robot, and the card is of the lowest row,
 * the window cut below it
 */
async function expectActionsStayAsTheReasonComesLate(
  page: Page,
  setupRepo: Parameters<typeof setupRobots>[1],
  syncAndWaitForBranches: Parameters<typeof setupRobots>[2],
  placement: CardPlacement,
  withPullRequest: boolean,
): Promise<void> {
  await page.setViewportSize({ width: 960, height: placement.height })
  const pullRequest = withPullRequest ? { pullRequest: { number: 7, url: "https://github.com/acme/monorepo/pull/7" } } : {}
  const branches = placement.side === "over" ? ISSUE_LINKS_BRANCHES : ["ABC-123"]
  const robots = branches.map(branch => robot(branch, branch === "ABC-123" ? FAILED.id : `failed-${branch}`, { status: "failure", finishTime: 1704142800, ...pullRequest }))
  const repo = await setupRepo("issue_links", {
    patronus: availableRobots(...robots),
    patronusProfiles: { profiles: PROFILES },
    patronusDetails: { problems: Object.assign({}, ...robots.map(failed => missingApprovals(failed.id).problems)) },
    remoteAnswers: { hold: ["robotProblems"] },
  })
  await syncAndWaitForBranches()
  let branch = "ABC-123"
  if (placement.side === "over") {
    // expand the first two rows so the compact table puts the lowest row far enough down for the card to open over it
    await expandBranch(page, findBranchRow(page, branches[0]!))
    await expandBranch(page, findBranchRow(page, branches[1]!))
    const rows = await Promise.all(branches.map(async name => ({ name, box: await boxOf(findBranchRow(page, name)) })))
    const lowest = rows.reduce((low, row) => (row.box.y > low.box.y ? row : low))
    branch = lowest.name
    // the room under the row too small for the card, over it enough
    await page.setViewportSize({ width: 960, height: Math.ceil(lowest.box.y + lowest.box.height + 24) })
  }
  const robotChip = chip(page, branch)
  await expect(robotChip).toHaveText("Failed")
  await repo.arrival("robotProblems")
  const card = await hoverStatusChip(page, robotChip, "patronus-popover")
  await animationsEnded(card)
  await expectCardPlaced(card, placement)
  await expect(card.getByTestId("patronus-problems-unknown")).toBeVisible()
  await expect(card.getByTestId("patronus-needs-review")).toHaveCount(0)
  const restart = card.getByRole("button", { name: "Restart Safe Push" })
  await restart.hover()
  const pointer = middleOf(await boxOf(restart))
  await repo.holdRemoteAnswers({ release: ["robotProblems"] })
  const late = card.getByTestId("patronus-late-details")
  await expect(late.getByTestId("patronus-needs-review")).toHaveText(
    withPullRequest ? /^The code owners did not approve the changes in pull request #7\./ : /^The code owners did not approve the changes\. Get their approvals/,
  )
  await expect(late.getByTestId("patronus-problems")).toHaveText("Changes require review approval")
  await expect(robotChip).toHaveText("Needs review")
  if (withPullRequest) {
    expect(contains(await boxOf(restart), pointer), "the pointer is on Restart").toBe(true)
  } else {
    await expect(restart).toHaveCount(0)
    expect(contains(await boxOf(card.getByTestId("safe-push-button")), pointer), "the pointer is on Safe Push, in the place of Restart").toBe(true)
  }
  await expect(card).toBeVisible()
}

/** The pointer leaves the card for its chip: the card stays open and stands where an open of it puts it */
async function expectTheCardByItsChip(page: Page, robot: Locator, card: Locator, held: Box): Promise<void> {
  await expect.poll(async () => (await boxOf(card)).x).not.toBe(held.x)
  await animationsEnded(card)
  const followed = await boxOf(card)
  await page.mouse.move(0, 0)
  await expectClosed(card)
  expect(await boxOf(await openRobotCard(page, robot))).toEqual(followed)
}

/**
 * The Safe Push of JIRA-456 pressed while another process holds the repository lock (`brd pick --follow` of an agent):
 * here the test server, whose record names it; the pushes that reach the backend and the step
 */
async function safePushWhileLocked(page: Page, setupRepo: Parameters<typeof setupRobots>[1], syncAndWaitForBranches: Parameters<typeof setupRobots>[2]) {
  const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
  const executes = await recordCommand(page, "execute")
  await repo.holdRepositoryLock(true)
  const button = slotSafePush(page, "JIRA-456")
  await button.click()
  return { repo, executes, button }
}

/** JIRA-456 shown running, after Patronus got one start of it: `patch` of the default start request */
async function expectJiraStarted(page: Page, repo: TestRepositoryBuilder, patch: Parameters<typeof startRequest>[1] = {}): Promise<void> {
  await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
  expect((await repo.getPatronusLog()).starts).toEqual([startRequest("JIRA-456", patch)])
}

/** Someone landed a change into the master of the remote, which the user's master lacks */
async function landIntoMaster(repo: TestRepositoryBuilder): Promise<void> {
  await repo.commitOnRemote("master", { subject: "Fix the build", author: "Ann <ann@example.com>", timestamp: 1704200000, files: { "build.txt": "fixed\n" } })
}

/** Update Project pressed, then the Safe Push of JIRA-456 while the update is at `step`: both went to the session */
async function safePushDuringUpdate(page: Page, step: "waiting" | "fetch"): Promise<void> {
  const executions = await recordCommand(page, "execute")
  await pressUpdateUntilStep(page, step)
  await slotSafePush(page, "JIRA-456").click()
  await expect.poll(() => executions.map(call => (call.intent as { kind: string }).kind)).toEqual(["updateProject", "land"])
}

/** The source branches of the starts that reached the fake Patronus, in order */
async function startedBranches(repo: TestRepositoryBuilder): Promise<string[]> {
  return (await repo.getPatronusLog()).starts.map(start => start.sourceBranch.replace("refs/heads/user-name/virtual/", ""))
}

/** `setupRepo` with Patronus answering that `FAILED` failed for missing code-owner approvals */
function withMissingApprovals(setupRepo: (template: string, options: SetupRepoOptions) => Promise<TestRepositoryBuilder>, details: Record<string, unknown> = {}) {
  return (template: string, options: SetupRepoOptions) => setupRepo(template, { ...options, patronusDetails: { ...missingApprovals(FAILED.id), ...details } })
}

/** "Create Pull Request…" of the slot of JIRA-456, whose approvals count only in a pull request it doesn't have: its dialog */
async function openCreatePullRequestFromSlot(page: Page): Promise<Locator> {
  const slot = findBranchRow(page, "JIRA-456").getByTestId("next-step-slot")
  await expect(slot).toHaveAttribute("data-step", "createPullRequest")
  await slot.getByRole("button", { name: "Create Pull Request…" }).click()
  return createPullRequestDialog(page)
}

/** Restart Safe Push of the running robot of JIRA-456, from its menu (it pushes first): the one push into a branch whose Safe Push runs */
/**
 * The restart of the running robot of JIRA-456, which pushes first: Patronus canceled it before the push (`atPush`, its
 * log when the push reached the remote), and restarted it after; the remote has the branch
 */
async function expectCancelPushRestart(repo: TestRepositoryBuilder, atPush: PatronusLog): Promise<void> {
  expect(await patronusActions(repo)).toEqual({ cancels: [OLDER.id], restarts: [OLDER.id], starts: [] })
  expect([atPush.cancels, atPush.restarts]).toEqual([[OLDER.id], []])
  await expectPushedToRemote(repo, ["JIRA-456"])
}

async function pushAndRestartFromMenu(page: Page) {
  await findBranchRow(page, "JIRA-456").click({ button: "right" })
  await page.getByRole("menuitem", { name: "Restart Safe Push", exact: true }).click()
}

/**
 * Presses the Restart Safe Push of a robot that runs on an older commit, whose plan cancels it, pushes and restarts it,
 * and waits for the answer of its run (`execute` of the restart): under load the three effects take seconds, more than
 * one assertion's time
 */
async function runAndWaitForRestart(page: Page, press: () => Promise<unknown>): Promise<void> {
  const restarted = nextAnswer(page, "execute")
  await press()
  await restarted
}

/** "Safe Push" of the open branch menu disabled, `reason` on its hover; then its "Patronus ›" opened */
async function expectMenuSafePushRefused(page: Page, reason: string): Promise<void> {
  const safePush = page.getByRole("menuitem", { name: "Safe Push S", exact: true })
  await expect(safePush).toBeDisabled()
  await safePush.hover()
  await expect(openTooltip(page)).toHaveText(reason)
  await openSubmenu(page, "Patronus")
}

test.describe("Patronus actions", () => {
  test("should start a Safe Push from the branch menu, pushing the branch first", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    const held = await holdRemotePushes(repo)
    // the merge profiles the session reads for the start, and the start at Patronus, answer when the test says
    await repo.holdRemoteAnswers({ hold: ["profiles", "start"] })

    // a lone branch, the default checks, no review needed: nothing to say, the click starts
    const button = slotSafePush(page, "JIRA-456")
    const more = getMoreButton(findBranchRow(page, "JIRA-456"))
    await expect(button).toHaveText("Safe Push")
    const rest = { width: (await button.boundingBox())!.width, moreX: (await more.boundingBox())!.x }
    // a step of the start is no wider than the label at rest: nothing moves under the pointer
    const expectInPlace = async () => {
      expect((await button.boundingBox())!.width).toBe(rest.width)
      expect((await more.boundingBox())!.x).toBe(rest.moreX)
    }
    await safePushFromMenu(page, "JIRA-456")
    // the slot's button shows each step of the start: the facts it decides on, the push, the start
    await expect(button).toHaveText("Checking…")
    await expect(button).toHaveAttribute("aria-busy", "true")
    await expectInPlace()
    await repo.holdRemoteAnswers({ release: ["profiles"] })
    // its push as the compact push of a row shows one: the spinner and the percent, the push in its name and hover
    await held.arrived()
    await expect(button).toHaveText(/^\d+%$/)
    await expect(button).toHaveAccessibleName(/^Pushing \d+%$/)
    await expectInPlace()
    // the row offers no push of its own meanwhile: the button of the start is the one indicator of its push
    await expect(getPushButton(findBranchRow(page, "JIRA-456"))).toHaveCount(0)
    await expect(findBranchRow(page, "JIRA-456").getByRole("status")).toHaveCount(1)
    await held.release()
    await expect(button).toHaveText("Starting…")
    await expectInPlace()
    await runAndWaitForAnswer(page, "execute", () => repo.holdRemoteAnswers({ release: ["start"] }))

    await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
    await expectPushedToRemote(repo, ["JIRA-456"])
    expect(await pushedBranches(repo)).toEqual(["JIRA-456"])
    // Patronus got one start of the pushed virtual branch with the default checks
    expect((await repo.getPatronusLog()).starts).toEqual([startRequest("JIRA-456")])
    // it started without the popover
    await expectClosed(safePushPopover(page))

    // the toast names the branch and the target, never the ref the robot runs on, and opens the robot
    const started = toastWith(page, "Safe Push started")
    await expect(started.locator("[data-slot=toast-description]")).toHaveText("JIRA-456 → master")
    // the push is a step of the start: one action, one toast
    await expect(pushedToast(page, "JIRA-456")).toHaveCount(0)
    await expect(page.locator("[data-slot=toast]")).toHaveCount(1)
    await started.getByRole("button", { name: "Open in Patronus" }).click()
    expect(await getOpenedUrls(page)).toEqual([robotUrl("started-1")])

    // a start asked by mistake costs only the robot: the toast cancels it
    await runAndWaitForAnswer(page, "execute", () => started.getByRole("button", { name: "Cancel Safe Push" }).click())
    expect((await repo.getPatronusLog()).cancels).toEqual(["started-1"])
    await expect(started).toHaveCount(0)
    await expect(chip(page, "JIRA-456")).toHaveText("Canceling")
  })

  test("should start the Safe Pushes of two branches pressed one after the other, side by side", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    const executes = await recordCommand(page, "execute")
    // both starts go to the backend, which holds the repository lock only while it freezes each push: the second never
    // waits for the network push of the first, nor is it refused with the app as the holder of the lock
    const started = nextAnswer(page, "execute", 2)
    await slotSafePush(page, "JIRA-456").click()
    await slotSafePush(page, "ABC-123").click()
    // each start is one operation (the checks, the push, the start): its answer, then what it shows
    await started
    await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
    await expect(chip(page, "ABC-123")).toHaveAccessibleName(/^Safe Push: Running, /)
    // the two starts run side by side: either may reach the backend first
    const subjects = executes.map(execute => (execute.intent as { subject: { name: string } }).subject.name)
    expect(subjects).toEqual(expect.arrayContaining(["JIRA-456", "ABC-123"]))
    expect(subjects).toHaveLength(2)
    await expectPushedToRemote(repo, ["ABC-123", "JIRA-456"])
    const starts = (await repo.getPatronusLog()).starts
    expect(starts).toHaveLength(2)
    expect(starts).toEqual(expect.arrayContaining([startRequest("JIRA-456"), startRequest("ABC-123")]))
    await expect(toastWith(page, "Cannot start the Safe Push")).toHaveCount(0)
  })

  test("should wait for another holder of the repository lock as long as it lives, and then start", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const { repo, executes, button } = await safePushWhileLocked(page, setupRepo, syncAndWaitForBranches)
    // the start reached the backend and waits there for the lock, its step busy and named by whom it waits for, told
    // again as the time grows (no bound while the holder lives); Cancel beside it; nothing starts meanwhile
    await expect.poll(() => executes.length).toBe(1)
    await expect(button).toHaveAttribute("aria-busy", "true")
    await expect(button).toHaveAccessibleName(WAITING_FOR_HOLDER)
    await expect(cancelStart(page, "JIRA-456")).toBeVisible()
    expect((await repo.getPatronusLog()).starts).toEqual([])
    await expect(toastWith(page, "Cannot start the Safe Push")).toHaveCount(0)
    // the holder is done: the push goes and the robot starts
    await runAndWaitForAnswer(page, "execute", () => repo.holdRepositoryLock(false))
    await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
    expect((await repo.getPatronusLog()).starts).toEqual([startRequest("JIRA-456")])
    await expectPushedToRemote(repo, ["JIRA-456"])
  })

  test("should stop the wait of a Safe Push for another holder of the repository lock with Cancel beside its step, nothing pushed or started", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const { repo, executes, button } = await safePushWhileLocked(page, setupRepo, syncAndWaitForBranches)
    await expect(button).toHaveAccessibleName(WAITING_FOR_HOLDER)

    await runAndWaitForAnswer(page, "execute", () => cancelStart(page, "JIRA-456").click())
    await expect(toastWith(page, "Canceled the Safe Push of JIRA-456 before it started")).toBeVisible()
    await expect(button).not.toHaveAttribute("aria-busy", "true")
    await expect(toastWith(page, "Cannot start the Safe Push")).toHaveCount(0)
    expect((await repo.getPatronusLog()).starts).toEqual([])
    expect(await pushedBranches(repo)).toEqual([])
    // nothing was pushed or started: once the holder is done, the same step pushes and starts
    await repo.holdRepositoryLock(false)
    await runAndWaitForAnswer(page, "execute", () => button.click())
    await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
    expect(executes).toHaveLength(2)
    await expectPushedToRemote(repo, ["JIRA-456"])
    expect((await repo.getPatronusLog()).starts).toEqual([startRequest("JIRA-456")])
  })

  // the step track stands at the end of the row: Cancel that came on the right of the button moved it about 100 px
  // from under the pointer that pressed it, and came there itself; on its left it moves nothing that pointer is on
  test("should show Cancel where the Safe Push button stays under the pointer that pressed it, its hover saying whom it waits for", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    const held = await holdRemotePushes(repo)
    // the merge profiles the check of the start reads right before it asks for the repository lock: their arrival is
    // the start in the backend, whatever the load made of the way there
    await repo.holdRemoteAnswers({ hold: ["profiles"] })
    await repo.holdRepositoryLock(true)
    const button = slotSafePush(page, "JIRA-456")
    const before = await boxOf(button)
    // the click rests the pointer on the middle of the button
    await button.click()
    await repo.arrival("profiles")
    await repo.holdRemoteAnswers({ release: ["profiles"] })
    const stop = cancelStart(page, "JIRA-456")
    await expect(stop).toBeVisible()
    await expect(button).toHaveAccessibleName(WAITING_FOR_HOLDER)
    expect(await boxOf(button)).toEqual(before)
    expect(await underThePointer(page, before), "the button is under the pointer, not Cancel").toBe("safe-push-button")
    // the next hover of the button says whom it waits for
    await page.mouse.move(0, 0)
    await button.hover()
    await expect(openTooltip(page)).toHaveText(WAITING_FOR_HOLDER)

    // the holder is done: Cancel stays while the push sends and goes as the robot starts, the button where it was
    await repo.holdRepositoryLock(false)
    await held.arrived()
    await expect(stop).toBeVisible()
    expect(await boxOf(button)).toEqual(before)
    await runAndWaitForAnswer(page, "execute", () => held.release())
    await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
    await expect(stop).toHaveCount(0)
  })

  // why a failed robot failed is read ahead, so its card shows it above the actions as it opens; the details of the robot
  // (its checks and profile) are read as its card opens, and come a frame or more after it: they stand on the side of the
  // actions away from the edge the card hangs by, so they move no action
  test(
    "should show why the robot failed above Safe Push as its card opens, and keep Safe Push under the pointer as the details of its robot come, 700 px high",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await expectReasonFirstAndSafePushStaysAsRobotDetailsCome(page, setupRepo, syncAndWaitForBranches, UNDER)
    },
  )
  test(
    "should show why the robot failed above Safe Push as its card opens, and keep Safe Push under the pointer as the details of its robot come, 420 px high",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await expectReasonFirstAndSafePushStaysAsRobotDetailsCome(page, setupRepo, syncAndWaitForBranches, BESIDE)
    },
  )
  test(
    "should show why the robot failed above Safe Push as its card opens, and keep Safe Push under the pointer as the details of its robot come, beside its chip against an edge of the window",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await expectReasonFirstAndSafePushStaysAsRobotDetailsCome(page, setupRepo, syncAndWaitForBranches, CLAMPED)
    },
  )

  test(
    "should show why the robot failed above Safe Push as its card opens, and keep Safe Push under the pointer as the details of its robot come, beside its chip shifted up against the bottom of the window",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await expectReasonFirstAndSafePushStaysAsRobotDetailsCome(page, setupRepo, syncAndWaitForBranches, CLAMPED_BOTTOM)
    },
  )

  // the start line of a running robot says only what the card knew as it opened (its time, the usual time): the time
  // left, the estimate of the CI and the checks come in the row Progress and past the actions, so Cancel stays
  test(
    "should keep Cancel of the card of a running robot under the pointer as the details of its robot come, its start line as it opened",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await page.setViewportSize({ width: 960, height: UNDER.height })
      // Patronus folds the progress of the robot in one request
      const repo = await setupRobotsWith(
        page,
        setupRepo,
        syncAndWaitForBranches,
        { patronusDetails: robotChecks(RUNNING.id, [["Unit Tests", "RUNNING"], ...passedChecks(3)]) },
        RUNNING,
      )
      await repo.setPatronusProgress({
        [RUNNING.id]: { remainingSeconds: 540, checkName: "Unit Tests", checkPercent: 93, overtimeSeconds: null, queued: 1, probablyHanging: false },
      })
      await repo.holdRemoteAnswers({ hold: ["robotChecks"] })
      const card = await hoverStatusChip(page, chip(page, "JIRA-456"), "patronus-popover")
      await animationsEnded(card)
      await expectCardPlaced(card, UNDER)
      await repo.arrival("robotChecks")
      await expect(card.getByTestId("patronus-checks")).toHaveCount(0)
      const started = await card.getByTestId("patronus-started").textContent()
      const cancel = card.getByRole("button", { name: "Cancel Safe Push" })
      await cancel.hover()
      const before = await boxOf(cancel)
      await repo.holdRemoteAnswers({ release: ["robotChecks"] })
      await expect(card.getByTestId("patronus-progress")).toHaveText("about 9 min left · Unit Tests 93% · 1 check queued")
      await expect(card.getByTestId("patronus-checks")).toHaveText("1 running, 3 passed")
      expect(await card.getByTestId("patronus-started").textContent(), "the start line as the card opened").toBe(started)
      expect(await boxOf(cancel)).toEqual(before)
      await expect(card).toBeVisible()
    },
  )

  // why a robot failed that comes after its card opened (its read held) comes past the actions, with the notice of the
  // review it brings, and the actions the robot no longer offers then go on the side away from the edge the card hangs
  // by, so no action moves under the pointer: Restart stays, or Safe Push comes in its place
  test(
    "should keep Restart of the robot card under the pointer as why the robot failed comes after the card opened, 700 px high",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await expectActionsStayAsTheReasonComesLate(page, setupRepo, syncAndWaitForBranches, UNDER, true)
    },
  )
  test(
    "should keep Restart of the robot card under the pointer as why the robot failed comes after the card opened, 420 px high",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await expectActionsStayAsTheReasonComesLate(page, setupRepo, syncAndWaitForBranches, BESIDE, true)
    },
  )
  test(
    "should keep Restart of the robot card under the pointer as why the robot failed comes after the card opened, over its chip",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await expectActionsStayAsTheReasonComesLate(page, setupRepo, syncAndWaitForBranches, OVER, true)
    },
  )
  test(
    "should put Safe Push in the place of Restart under the pointer as why the robot without a pull request failed comes after the card opened, 700 px high",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await expectActionsStayAsTheReasonComesLate(page, setupRepo, syncAndWaitForBranches, UNDER, false)
    },
  )
  test(
    "should put Safe Push in the place of Restart under the pointer as why the robot without a pull request failed comes after the card opened, 420 px high",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await expectActionsStayAsTheReasonComesLate(page, setupRepo, syncAndWaitForBranches, BESIDE, false)
    },
  )
  test(
    "should put Safe Push in the place of Restart under the pointer as why the robot without a pull request failed comes after the card opened, over its chip",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await expectActionsStayAsTheReasonComesLate(page, setupRepo, syncAndWaitForBranches, OVER, false)
    },
  )

  test(
    "should hold the robot card under the pointer that pressed its Safe Push as Cancel comes in the row, 700 px high",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const { repo, robot, card, held } = await pressSafePushInTheRobotCard(page, setupRepo, syncAndWaitForBranches, 700)
      // the pointer leaves for the chip: the card stands by it again
      await robot.hover()
      await expectTheCardByItsChip(page, robot, card, held)
      await repo.holdRepositoryLock(false)
    },
  )

  // a press that began in the card holds it as the pointer leaves, until the press ends: with the pointer up, or with its
  // cancel (a drag of a text or a link of the card), which once left the card held away from its chip
  test(
    "should hold the robot card while a press that began in it lasts, and stand it by its chip once the press ends or is canceled",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const { repo, robot, card, held, pushes } = await pressSafePushInTheRobotCard(page, setupRepo, syncAndWaitForBranches, 700)
      const text = card.getByTestId("patronus-needs-review")
      // a press in the card, the pointer out to the chip with the button down: the card holds, a frame after the move too
      await text.hover()
      await page.mouse.down()
      await robot.hover()
      await resizeReportsDelivered(page)
      expect((await boxOf(card)).x, "the card holds while the press lasts").toBe(held.x)
      // released outside the card, the press closes it (Base UI); it opens by the chip again, not where it held
      await page.mouse.up()
      await page.mouse.move(0, 0)
      await expectClosed(card)
      expect((await boxOf(await openRobotCard(page, robot))).x, "the card stands by the chip").not.toBe(held.x)

      // the pointer in the card again, the chip moves back as Cancel goes: the push sent, the start held at Patronus
      await text.hover()
      const chipBefore = await boxOf(robot)
      await repo.holdRemoteAnswers({ hold: ["start"] })
      await repo.holdRepositoryLock(false)
      await pushes.release()
      await repo.arrival("start")
      await expect(cancelStart(page, "ABC-123")).toHaveCount(0)
      await expect.poll(async () => (await boxOf(robot)).x, { message: "the chip moved back" }).toBeGreaterThan(chipBefore.x)
      const heldAgain = await boxOf(card)
      // a press in the card that the browser cancels: the card stands by its chip once the pointer left, the button down
      await page.mouse.down()
      await page.evaluate(() => window.dispatchEvent(new PointerEvent("pointercancel", { bubbles: true })))
      await robot.hover()
      await expect.poll(async () => (await boxOf(card)).x, { message: "the card follows its chip" }).not.toBe(heldAgain.x)
      await page.mouse.up()
      await repo.holdRemoteAnswers({ release: ["start"] })
    },
  )

  // the card lies over its chip, which no pointer reaches but through the card
  test(
    "should hold the robot card under the pointer that pressed its Safe Push as Cancel comes in the row, 420 px high",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const { repo } = await pressSafePushInTheRobotCard(page, setupRepo, syncAndWaitForBranches, 420)
      await repo.holdRepositoryLock(false)
    },
  )

  test("should run two Safe Pushes and a move started while another process holds the repository lock once it released it", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    await waitForStepFacts(page.getByTestId("next-step-slot"))
    const moves = await recordRewrites(page, "move")
    await repo.holdRepositoryLock(true)
    await slotSafePush(page, "JIRA-456").click()
    await slotSafePush(page, "ABC-123").click()
    await expect(slotSafePush(page, "JIRA-456")).toHaveAccessibleName(WAITING_FOR_HOLDER)
    await expect(slotSafePush(page, "ABC-123")).toHaveAccessibleName(WAITING_FOR_HOLDER)
    // a move of the docs commit to feature-ui from its menu, a rewrite: the "⋯" of its row says whom it waits for
    const docs = findBranchRow(page, "feature-docs")
    await expandBranch(page, docs)
    await openContextMenu(page, getBranchCommitRow(page, "feature-docs", "Update documentation"))
    await openSubmenu(page, "Move to Existing")
    await clickContextMenuItem(page, "feature-ui")
    await expect(getMoreButton(docs)).toHaveAttribute("aria-busy", "true")
    expect(moves).toHaveLength(1)
    expect((await repo.getPatronusLog()).starts).toEqual([])
    await expect(page.getByText(/^Cannot /)).toHaveCount(0)

    // the holder is done: both pushes go, both robots start, and the move runs (three operations of the engine)
    const started = nextAnswer(page, "execute", 3)
    await repo.holdRepositoryLock(false)
    await started
    await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
    await expect(chip(page, "ABC-123")).toHaveAccessibleName(/^Safe Push: Running, /)
    expect(await startedBranches(repo)).toEqual(expect.arrayContaining(["JIRA-456", "ABC-123"]))
    await expect(page.getByText("Moved 1 commit to feature-ui")).toBeVisible()
    await verifyCommitCount(findBranchRow(page, "feature-ui"), 2)
    await expect(page.getByText(/^Cannot /)).toHaveCount(0)
  })

  test("should refuse a Safe Push that conflicts with the newest target, nothing pushed or started, with Update Project", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    expectErrorLog(page, /^Cannot start the Safe Push of JIRA-456: Nothing was pushed or started: JIRA-456 conflicts with the newest target/)
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    // the target moved after the last sync with a file the first commit of JIRA-456 adds too: Patronus can't rebase it
    await repo.commitOnRemote("master", {
      subject: "IJAI-9019 Tune the pool",
      author: "Alice <alice@example.com>",
      timestamp: 1704139200,
      files: { "db/pool.js": "// the pool of Alice\n" },
    })
    const update = await holdIntent(page, "updateProject")

    // the start fetches the target and replays what lands onto it before its first effect
    await runAndWaitForAnswer(page, "execute", () => safePushFromMenu(page, "JIRA-456"))
    // the error of a refused start, with the way out: Patronus would fail the robot before any check
    const refused = toastWith(page, "Cannot start the Safe Push of JIRA-456")
    await expect(refused.locator("[data-slot=toast-description]")).toHaveText(
      "Nothing was pushed or started: JIRA-456 conflicts with the newest target in db/pool.js: Patronus would fail it at once",
    )
    expect({ pushed: await pushedBranches(repo), started: (await repo.getPatronusLog()).starts }).toEqual({ pushed: [], started: [] })
    await expect(slotSafePush(page, "JIRA-456")).toHaveText("Safe Push")

    await refused.getByRole("button", { name: "Update Project" }).click()
    await expect(page.getByTestId("update-project-button")).toHaveAttribute("aria-busy", "true")
    update.release()
  })

  test("should start a Safe Push with the profile chosen in the popover of S and of Safe Push With Profile…", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupStarts(page, setupRepo, syncAndWaitForBranches)

    // S always opens the popover, never a start by itself: what lands, the default checks
    let popover = await openSafePushWithKey(page, "JIRA-456")
    await expect(popover).toHaveAttribute("data-decision", "confirm")
    await expect(popover.getByTestId("safe-push-lands")).toHaveText(/^Lands JIRA-456 into master: \d+ commits?\.$/)
    await expect(popover.getByTestId("safe-push-profile")).toContainText("Default checks")
    await expect(popoverStart(page)).toBeFocused()
    await page.keyboard.press("Escape")
    await expectClosed(popover)

    popover = await openSafePushWithProfile(page, "JIRA-456")
    await popover.getByTestId("safe-push-profile").click()
    // a profile that allows only dry runs is not offered for a Safe Push
    await expect(page.getByRole("option", { name: "Broad Change" })).toBeVisible()
    await expect(page.getByRole("option", { name: "Dry Only" })).toHaveCount(0)
    await page.keyboard.press("Escape")
    await chooseProfile(page, "Broad Change")
    await expect(popover.getByTestId("safe-push-profile-description")).toHaveText("All the tests")
    // a start closes the popover; its checks, its push and the start are one operation: its answer, then what it did
    await runAndWaitForAnswer(page, "execute", () => popoverStart(page).click())
    await expectClosed(popover)

    // Patronus got one start of the virtual branch with the profile chosen
    await expectJiraStarted(page, repo, { mergeProfileId: "broad" })
    await expect(toastWith(page, "Safe Push started").locator("[data-slot=toast-description]")).toHaveText("JIRA-456 → master · profile Broad Change")
  })

  test("should restart the Safe Push running on the commit with the profile chosen in Safe Push With Profile…, canceling it first", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupStarts(page, setupRepo, syncAndWaitForBranches, RUNNING)
    await expect(chip(page, "JIRA-456")).toHaveAttribute("data-kind", "running")

    // the robot runs on the commit: its default checks are refused by it, another profile replaces it
    const popover = await openSafePushWithProfile(page, "JIRA-456")
    await expect(popover).toHaveAttribute("data-decision", "refuse")
    await chooseProfile(page, "Broad Change")
    await expect(popover).toHaveAttribute("data-decision", "confirm")
    await expect(popover.getByTestId("safe-push-replaces")).toContainText("Cancels the Safe Push of JIRA-456 running on")
    await runAndWaitForAnswer(page, "execute", () => popoverStart(page).click())
    await expectClosed(popover)

    // the running robot canceled first, then a new one with the profile
    const log = await repo.getPatronusLog()
    expect({ cancels: log.cancels, starts: log.starts }).toEqual({ cancels: [RUNNING.id], starts: [startRequest("JIRA-456", { mergeProfileId: "broad" })] })
  })

  test("should open the popover of a click for the profile of the last Safe Push, and start with the one chosen", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // the last robot of ABC-123 ran with Broad Change: its next start runs with it unless another is chosen
    const lastProfile = { id: "broad", name: "Broad Change", skipsReview: null }
    const repo = await setupStarts(page, setupRepo, syncAndWaitForBranches, { ...FAILED, profile: lastProfile })

    await findBranchRow(page, "ABC-123").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Safe Push S", exact: true }).click()
    // another profile than the default checks: the click says so first
    const popover = safePushPopover(page)
    await expect(popover).toHaveAttribute("data-decision", "confirm")
    await expect(popover.getByTestId("safe-push-profile")).toContainText("Broad Change")
    await expect(popover.getByTestId("safe-push-profile-source")).toHaveText("The profile of the last Safe Push of ABC-123.")
    await chooseProfile(page, "Default checks")
    await expect(popover.getByTestId("safe-push-profile-source")).toHaveCount(0)
    await runAndWaitForAnswer(page, "execute", () => popoverStart(page).click())

    await expect(toastWith(page, "Safe Push started").locator("[data-slot=toast-description]")).toHaveText("ABC-123 → master")
    // a new robot with the default checks, not a restart of the last one
    const log = await repo.getPatronusLog()
    expect({ starts: log.starts, restarts: log.restarts }).toEqual({ starts: [startRequest("ABC-123")], restarts: [] })
  })

  test("should start a branch whose remote branch has its commits under other hashes without a push", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    // the remote branch has the commits of JIRA-456 by content, at another commit: the sync rebuilt them since
    const { "JIRA-456": earlier } = await pushedBefore(page, repo, ["JIRA-456"], { earlierBuild: true })
    await expectNothingToPush(findBranchRow(page, "JIRA-456"))

    // Patronus rebases the remote branch itself: a push would only replace it with copies of the same commits
    await runAndWaitForAnswer(page, "execute", () => slotSafePush(page, "JIRA-456").click())

    await expectJiraStarted(page, repo)
    expect(await remoteTipOfJira(repo)).toBe(earlier)
  })

  test("should push a branch rebuilt on a newer baseline before its Safe Push", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    const { "JIRA-456": pushed } = await pushedBefore(page, repo, ["JIRA-456"])
    // someone landed a change into master; Update Project rebuilds JIRA-456 onto it: the remote has its commits by
    // content, on the older master, which the builds of its pull request would test
    await landIntoMaster(repo)
    await runAndWaitForUpdate(page, () => page.getByTestId("update-project-button").click())
    expect(await repo.revision(virtualBranch("JIRA-456"))).not.toEqual(pushed)
    await expectNothingToPush(findBranchRow(page, "JIRA-456"))
    expect(await remotePushes(repo)).toEqual([])

    // the start pushes the rebuilt branch first, so the robot tests the current master, then starts it
    await runAndWaitForAnswer(page, "execute", () => slotSafePush(page, "JIRA-456").click())
    await expectJiraStarted(page, repo)
    expect(await remotePushes(repo)).toEqual([["JIRA-456"]])
    await expectPushedToRemote(repo, ["JIRA-456"])
  })

  test('should start a Safe Push from the row button and from the "⋯" menu, and say why a start is not possible', async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupStarts(page, setupRepo, syncAndWaitForBranches, RUNNING)

    // a robot runs on the commit JIRA-456 is at: the slot is the robot, the menu says why a start is not possible
    await expect(chip(page, "JIRA-456")).toHaveAttribute("data-kind", "running")
    await expect(findBranchRow(page, "JIRA-456").getByTestId("next-step-slot")).toHaveAttribute("data-step", "none")
    await expect(slotSafePush(page, "JIRA-456")).toHaveCount(0)

    const button = slotSafePush(page, "ABC-123")
    await expect(button).toHaveText("Safe Push")
    await button.hover()
    // the hover says what it lands, and S starts it from the focused row
    const description = openTooltip(page).filter({ hasText: "Lands ABC-123" })
    await expect(description).toHaveText("Lands ABC-123 into master once the checks passS")
    await expect(description.locator("kbd")).toHaveText("S")
    await runAndWaitForAnswer(page, "execute", () => button.click())
    await expect(chip(page, "ABC-123")).toHaveAccessibleName(/^Safe Push: Running, /)
    expect(await startedBranches(repo)).toEqual(["ABC-123"])

    // "⋯" has the menu of the right-click
    const featureRow = findBranchRow(page, "feature-auth")
    await featureRow.getByRole("button", { name: "More actions for feature-auth" }).click()
    const rowMenu = page.getByRole("menu", { name: "More actions for feature-auth" })
    await expect(rowMenu.getByRole("menuitem", { name: "Copy", exact: true })).toBeVisible()
    // the approvals go into the GitHub pull request: no Space merge request is created (deprecated)
    await expect(rowMenu.getByRole("menuitem", { name: "Create Space Merge Request…" })).toHaveCount(0)
    await runAndWaitForAnswer(page, "execute", () => rowMenu.getByRole("menuitem", { name: "Safe Push S", exact: true }).click())
    await expect(chip(page, "feature-auth")).toHaveAccessibleName(/^Safe Push: Running, /)
    expect(await startedBranches(repo)).toEqual(["ABC-123", "feature-auth"])

    // the menu of the branch with the running robot says why
    await findBranchRow(page, "JIRA-456").getByRole("button", { name: "More actions for JIRA-456" }).click()
    const menu = page.getByRole("menu", { name: "More actions for JIRA-456" })
    const menuItem = menu.getByRole("menuitem", { name: "Safe Push S", exact: true })
    await expect(menuItem).toBeDisabled()
    await menuItem.hover()
    await expect(openTooltip(page).filter({ hasText: "is running" })).toHaveText("A Safe Push of the last commit is running")
    // Escape closes the menu with its description
    await page.keyboard.press("Escape")
    await expectClosed(page.getByRole("menu"))
  })

  test("should refuse in the backend a park of a branch a running Safe Push holds, which lands it whatever a park says", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupStarts(page, setupRepo, syncAndWaitForBranches, RUNNING)
    // the menu says why: the robot lands the branch whatever a park says
    await findBranchRow(page, "JIRA-456").click({ button: "right" })
    const park = page.getByRole("menuitem", { name: "Park Branch…" })
    await expect(park).toHaveAttribute("aria-disabled", "true")
    await park.hover()
    await expect(openTooltip(page).filter({ hasText: "park" })).toHaveText(
      "A Safe Push of JIRA-456 is running: wait until it merges, or restart it on the current branch: it lands whatever a park says",
    )
    await page.keyboard.press("Escape")
    await expectClosed(page.getByRole("menu"))

    // a window of a state before, or another client, parks it anyway: the backend refuses it as the menu does
    const view = (await repo.sessionView())!
    const intent = {
      kind: "rewrite",
      rewrite: "park",
      branches: [{ branchName: "JIRA-456", note: "" }],
      witness: { head: view.header.head, storeTips: view.header.storeTips, epoch: view.version.epoch },
    }
    const refused = {
      status: "error",
      error: expect.objectContaining({
        code: "robot_running",
        message: expect.stringMatching(/^Nothing was parked: a Safe Push of JIRA-456 is running \(\S+\/running-robot\): it lands JIRA-456 whatever a park says$/),
      }),
    }
    expect(await repo.invoke("prepare", { repositoryPath: repo.path, intent })).toEqual(refused)
    expect(await repo.invoke("execute", { repositoryPath: repo.path, intent, fingerprint: "" })).toEqual(refused)
    // nothing was parked: the row stays in the table
    await expect(findBranchRow(page, "JIRA-456")).toBeVisible()
    expect((await repo.sessionView())!.header.storeTips.parked).toBe(view.header.storeTips.parked)
  })

  // app bug: `requestSafePush` reveals the row (`requestReveal`), and the reveal expands it
  test("should start a Safe Push from the row button without toggling the row", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupStarts(page, setupRepo, syncAndWaitForBranches)
    const row = findBranchRow(page, "ABC-123")
    await verifyBranchState(row, "closed")
    await runAndWaitForAnswer(page, "execute", () => slotSafePush(page, "ABC-123").click())
    await expect(chip(page, "ABC-123")).toHaveAccessibleName(/^Safe Push: Running, /)
    // the button starts, it doesn't toggle the row
    await verifyBranchState(row, "closed")
  })

  test("should open the Safe Push popover from the branch preview with S, and start from its footer button", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupStarts(page, setupRepo, syncAndWaitForBranches, RUNNING)

    // a robot runs on the commit JIRA-456 is at: the button is disabled, S says why and the preview stays
    let preview = await openBranchPreview(page, "JIRA-456")
    await expect(preview.getByTestId("safe-push-button")).toBeDisabled()
    await page.keyboard.press("s")
    const refused = toastWith(page, "Safe Push of JIRA-456 can't start")
    await expect(refused).toContainText("A Safe Push of the last commit is running")
    await expect(preview).toBeVisible()
    await expectClosed(safePushPopover(page))
    await page.keyboard.press("Escape")
    await expectClosed(preview)
    // the robot it names opens from it; the focus goes back to the table
    await refused.getByRole("button", { name: "Open in Patronus" }).click()
    expect(await getOpenedUrls(page)).toEqual([RUNNING.url])
    await findBranchRow(page, "ABC-123").focus()

    preview = await openBranchPreview(page, "ABC-123")
    await expect(preview.getByTestId("safe-push-button").locator("kbd")).toHaveText("S")
    await page.keyboard.press("s")
    // the popover is the row's: the preview closes for it
    await expectClosed(preview)
    const popover = safePushPopover(page)
    await expect(popover.getByTestId("safe-push-lands")).toHaveText(/^Lands ABC-123 into master: \d+ commits?\.$/)
    // its start takes the focus: Enter starts
    await expect(popoverStart(page)).toBeFocused()
    await runAndWaitForAnswer(page, "execute", () => page.keyboard.press("Enter"))
    await expectClosed(popover)
    await expect(chip(page, "ABC-123")).toHaveAccessibleName(/^Safe Push: Running, /)

    // the footer button is a click: the preview closes, and nothing to say starts it at once
    preview = await openBranchPreview(page, "feature-auth")
    await runAndWaitForAnswer(page, "execute", () => preview.getByTestId("safe-push-button").click())
    await expectClosed(preview)
    await expect(chip(page, "feature-auth")).toHaveAccessibleName(/^Safe Push: Running, /)
    expect(await startedBranches(repo)).toEqual(["ABC-123", "feature-auth"])
  })

  test("should push once and start the Safe Push pressed while the push of its branch sends", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    const held = await holdRemotePushes(repo)
    const row = findBranchRow(page, "JIRA-456")
    await row.focus()
    await page.keyboard.press("p")
    await held.arrived()

    // S and Enter while the push sends: the session admits the start behind the push of the branch (its node lands from
    // then on)
    await page.keyboard.press("s")
    await expect(popoverStart(page)).toBeFocused()
    await page.keyboard.press("Enter")
    await expect(getLandingNode(row)).toHaveAttribute("data-kind", "landing")
    // the push and the start behind it answer once the push is let through
    const answered = nextAnswer(page, "execute", 2)
    await held.release()
    await answered
    // decided again on what the push left: nothing more to push, the robot starts
    await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
    expect(await remotePushes(repo)).toEqual([["JIRA-456"]])
    expect((await repo.getPatronusLog()).starts).toEqual([startRequest("JIRA-456")])
    await expect(toastWith(page, "Safe Push started")).toBeVisible()
    await expect(toastWith(page, "Cannot start")).toHaveCount(0)
  })

  test("should queue a Safe Push pressed while the push of its branch waits for a sync, and start it once after them, the sync ending once", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    const previousCount = await pressSyncHeld(page, repo)
    const row = findBranchRow(page, "JIRA-456")
    await row.focus()
    await page.keyboard.press("p")
    await expect(getPushButton(row)).toHaveAttribute("aria-busy", "true")
    // S and Enter while the push waits for the sync: the start needs the ref the push writes, so it waits behind it
    await page.keyboard.press("s")
    await expect(popoverStart(page)).toBeFocused()
    await page.keyboard.press("Enter")
    await expect(getLandingNode(row)).toHaveAttribute("data-kind", "landing")
    expect((await repo.getPatronusLog()).starts).toEqual([])

    // the push and the start run once the sync ended: their two answers, then what they did
    const answered = nextAnswer(page, "execute", 2)
    await releaseHeldSync(page, repo, previousCount)
    await answered
    // the push went on the table the sync left, the start after it on what the push left: one push, one start
    await expectJiraStarted(page, repo)
    expect(await remotePushes(repo)).toEqual([["JIRA-456"]])
    await expect(toastWith(page, "Cannot start")).toHaveCount(0)
  })

  /** The slot of JIRA-456 starts its Safe Push, which waits at Patronus until the test releases its `start`: its slot */
  async function startHeldAtPatronus(page: Page, repo: TestRepositoryBuilder): Promise<Locator> {
    await repo.holdRemoteAnswers({ hold: ["start"] })
    const slot = slotSafePush(page, "JIRA-456")
    await slot.click()
    await repo.arrival("start")
    await expect(slot).toHaveText("Starting…")
    await expect(slot).toHaveAttribute("aria-busy", "true")
    return slot
  }

  /** The start Patronus held is released: Patronus got one start of JIRA-456, told in one toast */
  async function expectStartedOnce(page: Page, repo: TestRepositoryBuilder): Promise<void> {
    await runAndWaitForAnswer(page, "execute", () => repo.holdRemoteAnswers({ release: ["start"] }))
    await expectJiraStarted(page, repo)
    await expect(toastWith(page, "Safe Push started")).toHaveCount(1)
    await expect(toastWith(page, "Cannot start")).toHaveCount(0)
  }

  test("should start a Safe Push asked again while its start waits at Patronus once: one start, one toast", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    const slot = await startHeldAtPatronus(page, repo)
    // the slot and S of the row offer the same start while it runs: a click and the key start no second one
    await slot.click({ force: true })
    await findBranchRow(page, "JIRA-456").focus()
    await page.keyboard.press("s")
    await expectClosed(safePushPopover(page))
    await expectStartedOnce(page, repo)
  })

  test("should start once the Safe Push a review window asks for while the row's own start waits at Patronus: the request joins it", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    await startHeldAtPatronus(page, repo)
    // the review window of JIRA-456 asks the main window for the same start: its request is that start, no second one
    await emitTauriEvent(page, "review/run", { id: "window", repositoryPath: repo.path, subject: "JIRA-456", itemId: "safe-push" } satisfies ReviewRunRequest)
    await expect.poll(() => getEmittedEvents(page, "review/reply")).toEqual([{ id: "window", ok: true }])
    await expectStartedOnce(page, repo)
  })

  test("should start a Safe Push pressed during a sync at once, on the table of the last sync, the sync ending once", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    const previousCount = await pressSyncHeld(page, repo)
    // the start needs nothing the sync writes: it pushes and starts while the sync runs
    await runAndWaitForAnswer(page, "execute", () => slotSafePush(page, "JIRA-456").click())
    await expectJiraStarted(page, repo)
    await expectPushedToRemote(repo, ["JIRA-456"])
    await expect(page.getByTestId("sync-button")).toHaveAttribute("aria-busy", "true")

    await releaseHeldSync(page, repo, previousCount)
    await expect(toastWith(page, "Cannot start")).toHaveCount(0)
  })

  test("should start the Safe Push pressed during Update Project once the sync of the update rebuilt the branch: one push of the rebuilt branch, one start", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    const before = await repo.revision(virtualBranch("JIRA-456"))
    // someone landed a change into master; an agent holds the repository lock, so Update Project waits for it holding HEAD
    await landIntoMaster(repo)
    await repo.holdRepositoryLock(true)
    // the click meanwhile goes to the session: the start waits behind the update, then for the sync the update asks,
    // which rebuilds JIRA-456 onto the new master (held here): nothing is pushed or started on the build before it
    await safePushDuringUpdate(page, "waiting")
    await repo.holdRemoteAnswers({ hold: ["sync"] })
    await repo.holdRepositoryLock(false)
    await repo.arrival("sync")
    await expect(page.getByTestId("sync-button")).toHaveAttribute("aria-busy", "true")
    expect((await repo.getPatronusLog()).starts).toEqual([])
    // the sync, the push and the start run after the release: the answer of the start, then what it did
    const started = intentAnswer(page, "land")
    await repo.holdRemoteAnswers({ release: ["sync"] })
    await started

    await expectJiraStarted(page, repo)
    expect(await repo.revision(virtualBranch("JIRA-456"))).not.toEqual(before)
    await expectPushedToRemote(repo, ["JIRA-456"])
    await expect(toastWith(page, "Cannot start")).toHaveCount(0)
  })

  test("should start the Safe Push pressed during the fetch of Update Project once its sync rebuilt the branch: one push of the rebuilt branch, one start", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    const before = await repo.revision(virtualBranch("JIRA-456"))
    // someone landed a change into master; an agent's `brd update` fetches the baseline, so the fetch of Update Project
    // waits for it, holding no HEAD yet
    await landIntoMaster(repo)
    await repo.holdFetchLock(true)
    // the click goes to the session: the start waits behind the update through its fetch, its row says so
    await safePushDuringUpdate(page, "fetch")
    const slot = slotSafePush(page, "JIRA-456")
    await expect(slot).toHaveAttribute("aria-busy", "true")
    await expect(slot).toHaveAccessibleName("Queued behind Updating the project")
    expect((await repo.getPatronusLog()).starts).toEqual([])

    // the fetch goes, the update rebuilds JIRA-456 onto the new master, and the start pushes that build once and starts
    const started = intentAnswer(page, "land")
    await repo.holdFetchLock(false)
    await started
    await expectJiraStarted(page, repo)
    expect(await repo.revision(virtualBranch("JIRA-456"))).not.toEqual(before)
    await expectPushedToRemote(repo, ["JIRA-456"])
    expect(await remotePushes(repo)).toEqual([["JIRA-456"]])
    await expect(toastWith(page, "Cannot start")).toHaveCount(0)
  })

  test("should start the Safe Push whose branch Update Project rebuilt onto the new master while its push sent, on the pushed commits", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    const pushed = await repo.revision(virtualBranch("JIRA-456"))
    const pushes = await holdRemotePushes(repo)
    await slotSafePush(page, "JIRA-456").click()
    await pushes.arrived()

    // Update Project while the push sends: its sync rebuilds JIRA-456 onto the new master, the same commits
    await landIntoMaster(repo)
    await runAndWaitForUpdate(page, () => page.getByTestId("update-project-button").click())
    expect(await repo.revision(virtualBranch("JIRA-456"))).not.toEqual(pushed)

    // the push ends: the start goes on with the pushed commits, no "Cannot start"
    await runAndWaitForAnswer(page, "execute", () => pushes.release())
    await expectJiraStarted(page, repo)
    expect((await repo.getRemoteBranches())[virtualBranch("JIRA-456")]).toEqual(pushed)
    await expect(toastWith(page, "Cannot start")).toHaveCount(0)
  })

  test("should cancel the robot for a new Safe Push from the popover, and not restart it", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // the robot runs on an older commit, so a start runs on the branch as it is
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches, OLDER)
    const held = await holdRemotePushes(repo)

    await safePushFromMenu(page, "JIRA-456")
    // the click says first that its start replaces the running robot
    const popover = safePushPopover(page)
    await expect(popover).toHaveAttribute("data-decision", "confirm")
    await expect(popover.getByTestId("safe-push-replaces")).toHaveText("Cancels the Safe Push of JIRA-456 running on older-co.")
    expect(await patronusActions(repo)).toEqual({ cancels: [], restarts: [], starts: [] })
    const started = nextAnswer(page, "execute")
    await popoverStart(page).click()
    const atPush = await patronusAtPush(repo, held)
    await started

    // and asks nothing more: canceled before the push, started after it, no restart of the old one
    expect(await patronusActions(repo)).toEqual(REPLACED)
    expect([atPush.cancels, atPush.starts]).toEqual([[OLDER.id], []])
    await expectPushedToRemote(repo, ["JIRA-456"])
    await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
  })

  test("should cancel the robot it replaces without a push when the remote branch has the commits", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const { repo, earlier } = await setupOlderWithPushedCommits(page, setupRepo, syncAndWaitForBranches)

    await safePushFromMenu(page, "JIRA-456")
    await expect(safePushPopover(page).getByTestId("safe-push-replaces")).toHaveText("Cancels the Safe Push of JIRA-456 running on older-co.")
    await runAndWaitForAnswer(page, "execute", () => popoverStart(page).click())
    // no push: the start cancels the robot itself, and never restarts it; the remote has its earlier build still
    expect(await patronusActions(repo)).toEqual(REPLACED)
    expect(await remoteTipOfJira(repo)).toBe(earlier)
  })

  test("should start the Safe Push in its repository when another repository opens during its checks", async ({ page, setupRepo, syncAndWaitForBranches, otherRepository }) => {
    const repo = await setupRepo("issue_links", { patronus: availableRobots() })
    await addRecentProject(page, otherRepository)
    await syncAndWaitForBranches()
    // the remote branch has the commits of JIRA-456: the start pushes nothing
    await pushedBefore(page, repo, ["JIRA-456"])
    await expect(page.getByTestId("next-step-slot").first()).toBeAttached()
    // the start waits at Patronus, after its checks: a switch of the repository meanwhile leaves it to its own
    await repo.holdRemoteAnswers({ hold: ["start"] })
    const started = nextAnswer(page, "execute")

    await safePushFromMenu(page, "JIRA-456")
    await repo.arrival("start")
    await expect(slotSafePush(page, "JIRA-456")).toHaveText("Starting…")
    await switchRepository(page, otherRepository)
    await repo.holdRemoteAnswers({ release: ["start"] })
    await started

    // the start goes on in the repository it was asked in: Patronus got it, and the toast says it
    await expect(toastWith(page, "Safe Push started")).toBeVisible()
    expect((await repo.getPatronusLog()).starts).toEqual([startRequest("JIRA-456")])
    await expect(toastWith(page, "Cannot start the Safe Push")).toHaveCount(0)
    // back in it, the branch is landing: its session kept the table, which the window shows again at once
    await switchRepository(page, repo.path)
    await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
  })

  test("should start the Safe Push that replaces a robot which finished meanwhile, without a cancel", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const { repo } = await setupOlderWithPushedCommits(page, setupRepo, syncAndWaitForBranches)
    await safePushFromMenu(page, "JIRA-456")
    await expect(safePushPopover(page).getByTestId("safe-push-replaces")).toHaveText("Cancels the Safe Push of JIRA-456 running on older-co.")
    // the robot fails while the popover is open: the page still has it running, Patronus lists it finished
    await repo.setPatronus({ availability: { status: "available" }, robots: [{ ...OLDER, status: "failure", finishTime: 1704142800 }] })
    await runAndWaitForAnswer(page, "execute", () => popoverStart(page).click())
    // nothing is left to cancel: the start goes on, never "Cannot cancel the Safe Push: … not running"
    await expect(toastWith(page, "Safe Push started")).toBeVisible()
    expect(await patronusActions(repo)).toEqual({ ...REPLACED, cancels: [] })
  })

  test("should wait to start until the remote status of the branch is loaded", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // the first sync brings no remote status of JIRA-456
    const repo = await setupStartsWith(page, setupRepo, syncAndWaitForBranches, { syncOverrides: { remote: { "JIRA-456": null } } })

    const popover = await openSafePushWithKey(page, "JIRA-456")
    // nothing is claimed about the remote while it is unknown, and the start waits
    const status = popover.getByTestId("safe-push-status")
    await expect(status).toHaveAttribute("data-kind", "wait")
    await expect(status).toHaveText("Checking JIRA-456…")
    await expect(popoverStart(page)).toBeDisabled()
    // Enter on the popover starts nothing yet
    await page.keyboard.press("Enter")

    await syncFromMenu(page)
    await expect(status).toHaveCount(0)
    await expect(popoverStart(page)).toBeEnabled()
    // the start enabled later takes the focus: Enter starts it now, once
    await expect(popoverStart(page)).toBeFocused()
    await runAndWaitForAnswer(page, "execute", () => page.keyboard.press("Enter"))
    await expectJiraStarted(page, repo)
  })

  test("should restart a failed robot and cancel a running one from the popover", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches, RUNNING, FAILED)

    let popover = await hoverStatusChip(page, chip(page, "ABC-123"), "patronus-popover")
    await expect(popover.getByRole("button", { name: "Cancel Safe Push" })).toHaveCount(0)
    await runAndWaitForAnswer(page, "execute", () => popover.getByRole("button", { name: "Restart Safe Push" }).click())
    await expect(chip(page, "ABC-123")).toHaveAccessibleName(/^Safe Push: Running, /)
    expect((await repo.getPatronusLog()).restarts).toEqual([FAILED.id])
    await page.keyboard.press("Escape")

    popover = await hoverStatusChip(page, chip(page, "JIRA-456"), "patronus-popover")
    await expect(popover.getByRole("button", { name: "Restart Safe Push" })).toHaveCount(0)
    await popover.getByRole("button", { name: "Cancel Safe Push" }).click()
    await expect(chip(page, "JIRA-456")).toHaveText("Canceling")
    expect((await repo.getPatronusLog()).cancels).toEqual([RUNNING.id])

    // each toast names the branch and the target, and opens its robot; the older one shows whole from its line
    const restarted = await unfoldToast(page.locator("[data-slot=toast]", { hasText: "Safe Push restarted" }))
    await expect(restarted.locator("[data-slot=toast-description]")).toHaveText("ABC-123 → master")
    await expect(restarted.getByRole("button", { name: "Open in Patronus" })).toHaveCount(1)
    const canceling = page.locator("[data-slot=toast]", { hasText: "Safe Push is canceling" })
    await expect(canceling.locator("[data-slot=toast-description]")).toHaveText("JIRA-456 → master")
  })

  test.describe("a running Safe Push whose required check failed", () => {
    let repo: TestRepositoryBuilder

    test.beforeEach(async ({ page, setupRepo, syncAndWaitForBranches }) => {
      // JIRA-456 is on the remote as the robot took it, and a required check of the robot failed: it will fail
      const details = { ...willFail(RUNNING.id), ...robotChecks(RUNNING.id, [["Bazel Build", "FAILURE"], ["Unit Tests", "RUNNING"], ...passedChecks(3)]) }
      repo = await setupRobotsWith(page, setupRepo, syncAndWaitForBranches, { patronusDetails: details })
      const { "JIRA-456": pushed } = await pushedBefore(page, repo, ["JIRA-456"])
      await repo.setPatronus(availableRobots({ ...RUNNING, sourceRevision: pushed! }))
      await repo.closeSessions()
      await page.reload()
      await syncAndWaitForBranches()
      await expect(chip(page, "JIRA-456")).toHaveText(/Failing$/)
    })

    /** Patronus canceled the robot, then restarted it; nothing was pushed or started */
    async function expectCanceledAndRestarted(page: Page) {
      await expect(page.locator("[data-slot=toast]", { hasText: "Safe Push restarted" })).toBeVisible()
      expect(await patronusActions(repo)).toEqual({ cancels: [RUNNING.id], restarts: [RUNNING.id], starts: [] })
      expect(await remotePushes(repo)).toEqual([])
    }

    test("should restart it from its details: canceled first, then started again on the commit it tested", async ({ page }) => {
      // the time of the page fixed half an hour after the start of the test, its timers running: the robot started 14 h
      // 30 min before
      await page.clock.setFixedTime(new Date("2024-01-02T10:30:00Z"))
      const popover = await hoverStatusChip(page, chip(page, "JIRA-456"), "patronus-popover")
      const restart = popover.getByRole("button", { name: "Restart Safe Push", exact: true })
      await expect(restart).toHaveAttribute("data-action", "restart-robot")
      await expect(popover.getByRole("button", { name: "Cancel Safe Push" })).toBeVisible()
      // the details answered (the checks), and the CI tells no progress of it: the row Progress says the time from history,
      // of a Safe Push none finished before to estimate from
      await expect(popover.getByTestId("patronus-checks")).toHaveText("1 failing (Bazel Build), 1 running, 3 passed")
      await expect(popover.getByTestId("patronus-progress")).toHaveText("running 14 h")
      await runAndWaitForAnswer(page, "execute", () => restart.click())
      await expectCanceledAndRestarted(page)
    })

    test("should restart it from the branch menu", async ({ page }) => {
      await runAndWaitForAnswer(page, "execute", () => pushAndRestartFromMenu(page))
      await expectCanceledAndRestarted(page)
    })
  })

  test("should name the check of a running Safe Push that failed every attempt so far on its row and in its card, and tell it once", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // Air Tests failed in attempts 1 and 2 and runs attempt 3: Patronus retries it, so the robot runs on
    const attempt = (id: string, number: number, status: string) => ({
      id,
      number,
      buildId: id,
      buildUrl: `https://ci.example/build/${id}`,
      status,
      failedTestsNumber: 2,
      failedBuildsNumber: 1,
    })
    const checks = {
      [RUNNING.id]: [
        {
          id: "1",
          name: "Air Tests",
          buildConfigurationName: "Air Tests Aggregator",
          status: "RUNNING",
          attemptLimit: 3,
          attempts: [attempt("air-1", 0, "FAILURE"), attempt("air-2", 1, "FAILURE"), attempt("air-3", 2, "RUNNING")],
        },
        { id: "2", name: "Compilation", buildConfigurationName: "Compilation", status: "SUCCESS", attempts: [] },
      ],
    }
    const failedTest = (name: string, testId: string) => ({ name, url: null, isIgnoredFailure: false, buildId: "rules", testId, testRunId: "1" })
    const attemptBuilds = {
      "air-2": [
        {
          buildId: "rules",
          buildConfigurationName: "Code Rules",
          isComposite: false,
          isFailedTestsOnlyFailure: true,
          problems: [],
          failedTests: [failedTest("com.example.RulesTest.one", "1"), failedTest("com.example.RulesTest.two", "2")],
        },
      ],
    }
    const repo = await setupRobotsWith(page, setupRepo, syncAndWaitForBranches, { patronusDetails: { checks, attemptBuilds } }, RUNNING)

    // the session reads the checks of the running robot after the answer of its list: the cell names the check
    await expect(chip(page, "JIRA-456").getByTestId("robot-failing-checks")).toHaveText(" · Air Tests failing")
    await expect(chip(page, "JIRA-456")).toHaveAccessibleName("Safe Push: Running, Air Tests failing")
    const toast = toastWith(page, "Air Tests of JIRA-456 failed 2 of 3 attempts")
    await expect(toast).toContainText("2 tests failed: com.example.RulesTest.one and com.example.RulesTest.two · Patronus retries it")
    await expect(toast.getByRole("button", { name: "Cancel Safe Push" })).toBeVisible()
    await closeToast(toast)

    // the card links the last failed build, names the attempts left, and lists shortened failures below
    const popover = await hoverStatusChip(page, chip(page, "JIRA-456"), "patronus-popover")
    const failingCheck = popover.getByTestId("patronus-failing-check")
    await expect(failingCheck.getByRole("button", { name: "Open Air Tests build" })).toBeVisible()
    await expect(failingCheck.getByTestId("patronus-failing-check-attempts")).toHaveText("failed 2 of 3 attempts")
    await expect(failingCheck.getByTestId("patronus-failing-check-attempts-left")).toHaveText("· 1 attempt left")
    await expect(failingCheck.getByTestId("patronus-failing-check-failures")).toHaveText("2 tests failed: RulesTest.one and RulesTest.two")
    await expect(failingCheck.getByTestId("patronus-failing-check-failures")).toHaveAttribute("title", "com.example.RulesTest.one\ncom.example.RulesTest.two")
    await failingCheck.getByRole("button", { name: "Open Air Tests build" }).click()
    expect(await getOpenedUrls(page)).toEqual(["https://ci.example/build/air-2"])

    // Start in Air and Copy Prompt for Agent are available on the failing robot itself
    await popover.getByRole("button", { name: "Copy Prompt for Agent" }).click()
    await expect.poll(() => readClipboard(page)).toContain("Safe Push of `JIRA-456` into `master` failed")
    await popover.getByRole("button", { name: "Start in Air" }).click()
    const noAir = page.locator("[data-slot=toast]").filter({ hasText: /No IDE with Air has .+ open/ })
    await expect(noAir).toContainText("Open the repository in an IDE with Air and try again, or copy the prompt")
    await closeToast(noAir)
    await page.keyboard.press("Escape")
    await expectClosed(popover)

    // told once: the next poll, a minute later, still has it failing
    await expect(toast).toHaveCount(0)
    const polls = (await repo.getPatronusLog()).pollCalls
    await moveClockUntil(repo, 61_000, async () => (await repo.getPatronusLog()).pollCalls > polls, { focus: page })
    await expect(chip(page, "JIRA-456").getByTestId("robot-failing-checks")).toHaveText(" · Air Tests failing")
    await expect(toast).toHaveCount(0)
  })

  test("should push and restart a failed robot whose branch changed since, from the branch preview, landing from the click", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // failed on an older commit; the fix is not on the remote yet
    const older = robot("ABC-123", "failed-robot", { status: "failure", sourceRevision: "older-commit", finishTime: 1704142800 })
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches, older)
    const held = await holdRemotePushes(repo)

    // the row offers a new Safe Push; the preview has the robot, with the restart that tests the branch as it is
    await expect(chip(page, "ABC-123")).toHaveCount(0)
    const preview = await openBranchPreview(page, "ABC-123")
    const details = preview.getByTestId("branch-preview-patronus")
    await expect(details.getByTestId("patronus-outdated")).toContainText("Restart Safe Push to test the current branch.")
    const node = getLandingNode(findBranchRow(page, "ABC-123"))
    await expect(node).toHaveAttribute("data-kind", /^(ready|yourStep)$/)
    const restarted = nextAnswer(page, "execute")
    await details.getByRole("button", { name: "Restart Safe Push", exact: true }).click()
    // the restart is the move made: the branch lands from the click on, while its push runs
    await held.arrived()
    await expect(node).toHaveAttribute("data-kind", "landing")
    const atPush = await patronusAtPush(repo, held)
    await restarted

    // the restart takes the commit just pushed; it is the action, its toast the one toast
    await expect(page.locator("[data-slot=toast-title]", { hasText: "Safe Push restarted" })).toBeVisible()
    expect({ restartsAtPush: atPush.restarts, restarts: (await repo.getPatronusLog()).restarts }).toEqual({ restartsAtPush: [], restarts: [older.id] })
    await expectPushedToRemote(repo, ["ABC-123"])
    await expect(pushedToast(page, "ABC-123")).toHaveCount(0)
    await page.keyboard.press("Escape")
    await expect(chip(page, "ABC-123")).toHaveAccessibleName(/^Safe Push: Running, /)
  })

  test("should show the profile, the checks and the problems in the popover", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // the list names no profile: the details do, which the session reads while the popover is open
    const details = {
      ...robotChecks(FAILED.id, [["Fast Tests", "FAILURE"], ...passedChecks(9)]),
      problems: { [FAILED.id]: [{ id: "p", uniqueId: null, title: "Tests failed", detailsMarkdown: null, severity: "ERROR", subsystem: "TEAMCITY" }] },
    }
    const profiled = { ...FAILED, profile: { id: "broad", name: "Broad Change", skipsReview: null } }
    await setupRobotsWith(page, setupRepo, syncAndWaitForBranches, { patronusDetails: details }, profiled)

    const popover = await hoverStatusChip(page, chip(page, "ABC-123"), "patronus-popover")
    await expect(popover.getByTestId("patronus-profile-name")).toHaveText("Broad Change")
    await expect(popover.getByTestId("patronus-checks")).toHaveText("1 failing (Fast Tests), 9 passed")
    await expect(popover.getByTestId("patronus-problems")).toHaveText("Tests failed")
  })

  /** One group must approve, without the files it reviews: Patronus doesn't say (a legacy rule) */
  const REVIEW_REQUIRED: PatronusReviewRequirement = {
    required: true,
    mergeRequest: null,
    groups: [
      {
        name: "Editor Release Team",
        reviewers: [{ fullName: "Alice", username: "alice", githubLogin: null, available: true, suggested: true }],
        paths: [],
        branchWide: false,
      },
    ],
    skipped: false,
  }

  test.describe("code-owner review", () => {
    const MERGE_REQUEST: PatronusMergeRequest = { projectKey: "PROJ", reviewKey: "PROJ-CR-7", url: "https://space.example.com/p/proj/reviews/7" }

    test("should name the approvals a Safe Push needs on Space, and start with the merge request found open", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
      // the merge request Space finds open needs the approvals: Patronus checks its review
      await repo.setReviewAnswers({ answers: { "JIRA-456": REVIEW_REQUIRED }, mergeRequest: { request: MERGE_REQUEST, answers: { "JIRA-456": REVIEW_REQUIRED } } })

      // on Space the merge request needs the approvals: the click opens the popover, which names them and refuses the
      // start a robot would fail (D14, as bd's approvals_missing)
      await slotSafePush(page, "JIRA-456").click()
      const popover = safePushPopover(page)
      await expect(popover).toHaveAttribute("data-decision", "refuse")
      await expect(popover.getByTestId("safe-push-status")).toHaveText("Patronus checks the approvals when the robot starts and fails without them")
      await expect(popoverStart(page)).toBeDisabled()
      await expect(popover.getByTestId("safe-push-review")).toHaveText("Needs review by the code owners: a Safe Push fails without these approvals, which count in PROJ-CR-7.")
      // a line per group, with the reviewers Patronus suggests
      await expect(popover.getByTestId("safe-push-review-groups").getByRole("listitem")).toHaveText(["Editor Release Team (suggested: Alice)"])
      // the merge request opens from the popover
      await popover.getByRole("button", { name: "Open PROJ-CR-7" }).click()
      expect(await getOpenedUrls(page)).toContain(MERGE_REQUEST.url)
      await popover.getByRole("button", { name: "Cancel" }).click()
      await expectClosed(popover)

      // the approvals come; Check Approvals Again asks Patronus again, not the kept answer: it finds them now
      const approved = { ...REVIEW_REQUIRED, required: false, groups: [] }
      await repo.setReviewAnswers({ answers: { "JIRA-456": REVIEW_REQUIRED }, mergeRequest: { request: MERGE_REQUEST, answers: { "JIRA-456": approved } } })
      await findBranchRow(page, "JIRA-456").click({ button: "right" })
      await openSubmenu(page, "Patronus")
      await page.getByRole("menuitem", { name: "Check Approvals Again" }).click()
      await expect.poll(async () => (await repo.getReviewReadinessCalls()).some(call => call.recheck)).toBe(true)
      expect((await repo.getPatronusLog()).starts).toEqual([])

      // nothing to say any more: the click starts at once, with the merge request whose approvals count
      await runAndWaitForAnswer(page, "execute", () => slotSafePush(page, "JIRA-456").click())
      await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
      // the branch isn't on the remote yet: the start pushes it first, without a toast of its own
      await expectPushedToRemote(repo, ["JIRA-456"])
      await expect(pushedToast(page, "JIRA-456")).toHaveCount(0)
      expect((await repo.getPatronusLog()).starts).toEqual([startRequest("JIRA-456", { spaceReview: { projectKey: "PROJ", reviewKey: "PROJ-CR-7" } })])
    })

    test("should say on Space that the approvals count in the GitHub pull request, and open Settings at its repository", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
      // only on Space: Patronus finds no merge request, its pre-check needs the code owners
      await repo.setReviewAnswers({ answers: { "JIRA-456": REVIEW_REQUIRED } })

      await slotSafePush(page, "JIRA-456").click()
      const popover = safePushPopover(page)
      // the line names the system the approvals count in, and how to make it known; nothing is created
      await expect(popover.getByTestId("safe-push-review")).toHaveText(
        "Needs review by the code owners: a Safe Push fails without these approvals. They count in the GitHub pull request of the branch, and its GitHub repository is unknown.",
      )
      await expect(popover.getByRole("button", { name: /Merge Request/ })).toHaveCount(0)
      await pressAndExpectSettingsOpened(page, () => popover.getByRole("button", { name: "Set GitHub Repository…" }).click(), {
        page: "landing",
        scope: "repository",
        focus: "githubRepository",
      })
      // Review Changes opens the branch in its review window, the groups as its filters
      await pressAndExpectReviewOpened(page, () => popover.getByTestId("safe-push-review-changes").click(), 2)
    })

    test("should not check the review of a dry run", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupStarts(page, setupRepo, syncAndWaitForBranches)
      await repo.setReviewAnswers({ answers: { "JIRA-456": REVIEW_REQUIRED, "ABC-123": REVIEW_REQUIRED } })

      // "Dry Run" of the menu: the code owners don't check it, nothing to say, it starts
      await findBranchRow(page, "JIRA-456").click({ button: "right" })
      await openSubmenu(page, "Patronus")
      await runAndWaitForAnswer(page, "execute", () => page.getByRole("menuitem", { name: "Dry Run", exact: true }).click())
      await expect(toastWith(page, "Dry Run started").locator("[data-slot=toast-description]")).toHaveText("JIRA-456 → master")
      expect((await repo.getPatronusLog()).starts).toEqual([startRequest("JIRA-456", { mode: "DRY_RUN" })])
      expect(await repo.getReviewChecks()).toEqual({ calls: [], checks: [] })
      await expectClosed(safePushPopover(page))

      // "Dry Run" of the Safe Push popover: it closes, and the dry run starts as the menu's does
      const popover = await openSafePushWithKey(page, "ABC-123")
      await runAndWaitForAnswer(page, "execute", () => popover.getByTestId("safe-push-dry-run").click())
      await expectClosed(popover)
      await expect(toastWith(page, "Dry Run started").filter({ hasText: "ABC-123 → master" })).toBeVisible()
      expect((await repo.getPatronusLog()).starts).toEqual([startRequest("JIRA-456", { mode: "DRY_RUN" }), startRequest("ABC-123", { mode: "DRY_RUN" })])
    })

    test("should open the pull request a robot that failed for missing approvals was started from, from its details", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const pullRequestUrl = "https://github.com/acme/monorepo/pull/7"
      await setupStarts(page, withMissingApprovals(setupRepo), syncAndWaitForBranches, { ...FAILED, pullRequest: { number: 7, url: pullRequestUrl } })
      await expect(chip(page, "ABC-123")).toHaveText("Needs review")
      const popover = await hoverStatusChip(page, chip(page, "ABC-123"), "patronus-popover")
      const text = popover.getByTestId("patronus-needs-review")
      await expect(text).toHaveText(
        "The code owners did not approve the changes in pull request #7. Restart once they approve: the restart counts the approvals the pull request has by then.",
      )
      await text.getByRole("button", { name: "#7" }).click()
      expect(await getOpenedUrls(page)).toEqual([pullRequestUrl])
    })

    test('should say "Needs review" for a robot that failed for missing approvals, and start a new Safe Push from it', async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupStarts(page, withMissingApprovals(setupRepo), syncAndWaitForBranches, FAILED)
      await expect(chip(page, "ABC-123")).toHaveText("Needs review")
      await expect(chip(page, "ABC-123")).toHaveAttribute("data-color", "warning")

      const popover = await hoverStatusChip(page, chip(page, "ABC-123"), "patronus-popover")
      // the approvals count in the GitHub pull request: no Space merge request (deprecated)
      await expect(popover.getByTestId("patronus-needs-review")).toHaveText(
        "The code owners did not approve the changes. Get their approvals in the pull request of the branch, then start a new Safe Push from it: a restart has no pull request to count them in.",
      )
      await expect(popover.getByRole("button", { name: "Restart Safe Push" })).toHaveCount(0)
      await runAndWaitForAnswer(page, "execute", () => popover.getByRole("button", { name: "Safe Push", exact: true }).click())
      await expect(toastWith(page, "Safe Push started").locator("[data-slot=toast-description]")).toHaveText("ABC-123 → master")
      expect(await patronusActions(repo)).toEqual({ cancels: [], restarts: [], starts: [startRequest("ABC-123").sourceBranch] })
    })

    test("should close the branch preview for the Safe Push of its Patronus section", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupStarts(page, withMissingApprovals(setupRepo), syncAndWaitForBranches, FAILED)
      await expect(chip(page, "ABC-123")).toHaveText("Needs review")

      const preview = await openBranchPreview(page, "ABC-123")
      await runAndWaitForAnswer(page, "execute", () => preview.getByTestId("branch-preview-patronus").getByRole("button", { name: "Safe Push", exact: true }).click())
      // the start is the row's: the modal preview closes first, its progress shows in the row
      await expectClosed(preview)
      await expect(toastWith(page, "Safe Push started").locator("[data-slot=toast-description]")).toHaveText("ABC-123 → master")
      expect(await startedBranches(repo)).toEqual(["ABC-123"])
    })
  })

  test.describe("branches reviewed in GitHub pull requests", () => {
    /** issue_links mirrored to the GitHub repository `acme/monorepo`, with these pull requests and the profiles */
    async function setupGitHub(
      page: Page,
      setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
      syncAndWaitForBranches: () => Promise<unknown>,
      ...pullRequests: PullRequest[]
    ): Promise<TestRepositoryBuilder> {
      return setupGitHubWith(page, setupRepo, syncAndWaitForBranches, {}, ...pullRequests)
    }

    /**
     * `setupGitHub` with what the pre-check answers by branch (without, no review is needed: no `OWNERSHIP` files), whether
     * the rules dismiss stale reviews, and the answers of the fakes held or failed before the first sync (the session
     * reads the rules of an approved pull request right after the listing that has it)
     */
    async function setupGitHubWith(
      page: Page,
      setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
      syncAndWaitForBranches: () => Promise<unknown>,
      {
        reviewAnswers,
        syncOverrides,
        dismissStaleReviewsOnPush,
        gates,
      }: {
        reviewAnswers?: Record<string, PatronusReviewRequirement>
        syncOverrides?: SyncOverrides
        dismissStaleReviewsOnPush?: boolean
        gates?: { hold?: HeldAnswer[]; fail?: HeldAnswer[] }
      },
      ...pullRequests: PullRequest[]
    ): Promise<TestRepositoryBuilder> {
      const repo = await setupRepo("issue_links", {
        reviewAnswers,
        syncOverrides,
        patronus: { ...availableRobots(), githubRepository: "acme/monorepo" },
        patronusProfiles: { profiles: PROFILES },
        pullRequests: { ...availablePullRequests(...pullRequests), users: [{ login: "alice-gh", name: "Alice" }], dismissStaleReviewsOnPush },
      })
      if (gates !== undefined) {
        await repo.holdRemoteAnswers(gates)
      }
      await syncAndWaitForBranches()
      await expect(page.getByTestId("unassigned-commits-section")).toBeVisible()
      for (const it of pullRequests) {
        await expect(findBranchRow(page, it.headRefName.split("/").pop()!).getByTestId("pull-request-chip")).toBeVisible()
      }
      return repo
    }

    /** JIRA-456 on GitHub without a pull request, the code owners required */
    function setupRequiredReview(
      page: Page,
      setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
      syncAndWaitForBranches: () => Promise<unknown>,
    ): Promise<TestRepositoryBuilder> {
      return setupGitHubWith(page, setupRepo, syncAndWaitForBranches, { reviewAnswers: { "JIRA-456": REVIEW_REQUIRED } })
    }

    /** JIRA-456 with the open pull request #7 and no review needed (no `OWNERSHIP` files); its push goes to the remote */
    async function setupPullRequestStart(
      page: Page,
      setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
      syncAndWaitForBranches: () => Promise<unknown>,
      patch: Partial<PullRequest> = {},
      github: Parameters<typeof setupGitHubWith>[3] = {},
    ): Promise<TestRepositoryBuilder> {
      return setupGitHubWith(page, setupRepo, syncAndWaitForBranches, github, pullRequest("JIRA-456", 7, patch))
    }

    /** The Safe Push of JIRA-456 a comment on #7 starts now, as Patronus lists it */
    function robotOfComment(): PatronusRobot {
      return robot("JIRA-456", "pr-robot", {
        sourceRevision: null,
        startTime: Math.floor(Date.now() / 1000),
        pullRequest: { number: 7, url: "https://github.com/acme/monorepo/pull/7" },
      })
    }

    /** Broad Change chosen in the popover of JIRA-456, beside #7: the popover says it starts through the API */
    async function chooseBroadChangeBeside(page: Page, popover: Locator): Promise<void> {
      await chooseProfile(page, "Broad Change")
      await expect(popover.getByTestId("safe-push-beside-pull-request")).toHaveText(
        "Starts through the API with the profile, not from #7: #7 gets no comment, and Branch Deck closes it once merged.",
      )
    }

    /** The start of the popover: Patronus got the start of JIRA-456 with Broad Change through the API, #7 no comment */
    async function expectStartedBeside(page: Page, repo: TestRepositoryBuilder, popover: Locator): Promise<void> {
      await runAndWaitForAnswer(page, "execute", () => popoverStart(page).click())
      await expectClosed(popover)
      await expectJiraStarted(page, repo, { mergeProfileId: "broad" })
      expect(await comments(repo)).toEqual([])
    }

    /** The comments the app posted on #7 of the fake GitHub, by their text */
    function comments(repo: TestRepositoryBuilder): Promise<unknown[]> {
      return gitHubRequests(repo, "POST", "issues", 7, "comments")
    }

    /**
     * A click on the slot of JIRA-456 confirms first with the warning `testId` saying `text`, after one read of the rules
     * of master and before any comment; a warning, not a refusal: the start comments on #7
     */
    /** Enter in the popover starts the Safe Push of #7: the comment on it */
    async function startWithEnter(page: Page, repo: TestRepositoryBuilder): Promise<void> {
      await expect(popoverStart(page)).toBeFocused()
      await page.keyboard.press("Enter")
      await expect.poll(() => comments(repo)).toEqual([{ body: "/patronus merge --keep-source-branch" }])
    }

    async function expectWarnedStart(page: Page, repo: TestRepositoryBuilder, testId: string, text: string): Promise<void> {
      await slotSafePush(page, "JIRA-456").click()
      const popover = safePushPopover(page)
      await expect(popover).toHaveAttribute("data-decision", "confirm")
      await expect(popover.getByTestId(testId)).toHaveText(text)
      expect(await comments(repo)).toEqual([])
      await popoverStart(page).click()
      await expect.poll(() => comments(repo)).toEqual([{ body: "/patronus merge --keep-source-branch" }])
    }

    /**
     * The comment posted, then `listed` the robot Patronus lists from now on, and the clock of the session over the
     * engine's wait between its reads of the bot's reply and of the robots until the start answered (`answered`)
     */
    async function skipReplyWait(repo: TestRepositoryBuilder, answered: Promise<unknown>, listed?: PatronusRobot) {
      await expect.poll(async () => (await comments(repo)).length).toBe(1)
      // Patronus lists the robot the bot started from now on: a read of the list after the 👍 has it
      if (listed !== undefined) {
        await repo.setPatronus(availableRobots(listed))
      }
      await stepSessionClockUntil(repo, answered)
    }

    test("should start a Safe Push with a profile chosen beside the open pull request through the API, with no comment on it", async ({
      page,
      setupRepo,
      syncAndWaitForBranches,
    }) => {
      const repo = await setupPullRequestStart(page, setupRepo, syncAndWaitForBranches)
      const popover = await openSafePushWithProfile(page, "JIRA-456")
      // the default checks comment on #7
      await expect(popover.getByTestId("safe-push-profile")).toContainText("Default checks")
      await expect(popover.getByTestId("safe-push-from-pull-request")).toHaveText("Comments /patronus merge on #7: Patronus reports there and closes it once merged.")
      await chooseBroadChangeBeside(page, popover)
      await expect(popover.getByTestId("safe-push-from-pull-request")).toHaveCount(0)
      // the change needs no approval: none of #7 is missed
      await expect(popover.getByTestId("safe-push-review")).toHaveText("No code-owner review needed.")
      await expectStartedBeside(page, repo, popover)

      // it merged: Patronus closes no pull request it didn't start from, Branch Deck closes #7 saying with what
      const tip = await repo.revision("user-name/virtual/JIRA-456")
      const closed = nextAnswer(page, "execute")
      await repo.setPatronus({
        ...availableRobots(robot("JIRA-456", "started-1", { status: "success", sourceRevision: tip, finishTime: Math.floor(Date.now() / 1000) })),
        githubRepository: "acme/monorepo",
      })
      await emitTauriEvent(page, "tauri://focus")
      await expect(toastWith(page, "JIRA-456 merged into master")).toContainText("closes its pull request #7")
      await closed
      expect(gitHubWrites(await repo.getGitHubLog())).toEqual(
        expect.arrayContaining([
          ["POST", repoPath("issues", 7, "comments"), { body: "Landed in master with the Safe Push of this branch." }],
          ["PATCH", repoPath("pulls", 7), { state: "closed" }],
        ]),
      )
    })

    test("should start a Safe Push from the pull request with a /patronus merge comment", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupPullRequestStart(page, setupRepo, syncAndWaitForBranches)
      const started = robotOfComment()

      const popover = await openSafePushWithKey(page, "JIRA-456")
      await expect(popover.getByTestId("safe-push-from-pull-request")).toHaveText("Comments /patronus merge on #7: Patronus reports there and closes it once merged.")
      await expect(popover.getByTestId("safe-push-review")).toHaveText("No code-owner review needed.")
      // the comment runs the default checks; a profile would start through the API beside #7
      await expect(popover.getByTestId("safe-push-profile")).toContainText("Default checks")
      const answered = nextAnswer(page, "execute")
      await popoverStart(page).click()
      await skipReplyWait(repo, answered, started)

      await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
      // the own branch stays: the sync archives it once merged
      expect(await comments(repo)).toEqual([{ body: "/patronus merge --keep-source-branch" }])
      // the reply read is the one of the comment posted
      const posted = (await repo.getGitHubLog()).requests.findIndex(it => it.method === "POST" && it.path === repoPath("issues", 7, "comments"))
      const reads = (await repo.getGitHubLog()).requests.slice(posted + 1).filter(it => it.method === "GET" && it.path.startsWith(repoPath("issues", "comments")))
      expect(reads.length).toBeGreaterThan(0)
      // the start found it after the 👍, and the toast of the start names it
      await expect(toastWith(page, "Safe Push started").getByRole("button", { name: "Open in Patronus" })).toBeVisible()
      // the comment started it: no start through the API
      expect((await repo.getPatronusLog()).starts).toEqual([])

      const robotPopover = await hoverStatusChip(page, chip(page, "JIRA-456"), "patronus-popover")
      await robotPopover.getByRole("button", { name: "Open Pull Request #7" }).click()
      expect(await getOpenedUrls(page)).toContain("https://github.com/acme/monorepo/pull/7")
    })

    /**
     * Starts the Safe Push of JIRA-456 from #7: the 👍 comes, the minute of the reply runs out without the robot, and the
     * start holds its subject while the robot is looked for (every 15 s on the clock of the session)
     */
    async function startAcceptedWithoutRobot(page: Page, repo: TestRepositoryBuilder): Promise<void> {
      await openSafePushWithKey(page, "JIRA-456")
      await popoverStart(page).click()
      await expect.poll(async () => (await comments(repo)).length).toBe(1)
      await expect.poll(async () => (await gitHubRequests(repo, "GET", "issues", "comments", "*")).length).toBeGreaterThan(0)
      await repo.advanceBackendClock(60_000)
      await expect(slotSafePush(page, "JIRA-456")).toHaveText("Starting…")
      await expect(slotSafePush(page, "JIRA-456")).toHaveAttribute("aria-busy", "true")
      await expect(toastWith(page, "Safe Push started")).toHaveCount(0)
    }

    /**
     * The held start of #7: a second start opens no popover and posts nothing (the press that opened the popover of
     * `startAcceptedWithoutRobot`); then the engine finds the robot, which takes the slot of the start, and its toast
     * says it started
     */
    async function expectHeldUntilListed(page: Page, repo: TestRepositoryBuilder): Promise<void> {
      await findBranchRow(page, "JIRA-456").focus()
      await page.keyboard.press("s")
      await expectClosed(safePushPopover(page))
      expect(await comments(repo)).toEqual([{ body: "/patronus merge --keep-source-branch" }])

      const answered = nextAnswer(page, "execute")
      await repo.setPatronus({ ...availableRobots(robotOfComment()), githubRepository: "acme/monorepo" })
      await stepSessionClockUntil(repo, answered, 15_000)
      await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
      await expect(slotSafePush(page, "JIRA-456")).toHaveCount(0)
      await expect(toastWith(page, "Safe Push started")).toBeVisible()
      expect(await comments(repo)).toEqual([{ body: "/patronus merge --keep-source-branch" }])
    }

    /** JIRA-456 with the open pull request #7, its branch on the remote: nothing to push, the start is the comment alone */
    async function setupCommentStart(
      page: Page,
      setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
      syncAndWaitForBranches: () => Promise<unknown>,
    ): Promise<TestRepositoryBuilder> {
      const repo = await setupGitHubWith(page, setupRepo, syncAndWaitForBranches, {}, pullRequest("JIRA-456", 7))
      await pushedBefore(page, repo, ["JIRA-456"])
      return repo
    }

    /**
     * S and Enter start the Safe Push of #7: one comment; `meanwhile` runs once it is posted, then the robot the bot
     * started is listed and the start finds it
     */
    async function startFromCommentOnce(page: Page, repo: TestRepositoryBuilder, meanwhile: () => Promise<void> = () => Promise.resolve()): Promise<void> {
      const answered = nextAnswer(page, "execute")
      await openSafePushWithKey(page, "JIRA-456")
      await startWithEnter(page, repo)
      await meanwhile()
      await skipReplyWait(repo, answered, robotOfComment())
      await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
      expect(await comments(repo)).toEqual([{ body: "/patronus merge --keep-source-branch" }])
    }

    test("should hold a start Patronus accepted until it lists the robot: a repeat posts no second comment", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupCommentStart(page, setupRepo, syncAndWaitForBranches)
      // the 👍 comes, the fake Patronus lists the robot only later
      await startAcceptedWithoutRobot(page, repo)
      await expectHeldUntilListed(page, repo)
    })

    test("should keep holding a start Patronus accepted through a switch to another repository and back", async ({ page, setupRepo, syncAndWaitForBranches, otherRepository }) => {
      const repo = await setupRepo("issue_links", {
        patronus: { ...availableRobots(), githubRepository: "acme/monorepo" },
        pullRequests: availablePullRequests(pullRequest("JIRA-456", 7)),
      })
      await addRecentProject(page, otherRepository)
      await syncAndWaitForBranches()
      // nothing to push: the start is the comment alone
      await pushedBefore(page, repo, ["JIRA-456"])
      await expect(findBranchRow(page, "JIRA-456").getByTestId("pull-request-chip")).toBeVisible()
      await startAcceptedWithoutRobot(page, repo)

      // the user opens another repository and comes back: the start of #7 still holds its slot
      await switchRepository(page, otherRepository)
      await expect(findBranchRow(page, "JIRA-456")).toHaveCount(0)
      await switchRepository(page, repo.path)
      await expect(slotSafePush(page, "JIRA-456")).toHaveText("Starting…")
      await expect(slotSafePush(page, "JIRA-456")).toHaveAttribute("aria-busy", "true")
      // the look in the background went on in the repository of the start
      await expectHeldUntilListed(page, repo)
    })

    test("should push another branch while a start Patronus accepted looks for its robot, and go on holding the start", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupCommentStart(page, setupRepo, syncAndWaitForBranches)
      await startAcceptedWithoutRobot(page, repo)
      // the start holds what it lands of JIRA-456 only: the push of ABC-123 goes beside it
      await runAndWaitForAnswer(page, "execute", () => pushFromRowMenu(page, "ABC-123"))
      await expectPushedToRemote(repo, ["ABC-123"])
      await expect(slotSafePush(page, "JIRA-456")).toHaveText("Starting…")
      await expectHeldUntilListed(page, repo)
    })

    test("should comment once for a start pressed during a sync, the sync ending once", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupCommentStart(page, setupRepo, syncAndWaitForBranches)
      const previousCount = await pressSyncHeld(page, repo)
      // the start needs nothing the sync writes: its comment goes while the sync runs
      await startFromCommentOnce(page, repo, () => releaseHeldSync(page, repo, previousCount))
    })

    test("should post no comment while bd runs the Safe Push of the branch, and comment once after it ended", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupCommentStart(page, setupRepo, syncAndWaitForBranches)
      // an agent's `brd safe-push JIRA-456` of another process holds what the start of #7 lands
      await repo.setForeignOperation({ kind: "land", subject: { kind: "branch", name: "JIRA-456" }, mode: "rebaseAutosquash", profile: { kind: "default" } })
      const slot = slotSafePush(page, "JIRA-456")
      await expect(slot).toHaveText("bd: Safe Push of JIRA-456…")
      await findBranchRow(page, "JIRA-456").focus()
      await page.keyboard.press("s")
      await expect(toastWith(page, "Safe Push of JIRA-456 can't start")).toBeVisible()
      await expectClosed(safePushPopover(page))
      expect(await comments(repo)).toEqual([])

      // its record left the registry: the start of #7 comments once
      await repo.setForeignOperation(null)
      await expect(slot).not.toHaveAttribute("aria-busy", "true")
      await startFromCommentOnce(page, repo)
    })

    test("should say why Patronus refused the comment", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      expectErrorLog(page, /^Cannot start the Safe Push of JIRA-456: Patronus rejected the comment on pull request #7/)
      const repo = await setupPullRequestStart(page, setupRepo, syncAndWaitForBranches)
      // the bot answers 👎 and says why in a comment of its own
      await repo.setPatronusReplies({ 7: { status: "rejected", reason: "Patronus did not start the robot due to an error. A robot is already running for the branch." } })

      // nothing to say: the click comments at once, and the engine reads the reply right after the comment
      await runAndWaitForAnswer(page, "execute", () => slotSafePush(page, "JIRA-456").click())
      const error = toastWith(page, "Cannot start the Safe Push")
      await expect(error).toContainText("A robot is already running for the branch.")
      await expect(chip(page, "JIRA-456")).toHaveCount(0)
    })

    test("should warn before a push that dismisses the approvals of the pull request", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      // the rules of the repository dismiss stale reviews
      const approved = { reviewers: [reviewer("alice", "approved")] }
      const repo = await setupPullRequestStart(page, setupRepo, syncAndWaitForBranches, approved, { dismissStaleReviewsOnPush: true })

      // the approvals of alice don't count for Patronus, the push dismisses them: the click says so first; the session
      // read the rules of master once, after the listing that has the approval
      await expectWarnedStart(
        page,
        repo,
        "safe-push-dismisses",
        "The push dismisses the approvals of #7: the rules of the repository dismiss stale reviews when new commits are pushed.",
      )
      expect(await gitHubRequests(repo, "GET", "rules", "branches", "master")).toHaveLength(1)
    })

    test("should wait for the rules before a push into an approved pull request: Enter must not dismiss its approvals", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const approved = { reviewers: [reviewer("alice", "approved")] }
      const repo = await setupPullRequestStart(page, setupRepo, syncAndWaitForBranches, approved, { gates: { hold: ["branchRules"] } })

      const popover = await openSafePushWithKey(page, "JIRA-456")
      const status = popover.getByTestId("safe-push-status")
      await expect(status).toHaveAttribute("data-kind", "wait")
      await expect(status).toHaveText("Checking whether the push keeps the approvals of #7…")
      await expect(popoverStart(page)).toBeDisabled()
      // Enter while the rules load pushes nothing
      await page.keyboard.press("Enter")
      await repo.holdRemoteAnswers({ release: ["branchRules"] })
      // the rules keep the approvals: the start, and no warning
      await expect(popoverStart(page)).toBeEnabled()
      await expect(status).toHaveCount(0)
      await expect(popover.getByTestId("safe-push-dismisses")).toHaveCount(0)
      // only the Enter after the rules starts it
      await startWithEnter(page, repo)
    })

    /**
     * #7 approved by alice, and every read of the rules of master fails (the fake fails it: "the fixture fails this
     * read") until the test releases it. The push of the start runs through the test server (`origin` is the repository
     * itself), not answered in the page
     */
    async function setupUnreadableRules(
      page: Page,
      setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
      syncAndWaitForBranches: () => Promise<unknown>,
    ): Promise<TestRepositoryBuilder> {
      const approved = pullRequest("JIRA-456", 7, { reviewers: [reviewer("alice", "approved")] })
      return setupGitHubWith(page, setupRepo, syncAndWaitForBranches, { gates: { fail: ["branchRules"] } }, approved)
    }

    test("should confirm a push into an approved pull request whose rules can't be read, never reading them as keeping the approvals", async ({
      page,
      setupRepo,
      syncAndWaitForBranches,
    }) => {
      const repo = await setupUnreadableRules(page, setupRepo, syncAndWaitForBranches)

      // the click has something to say: the popover, not a start
      await expectWarnedStart(
        page,
        repo,
        "safe-push-rules-unknown",
        "Cannot check whether the push keeps the approvals of #7: the fixture fails this read. Patronus counts them when the robot starts.",
      )
    })

    test("should ask again for the rules a start couldn't read, and start with the key once GitHub gives them", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupUnreadableRules(page, setupRepo, syncAndWaitForBranches)

      const first = await openSafePushWithKey(page, "JIRA-456")
      await expect(first.getByTestId("safe-push-rules-unknown")).toContainText("Cannot check whether the push keeps the approvals of #7: the fixture fails this read.")
      await page.keyboard.press("Escape")
      await expectClosed(first)
      expect(await gitHubRequests(repo, "GET", "rules", "branches", "master")).toEqual([])

      // a failed read is not kept: the next start asks GitHub again, which answers that the push keeps the approvals
      await repo.holdRemoteAnswers({ release: ["branchRules"] })
      const popover = await openSafePushWithKey(page, "JIRA-456")
      await expect.poll(async () => (await gitHubRequests(repo, "GET", "rules", "branches", "master")).length).toBe(1)
      await expect(popover.getByTestId("safe-push-rules-unknown")).toHaveCount(0)
      await startWithEnter(page, repo)
    })

    test.describe("a push that dismisses the approvals Patronus counts", () => {
      /** #7 approved by the code owner Patronus counts, and the rules dismiss stale reviews; JIRA-456 has commits the remote lacks */
      async function setupApproved(page: Page, setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>, syncAndWaitForBranches: () => Promise<unknown>) {
        const approved = pullRequest("JIRA-456", 7, { reviewers: [reviewer("pshah", "approved")] })
        const repo = await setupApprovalsDismissedByPush(setupRepo, syncAndWaitForBranches, "JIRA-456", approved)
        await expect(findBranchRow(page, "JIRA-456").getByTestId("pull-request-chip")).toBeVisible()
        return repo
      }

      test("should refuse the click with the push alone in its toast", async ({ page, setupRepo, syncAndWaitForBranches }) => {
        const repo = await setupApproved(page, setupRepo, syncAndWaitForBranches)
        await slotSafePush(page, "JIRA-456").click()
        // the robot would start without the approvals and fail: no start, the push is the step before it
        const refused = toastWith(page, "Safe Push of JIRA-456 can't start")
        await expect(refused).toContainText("The push dismisses the approvals of #7: push first, then ask for the review again")
        await runAndWaitForAnswer(page, "execute", () => refused.getByRole("button", { name: "Push Branch", exact: true }).click())
        await expectPushedToRemote(repo, ["JIRA-456"])
        // the push was the step it offered: no Push is left that pushes nothing
        await expectClosed(refused)
        expect(await comments(repo)).toEqual([])
      })

      test("should say in the popover why it can't start, and push alone from it", async ({ page, setupRepo, syncAndWaitForBranches }) => {
        const repo = await setupApproved(page, setupRepo, syncAndWaitForBranches)
        const popover = await openSafePushWithKey(page, "JIRA-456")
        const status = popover.getByTestId("safe-push-status")
        await expect(status).toHaveAttribute("data-kind", "refuse")
        await expect(status).toHaveText("The push dismisses the approvals of #7: push first, then ask for the review again")
        await expect(popoverStart(page)).toBeDisabled()
        await runAndWaitForAnswer(page, "execute", () => popover.getByTestId("safe-push-push-only").click())
        await expectPushedToRemote(repo, ["JIRA-456"])
        expect(await comments(repo)).toEqual([])
      })
    })

    test("should not offer a Safe Push of a draft pull request: its step opens it, a dry run runs", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupGitHub(page, setupRepo, syncAndWaitForBranches, pullRequest("JIRA-456", 7, { isDraft: true, reviewers: [reviewer("alice", "approved")] }))

      // the state in the Status cell, quiet, opening the pull request it waits in; no action in the slot
      const slot = findBranchRow(page, "JIRA-456").getByTestId("next-step-slot")
      await expect(slot).toHaveAttribute("data-step", "draft")
      await expect(slot.getByTestId("next-step")).toHaveCount(0)
      const wait = getRowWait(findBranchRow(page, "JIRA-456"))
      await expect(wait).toHaveText("Draft")
      await expect(wait).toHaveAttribute("data-tone", "quiet")
      await wait.hover()
      await expect(page.getByTestId("step-wait-hover")).toHaveText("#7 is a draft: Patronus merges it once it is ready for review. Open Pull Request #7O")
      await wait.click()
      expect(await getOpenedUrls(page)).toEqual([pullRequest("JIRA-456", 7).url])

      await findBranchRow(page, "JIRA-456").click({ button: "right" })
      await expectMenuSafePushRefused(page, "#7 is a draft: Patronus merges it once it is ready for review")
      await expect(page.getByRole("menuitem", { name: "Safe Push With Profile…", exact: true })).toBeDisabled()
      // a dry run pushes nothing into the target: a draft doesn't hold it back, it comments on the pull request
      await page.getByRole("menuitem", { name: "Dry Run", exact: true }).click()
      await expect.poll(() => comments(repo)).toEqual([{ body: "/patronus dry-run" }])
    })

    test("should offer no Safe Push of a branch whose pull request merged", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await setupGitHub(page, setupRepo, syncAndWaitForBranches, pullRequest("JIRA-456", 7, { state: "merged" }))

      await expect(findBranchRow(page, "JIRA-456").getByTestId("next-step-slot")).toHaveAttribute("data-step", "none")
      await findBranchRow(page, "JIRA-456").click({ button: "right" })
      await expectMenuSafePushRefused(page, "Pull request #7 is merged")
      for (const name of ["Safe Push With Profile…", "Dry Run"]) {
        await expect(page.getByRole("menuitem", { name, exact: true })).toBeDisabled()
      }
    })

    test("should offer to create the pull request the approvals count in, and no start Patronus would fail", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupRequiredReview(page, setupRepo, syncAndWaitForBranches)

      // not pushed yet: Patronus judges its local commits; it needs the code owners, whose approvals count in a pull request
      // the dialog opens at once: its Create pushes the branch, a dialog closed without one pushes nothing
      const dialog = await openCreatePullRequestFromSlot(page)
      await expect(dialog).toBeVisible()
      await expect(dialog.getByTestId("create-pull-request-submit")).toHaveText(/^Create Pull Request/)
      // Patronus names the code owner without a GitHub login: the user finds the person
      const suggestions = dialog.getByTestId("create-pull-request-suggestions")
      await expect(suggestions.getByRole("button")).toHaveText(["Alice"])
      const searches = await recordCommand(page, "search_github_users")
      await suggestions.getByRole("button", { name: "Alice" }).click()
      await expect(dialog.getByTestId("create-pull-request-reviewer-search")).toHaveValue("Alice")
      await page.getByRole("option", { name: /alice-gh/ }).click()
      expect(searches.at(-1)).toEqual(expect.objectContaining({ query: "Alice" }))
      await page.keyboard.press("Escape")
      await expectClosed(dialog)
      expect(await getOpenedUrls(page)).toEqual([])
      expect(await pushedBranches(repo)).toEqual([])

      // Patronus would fail the robot at once: the menu says why, S says it in a toast, nothing starts
      await findBranchRow(page, "JIRA-456").click({ button: "right" })
      const menuItem = page.getByRole("menu").getByRole("menuitem", { name: "Safe Push S", exact: true })
      await expect(menuItem).toBeDisabled()
      await page.keyboard.press("Escape")
      await expectClosed(page.getByRole("menu"))
      await findBranchRow(page, "JIRA-456").focus()
      await page.keyboard.press("s")
      await expect(toastWith(page, "Safe Push of JIRA-456 needs a pull request")).toContainText("Code owners must approve in it: Editor Release Team")
      await expectClosed(safePushPopover(page))
      expect((await repo.getPatronusLog()).starts).toEqual([])
    })

    test("should open the Safe Push popover without review from the pull request dialog", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupRequiredReview(page, setupRepo, syncAndWaitForBranches)

      const dialog = await openCreatePullRequestFromSlot(page)
      await dialog.getByRole("button", { name: "Safe Push Without Review…" }).click()
      await expectClosed(dialog)
      // the popover of the row, without review: the profile has to be chosen
      const popover = await expectPopoverWithoutReview(page, "Editor Release Team")
      const start = popoverStart(page)
      await expect(start).toHaveText("Safe Push Without Review")
      await expect(start).toBeDisabled()

      await chooseProfile(page, "Broad Change")
      await expect(popover.getByTestId("safe-push-profile-note")).toHaveText(
        "Patronus tells only when the robot starts whether Broad Change skips the code-owner review: if it doesn't, the Safe Push fails at once.",
      )
      await expect(start).toBeEnabled()
      await runAndWaitForAnswer(page, "execute", () => start.click())
      await expectClosed(popover)
      await expectJiraStarted(page, repo, { mergeProfileId: "broad" })
    })

    test("should start Safe Push Without Review of a branch whose approvals in its open pull request are missing through the API, with no comment on it", async ({
      page,
      setupRepo,
      syncAndWaitForBranches,
    }) => {
      const repo = await setupPullRequestStart(page, setupRepo, syncAndWaitForBranches, {}, { reviewAnswers: { "JIRA-456": REVIEW_REQUIRED } })
      // the approvals in #7 are missing: a profile that skips the code-owner review starts beside it
      await waitForStepFacts(findBranchRow(page, "JIRA-456").getByTestId("next-step-slot"))
      await findBranchRow(page, "JIRA-456").click({ button: "right" })
      await openSubmenu(page, "Patronus")
      await page.getByRole("menuitem", { name: "Safe Push Without Review…" }).click()
      const popover = await expectPopoverWithoutReview(page, "Editor Release Team")
      await chooseBroadChangeBeside(page, popover)
      await expectStartedBeside(page, repo, popover)
    })

    test.describe("the pull request the approvals count in", () => {
      const CODE_OWNERS: PatronusReviewRequirement = {
        ...REVIEW_REQUIRED,
        groups: [{ ...REVIEW_REQUIRED.groups[0]!, reviewers: [{ fullName: "Alice", username: "alice", githubLogin: "alice-gh", available: true, suggested: true }] }],
      }

      test("should ask the code owner Patronus names, and the row then awaits the review in the pull request", async ({ page, setupRepo, syncAndWaitForBranches }) => {
        const repo = await setupRepo("issue_links", {
          patronus: { ...availableRobots(), githubRepository: "acme/monorepo" },
          pullRequests: { ...availablePullRequests(), users: [{ login: "alice-gh", name: "Alice" }], nextNumber: 7 },
        })
        await repo.setReviewAnswers({ answers: { "JIRA-456": CODE_OWNERS } })
        await syncAndWaitForBranches()

        const dialog = await openCreatePullRequestFromSlot(page)
        const slot = findBranchRow(page, "JIRA-456").getByTestId("next-step-slot")
        // one suggested reviewer of each group is chosen at once
        await expect(dialog.getByTestId("create-pull-request-reviewers").locator("[data-slot=combobox-chip]")).toHaveText(["alice-gh"])
        await runAndWaitForAnswer(page, "execute", () => dialog.getByTestId("create-pull-request-submit").click())
        await expectClosed(dialog)
        // pushed first: GitHub opens a pull request of a branch it has
        await expectPushedToRemote(repo, ["JIRA-456"])
        const writes = gitHubWrites(await repo.getGitHubLog())
        expect(writes).toContainEqual(["POST", repoPath("pulls"), expect.objectContaining({ head: "user-name/virtual/JIRA-456" })])
        expect(writes).toContainEqual(["POST", repoPath("issues", 7, "assignees"), { assignees: ["user-name"] }])
        expect(writes).toContainEqual(["POST", repoPath("pulls", 7, "requested_reviewers"), { reviewers: ["alice-gh"] }])
        // the approvals count in it: the row waits for the code owner asked there, whom its hover names
        await expect(slot).toHaveAttribute("data-step", "awaiting")
        const wait = getRowWait(findBranchRow(page, "JIRA-456"))
        await expect(wait).toHaveText("Awaiting review")
        await wait.hover()
        await expect(page.getByTestId("step-wait-hover")).toContainText("Awaiting Alice")
      })

      test("should open GitHub's form without a token GitHub accepts", async ({ page, setupRepo, syncAndWaitForBranches }) => {
        const repo = await setupRepo("issue_links", {
          patronus: { ...availableRobots(), githubRepository: "acme/monorepo" },
          pullRequests: unavailablePullRequests({ status: "signedOut" }),
        })
        await syncAndWaitForBranches()
        await runAndWaitForAnswer(page, "execute", () => pushFromRowMenu(page, "JIRA-456"))
        await expectPushedToRemote(repo, ["JIRA-456"])
        await pushedToast(page, "JIRA-456").getByRole("button", { name: "Create Pull Request…" }).click()
        const dialog = createPullRequestDialog(page)
        await expect(dialog.getByTestId("create-pull-request-unavailable")).toContainText("No GitHub token to see pull requests: GitHub's form opens the pull request instead.")
        // the toast closed with its action: it would lie over the footer of the dialog
        await expectClosed(pushedToast(page, "JIRA-456"))
        await expect(dialog.getByTestId("create-pull-request-submit")).toHaveCount(0)
        await expect(dialog.getByTestId("create-pull-request-reviewers")).toHaveCount(0)
        await expect(dialog.getByTestId("create-pull-request-assign")).toHaveCount(0)
        // the text of its commits fills the form first (under load it comes after the dialog)
        await expect(dialog.getByTestId("create-pull-request-title")).toHaveValue("JIRA-456 Fix database connection pool timeout")
        await dialog.getByTestId("create-pull-request-on-github").click()
        await expectClosed(dialog)
        // the text of its commits, and no assignee: nobody is known without a token
        const form =
          /^https:\/\/github\.com\/acme\/monorepo\/compare\/master\.\.\.user-name\/virtual\/JIRA-456\?expand=1&title=JIRA-456\+Fix\+database\+connection\+pool\+timeout&body=[^&]+$/
        expect(await getOpenedUrls(page)).toEqual([expect.stringMatching(form)])
      })
    })
  })

  test.describe("pushing into a branch whose Safe Push runs", () => {
    let repo: TestRepositoryBuilder
    test.beforeEach(async ({ page, setupRepo, syncAndWaitForBranches }) => {
      // the robot runs on an older commit: the branch changed since, Restart (which pushes first) tests it as it is
      repo = await setupRobots(page, setupRepo, syncAndWaitForBranches, OLDER)
    })

    test("should offer no push: it won't land, and the menu says why", async ({ page }) => {
      const pushes = await recordCommand(page, "execute")
      const row = findBranchRow(page, "JIRA-456")
      // no push: the Safe Push slot offers the restart of the robot of the older commit (row 1‴), which pushes first; the
      // Status cell shows the robot
      await expectNothingToPush(row)
      await expect(row.getByTestId("next-step-slot")).toHaveAttribute("data-step", "restart")
      // P does nothing on the row
      await row.focus()
      await page.keyboard.press("p")

      await expectPushHeldInMenu(page, "JIRA-456", "A Safe Push of JIRA-456 is running: wait until it merges, or restart it on the current branch")
      expect(pushes).toHaveLength(0)
      expect(await pushedBranches(repo)).toEqual([])
    })

    test("should open and restart the robot from the description of the preview's push, which says why it can't push", async ({ page }) => {
      const held = await holdRemotePushes(repo)
      const preview = await openBranchPreview(page, "JIRA-456")
      await preview.getByTestId("push-button").hover()
      const description = page.getByTestId("push-description")
      await expect(description).toContainText("A Safe Push of JIRA-456 is running: wait until it merges, or restart it on the current branch")
      const actions = description.getByTestId("push-hold-actions")
      await actions.getByRole("button", { name: "Open in Patronus" }).click()
      expect(await getOpenedUrls(page)).toEqual([OLDER.url])
      let atPush!: PatronusLog
      await runAndWaitForRestart(page, async () => {
        await actions.getByRole("button", { name: "Restart Safe Push" }).click()
        atPush = await patronusAtPush(repo, held)
      })
      await expect(page.locator("[data-slot=toast]", { hasText: "Safe Push restarted" })).toBeVisible()
      await expectCancelPushRestart(repo, atPush)
    })

    test("should cancel the robot, push and restart it on the pushed commit, from Restart Safe Push", async ({ page }) => {
      const held = await holdRemotePushes(repo)

      let atPush!: PatronusLog
      await runAndWaitForRestart(page, async () => {
        await pushAndRestartFromMenu(page)
        atPush = await patronusAtPush(repo, held)
      })
      // the restart is the action: one toast says it, and opens the restarted robot
      const toast = page.locator("[data-slot=toast]", { hasText: "Safe Push restarted" })
      await expect(toast).toBeVisible()
      await expectCancelPushRestart(repo, atPush)
      await expect(page.locator("[data-slot=toast]")).toHaveCount(1)
      await toast.getByRole("button", { name: "Open in Patronus" }).click()
      expect(await getOpenedUrls(page)).toEqual([robotUrl("restarted-1")])
      await expect(chip(page, "JIRA-456")).toHaveAccessibleName(/^Safe Push: Running, /)
    })

    test("should restart a robot canceled for a push the remote refused once the toast pushes", async ({ page }) => {
      // the remote branch of JIRA-456 is at the baseline, and someone pushed a commit onto it since the row looked: the
      // first push finds it moved, with that commit to drop
      await pushedBefore(page, repo, ["JIRA-456"], { lacking: 3 })
      await repo.commitOnRemote(virtualBranch("JIRA-456"), THEIR_COMMIT)
      await pushAndRestartFromMenu(page)
      const toast = page.locator("[data-slot=toast]", { hasText: "JIRA-456 changed on the remote" })
      await expect(toast).toContainText("The Safe Push is canceled: the push restarts it.")
      expect(await patronusActions(repo)).toEqual({ cancels: [OLDER.id], restarts: [], starts: [] })

      await toast.getByRole("button", { name: "Force Push Branch" }).click()
      await confirmForcePush(page, "Force Push Branch (3)")

      // canceled now: the restart takes the pushed commit, in the toast of the push
      await expect(pushedToast(page, "JIRA-456").locator("[data-slot=toast-description]")).toHaveText(/ · Safe Push restarted$/)
      // canceled once: the push that went through restarts it
      expect(await patronusActions(repo)).toEqual({ cancels: [OLDER.id], restarts: [OLDER.id], starts: [] })
      // the force push replaced their commit with the branch
      await expectPushedToRemote(repo, ["JIRA-456"])
    })
  })

  test.describe("a push the page's checks did not see", () => {
    test("should push nothing into a branch whose Safe Push started after the page's list: Rust refuses it, and the toast says why", async ({
      page,
      setupRepo,
      syncAndWaitForBranches,
    }) => {
      expectErrorLog(page, /^Cannot push branch JIRA-456: Nothing was pushed: A Safe Push of JIRA-456 is running/)
      // the page loaded with no robot; one started since (the IDE, bd), which the page learns of at its next poll
      const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
      await repo.setPatronus(availableRobots(RUNNING))
      const row = findBranchRow(page, "JIRA-456")
      const notPushed = row.getByRole("cell", { name: "not pushed" })
      await expect(notPushed).toBeVisible()

      // the push goes to the backend, which reads the user's robots itself before it pushes
      await pushFromRowMenu(page, "JIRA-456")
      const toast = page.locator("[data-slot=toast]", { hasText: "Cannot push branch JIRA-456" })
      await expect(toast).toContainText(
        "Nothing was pushed: A Safe Push of JIRA-456 is running: a push moves the branch it took its commit from, so it won't land and fails the Safe Push at the end. Wait until it merges, or restart it on the current branch",
      )
      // nothing reached the remote: the branch is still not pushed; the backend asked one full list for the push, after
      // the page's one at load
      await expect(notPushed).toBeVisible()
      expect((await repo.getPatronusLog()).requests.list).toBe(2)
    })
  })
})

test.describe("a Safe Push someone else started", () => {
  test("should show a Safe Merge a colleague started on a pushed branch with who started it, and refuse its push while it runs", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    await pushBranchFromRow(page, "JIRA-456")
    await repo.commit("(JIRA-456) Raise the pool size", { "pool.cfg": "size=50\n" }, 1704182460)
    await runAndWaitForSync(page, () => syncFromMenu(page))
    // a reviewer starts Safe Merge from the merge request of the pushed branch: no list of the user's robots has it
    await repo.setPatronus(availableRobots(robot("JIRA-456", "reviewers-robot", { name: "JIRA-456 fix the pool", startedBy: "Jane Doe" })))
    const overview = await openLandingOverview(page)
    await runAndWaitForAnswer(page, "refresh_facts", () => overview.getByTestId("patronus-refresh").click())
    await leaveLandingOverview(page)
    const queries = (await repo.getPatronusLog()).requests.listQueries
    expect(queries.some(query => query.sourceBranch === virtualBranch("JIRA-456") && query.owner === undefined)).toBe(true)

    const details = await hoverStatusChip(page, chip(page, "JIRA-456"), "patronus-popover")
    await expect(details.getByTestId("patronus-name")).toHaveText("JIRA-456 fix the pool")
    await expect(details.getByTestId("patronus-started-by")).toHaveText("Jane Doe")
    await page.keyboard.press("Escape")
    await expectClosed(details)
    await page.mouse.move(0, 0)

    const pushes = await recordCommand(page, "execute")
    await expectPushHeldInMenu(page, "JIRA-456", "A Safe Push of JIRA-456 that Jane Doe started is running: wait until it merges, or restart it on the current branch")
    // P does nothing on the row
    const row = findBranchRow(page, "JIRA-456")
    await row.focus()
    await page.keyboard.press("p")
    expect(pushes).toHaveLength(0)
    expect(await remotePushes(repo)).toEqual([["JIRA-456"]])
  })
})
