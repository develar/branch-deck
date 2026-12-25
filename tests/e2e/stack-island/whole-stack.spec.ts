// @spec openspec/specs/branch/whole-stack/spec.md
import type { Locator, Page } from "@playwright/test"
import type { PatronusReviewRequirement, PatronusRobot } from "../../../src/lib/bindings"
import type { BranchReviewWindowData } from "../../../src/types/sub-window"
import { test, expect } from "../fixtures/test-fixtures"
import { findBranchRow, getLandingNode, getRowWait } from "../helpers/branch-helpers"
import { readClipboard } from "../helpers/clipboard-helpers"
import { expectWaitingForTheFirstSync, releaseTheFirstSync, reloadWarm } from "../helpers/common-setup"
import {
  AWAITING_CODE_OWNER,
  NOT_EVALUATED,
  ROBOTS_NOW,
  availableRobots,
  expectPatronusStarts,
  mergeRunningRobot,
  mergeRunningRobots,
  minutes,
  robot,
  setupRunningRobot,
  wholeStackStartRequest,
} from "../helpers/patronus-helpers"
import {
  availablePullRequests,
  createPullRequestDialog,
  type GitHubFixture,
  getOpenedUrls,
  gitHubRequests,
  gitHubWrites,
  pullRequest,
  requestReviewFromSearch,
  reviewer,
  stackPullRequest,
  withStackPullRequests,
} from "../helpers/pull-request-helpers"
import { branchOf, expectPushedToRemote, holdRemotePushes, pushedBefore, pushedBranches, remotePushes, STACKED_BRANCHES, stackBranchOf } from "../helpers/push-helpers"
import {
  clickStatusChipAfterHover,
  hoverStatusChip,
  landingRow,
  leaveLandingOverview,
  openBranchPreview,
  openLandingOverview,
  pushBranchFromRow,
} from "../helpers/review-status-helpers"
import { openReviewWindow, pressAndExpectReviewOpened } from "../helpers/review-window-helpers"
import {
  chooseProfile,
  expectDisabledItems,
  expectLandedActions,
  expectPopoverAtSlot,
  expectPopoverWithoutReview,
  popoverStart,
  safePushPopover,
  slotSafePush,
} from "../helpers/safe-push-helpers"
import { closeMenus, openSubmenu } from "../helpers/selection-helpers"
import type { SetupRepoOptions } from "../helpers/setup-options"
import { getOpenedSubWindows, openLinkedSubWindow } from "../helpers/sub-window-helpers"
import { emitTauriEvent, moveClockUntil, runAndWaitForAnswer, runAndWaitForSync } from "../helpers/sync-helpers"
import type { HeldAnswer, TestRepositoryBuilder } from "../helpers/test-repository"
import { closeToast } from "../helpers/toast-helpers"
import { expectClosed, waitForStepFacts, openTooltip } from "../helpers/wait-helpers"

/** The island of the stack on `root` */
function island(page: Page, root: string): Locator {
  return page.locator(`[data-testid="stack-island"][data-stack-root="${root}"]`)
}

/** Opens the "⋯" of the island of `root` */
async function openIslandMenu(page: Page, root: string): Promise<void> {
  await island(page, root)
    .getByRole("button", { name: `More actions for the ${root} stack` })
    .click()
}

/** Opens "Stack ›" of the menu of a branch of the stack, its root's too (the right-click on its row), whose section "Whole Stack" has the actions of the whole stack */
async function openWholeStackSubmenu(page: Page, root: string): Promise<void> {
  await findBranchRow(page, root).click({ button: "right" })
  await openSubmenu(page, "Stack")
}

/**
 * stacked_branches, whose auth forks (no island), with the pull request #12 of its whole stack, which its code owner has
 * to approve and nobody asked yet: the popover of Request Review… and the slot of the root's row, where it opens
 */
async function setupUnaskedSmallStack(
  page: Page,
  setupRepo: (template: string, options?: SetupRepoOptions) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<void>,
): Promise<{ repo: TestRepositoryBuilder; popover: Locator; rootSlot: Locator }> {
  const repo = await setupUnaskedStackPullRequest(setupRepo, syncAndWaitForBranches, "stacked_branches", "auth")
  return { repo, popover: page.getByTestId("request-review-popover"), rootSlot: findBranchRow(page, "auth").getByTestId("next-step-slot") }
}

/**
 * "Request Review…" of the section "Whole Stack" of the open submenu "Stack ›": the root's own Request Review… is in the
 * menu around it, disabled, while the root has no pull request of its own
 */
function wholeStackRequestReview(page: Page): Locator {
  return page.getByRole("menu", { name: "Stack", exact: true }).getByRole("group", { name: "Whole Stack" }).getByRole("menuitem", { name: "Request Review…" })
}

/** "Request Review…" of "Whole Stack ›" of the root's menu: its popover, which asks on #12, without code owners yet */
async function openWholeStackRequestReview(page: Page, root: string): Promise<Locator> {
  await openWholeStackSubmenu(page, root)
  await wholeStackRequestReview(page).click()
  const popover = page.getByTestId("request-review-popover")
  await expect(popover).toContainText("Request a review on #12")
  await expect(popover.getByTestId("request-review-candidates")).toHaveCount(0)
  return popover
}

/** "Review Whole Stack" of the island's "⋯": the review window of the whole air stack, linked to the main window */
async function openWholeStackReview(page: Page): Promise<Page> {
  await openIslandMenu(page, "air")
  return openLinkedSubWindow(page, await pressAndExpectReviewOpened(page, () => page.getByRole("menuitem", { name: "Review Whole Stack" }).click(), 1))
}

/** No pull request yet, the code owner Priya Shah a collaborator; the next pull request created is #12 */
const BEFORE_STACK_PULL_REQUEST: GitHubFixture = { ...availablePullRequests(), users: [{ login: "pshah", name: "Priya Shah" }], nextNumber: 12 }

/** The pull requests GitHub closed, by number, as the log has them: a comment, then the close */
async function closedPullRequests(repo: TestRepositoryBuilder): Promise<number[]> {
  const writes = gitHubWrites(await repo.getGitHubLog())
  return writes.filter(([method, , body]) => method === "PATCH" && (body as { state?: string }).state === "closed").map(([, path]) => Number(path.split("/").at(-1)))
}

/** The comments GitHub got, by pull request number */
async function pullRequestComments(repo: TestRepositoryBuilder): Promise<[number, string][]> {
  const writes = gitHubWrites(await repo.getGitHubLog())
  return writes
    .filter(([method, path]) => method === "POST" && path.endsWith("/comments"))
    .map(([, path, body]) => [Number(path.split("/").at(-2)), (body as { body: string }).body])
}

/**
 * stack_island with Patronus and no robot, the stack branch of air on the remote without the 2 newest commits of the
 * sync, the header's push taking it along with the 7 branches: from then on every derivation of the view of the robots
 * fails, so the session shows the view of these robots and this table
 */
async function islandOfFailingViews(
  page: Page,
  setupRepo: (template: string, options?: SetupRepoOptions) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<void>,
): Promise<{ repo: TestRepositoryBuilder; push: Locator }> {
  const repo = await setupRepo("stack_island", { patronus: availableRobots() })
  await syncAndWaitForBranches()
  await pushedBefore(page, repo, [stackBranchOf("air")], { lacking: 2 })
  const push = islandPush(page, "air")
  await expect(push).toHaveAccessibleName("Push with Children (8 branches)")
  await repo.holdRemoteAnswers({ fail: ["repositoryView"] })
  return { repo, push }
}

/** The push of the header of the island of `root` (Push with Children, and the push of its stack branch alone) */
/** The node of the header of the island of `root`: of the whole stack, its kind in `data-kind` */
function islandNode(page: Page, root: string): Locator {
  return island(page, root).getByTestId("stack-island-node").getByTestId("lane-node")
}

function islandPush(page: Page, root: string): Locator {
  return island(page, root).getByTestId("stack-island-push")
}

/** A running Safe Push of the whole stack of `root`, on its stack branch as the sync built it */
function wholeStackRobot(root: string, id: string, patch: Partial<PatronusRobot> = {}): PatronusRobot {
  return robot(root, id, { name: `Safe Push of the whole ${root} stack`, branchName: null, stackRoot: root, ...patch })
}

/** The robot of the whole auth stack that the fake Patronus started (`started-1`), merged at `finishTime` */
function mergedWholeAuthStack(finishTime: number): PatronusRobot {
  return wholeStackRobot("auth", "started-1", { sourceRevision: "", status: "success", finishTime })
}

/**
 * stack_island reviewed on GitHub, synced: Patronus asked about the stack branch says Code Insight has to approve
 * the whole stack, in a pull request it doesn't have yet. Returns the slot of the header, whose step creates it
 */
async function setupAwaitingCodeOwner(
  page: Page,
  setupRepo: (template: string, options?: SetupRepoOptions) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<void>,
): Promise<{ slot: Locator; repo: TestRepositoryBuilder }> {
  const repo = await setupRepo("stack_island", { patronus: { ...availableRobots(), githubRepository: "acme/monorepo" }, pullRequests: BEFORE_STACK_PULL_REQUEST })
  await repo.setReviewAnswers({ answers: { "stack:air": AWAITING_CODE_OWNER } })
  await syncAndWaitForBranches()
  const slot = island(page, "air").getByTestId("stack-island-actions").getByTestId("next-step-slot")
  await expect(slot).toHaveAttribute("data-step", "createPullRequest")
  return { slot, repo }
}

/**
 * stack_island with #12, the pull request of the whole air stack, open and the Safe Push of bazel running (it lands air,
 * the root, with it), synced by `synced` (`syncAndWaitForBranches`; nothing for a warm start, whose session syncs as it
 * opens); then that Safe Push merges, so #12 no longer matches the stack. Returns the repository
 */
async function setupAirLandedWithBazel(
  page: Page,
  setupRepo: (template: string, options?: SetupRepoOptions) => Promise<TestRepositoryBuilder>,
  synced: () => Promise<void>,
  options: Partial<SetupRepoOptions> = {},
): Promise<TestRepositoryBuilder> {
  const running = robot("bazel", "bazel-robot")
  const repo = await setupRepo("stack_island", {
    ...options,
    patronus: availableRobots(running),
    pullRequests: withStackPullRequests(availablePullRequests(), { air: stackPullRequest("air", 12) }),
  })
  await synced()
  await expect(findBranchRow(page, "air").getByTestId("landing-span")).toHaveText("lands with bazel")
  // the merge reads the pull requests, which load after the sync: the header names #12
  await expect(island(page, "air").getByTestId("stack-island-open-pull-request")).toBeVisible()
  // the Safe Push of bazel lands air, the root: the pull request of the whole stack shows a stack that is no more
  await repo.setPatronus(availableRobots({ ...running, status: "success", finishTime: 1704142800 }))
  await emitTauriEvent(page, "tauri://focus")
  await expect(page.locator("[data-slot=toast]").filter({ hasText: "bazel merged into master" })).toBeVisible()
  return repo
}

/**
 * `template` synced with the pull request #12 of the whole stack of `root` open: its code owner has to approve in it,
 * and nobody asked him yet (Request Review… is the step of the whole stack)
 */
async function setupUnaskedStackPullRequest(
  setupRepo: (template: string, options?: SetupRepoOptions) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<void>,
  template: string,
  root: string,
  { hold = [] }: { hold?: HeldAnswer[] } = {},
): Promise<TestRepositoryBuilder> {
  const repo = await setupRepo(template, {
    patronus: { ...availableRobots(), githubRepository: "acme/monorepo" },
    // the code owner a collaborator, whom a review can be asked from
    pullRequests: withStackPullRequests({ ...availablePullRequests(), users: [{ login: "pshah", name: "Priya Shah" }] }, { [root]: stackPullRequest(root, 12) }),
    reviewAnswers: { [`stack:${root}`]: AWAITING_CODE_OWNER },
  })
  // the answers of the fakes a test holds back from the first sync on
  await repo.holdRemoteAnswers({ hold })
  await syncAndWaitForBranches()
  return repo
}

/** The reviewers asked on #12 of the fake GitHub, by request */
function reviewRequestsOf12(repo: TestRepositoryBuilder): Promise<unknown[]> {
  return gitHubRequests(repo, "POST", "pulls", 12, "requested_reviewers")
}

/**
 * stack_island whose robot of the whole stack failed on the stack branch the remote has, which lacks the newest commit
 * of the stack branch the sync built: its restart pushes the stack branch first, held at the remote until `release`;
 * the fake Patronus logs the restarts
 */
async function setupFailedWholeStackRobot(
  page: Page,
  setupRepo: (template: string, options?: SetupRepoOptions) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<void>,
): Promise<{ held: Awaited<ReturnType<typeof holdRemotePushes>>; repo: TestRepositoryBuilder }> {
  // the robot ran on the commit before the newest of the stack branch: what the remote has
  const failed = wholeStackRobot("air", "whole", { status: "failure", sourceRevision: "~1", finishTime: 1704142800 })
  const repo = await setupRepo("stack_island", { patronus: availableRobots(failed) })
  await syncAndWaitForBranches()
  await pushedBefore(page, repo, [stackBranchOf("air")], { lacking: 1 })
  return { held: await holdRemotePushes(repo), repo }
}

/** The robots the fake Patronus restarted, in order */
async function restartedRobots(repo: TestRepositoryBuilder): Promise<string[]> {
  return (await repo.getPatronusLog()).restarts
}

/**
 * stack_island reviewed on GitHub, air and bazel on the remote, the pull request #12 of the whole stack open (approved by
 * alice), Patronus answering `answer` for the stack branch (null: no code-owner review needed): the popover of the
 * Safe Push of the whole stack, opened by S on the header
 */
async function openWholeStackPopoverWithPullRequest(
  page: Page,
  setupRepo: (template: string, options?: SetupRepoOptions) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<void>,
  answer: PatronusReviewRequirement | null,
): Promise<Locator> {
  const stack = stackPullRequest("air", 12, { reviewers: [reviewer("alice", "approved")] })
  const repo = await setupRepo("stack_island", {
    patronus: { ...availableRobots(), githubRepository: "acme/monorepo" },
    pullRequests: withStackPullRequests(availablePullRequests(), { air: stack }),
  })
  if (answer !== null) {
    await repo.setReviewAnswers({ answers: { "stack:air": answer } })
  }
  await syncAndWaitForBranches()
  await pushedBefore(page, repo, ["air", "bazel"])
  // S right after the sync: the popover reads the answers as they come
  await island(page, "air")
    .getByRole("button", { name: /^air Stack · 7 branches/ })
    .focus()
  await page.keyboard.press("s")
  const popover = safePushPopover(page)
  await expect(popover).toHaveAttribute("aria-label", "Safe Push of the whole air stack")
  return popover
}

test.describe("Whole stack", () => {
  test("should open the pull request of the whole stack marked Safe Push When Approved from the header, for the group the user named", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRepo("stack_island", {
      patronus: { ...availableRobots(), githubRepository: "acme/monorepo" },
      pullRequests: BEFORE_STACK_PULL_REQUEST,
      landing: { setting: null, autoSafePushGroups: "Code Insight" },
    })
    await repo.setReviewAnswers({ answers: { "stack:air": AWAITING_CODE_OWNER } })
    await syncAndWaitForBranches()
    const slot = island(page, "air").getByTestId("stack-island-actions").getByTestId("next-step-slot")
    // row 7″ of the whole stack: its Safe Push opens its pull request with the mark
    await expect(slot).toHaveAttribute("data-step", "safePush")
    await island(page, "air").getByTestId("stack-island-actions").getByTestId("safe-push-button").click()
    // it lands more than the header's row: its popover confirms it, then it opens the pull request
    await expect(safePushPopover(page)).toBeVisible()
    await popoverStart(page).click()
    await expect(page.locator("[data-slot=toast]", { hasText: "Safe Push When Approved" })).toBeVisible()
    const created = (await gitHubRequests(repo, "POST", "pulls")) as { head?: string; body?: string }[]
    expect(created.map(it => [it.head, /scope=own/.test(it.body ?? "")])).toEqual([["user-name/stack/air", true]])
    // the header waits for the approval
    await expect(island(page, "air").getByTestId("step-wait")).toHaveText("Starts once Code Insight approves")
  })

  test("should create the pull request of the whole stack from the island's menu and the root's menu, and open it from both", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRepo("stack_island", { patronus: availableRobots(), pullRequests: BEFORE_STACK_PULL_REQUEST })
    await syncAndWaitForBranches()
    const held = await holdRemotePushes(repo)
    const created = stackPullRequest("air", 12)
    const creates = () => gitHubRequests(repo, "POST", "pulls")
    const dialog = createPullRequestDialog(page)
    // the menus are built on open: Patronus and GitHub answered once a branch's menu offers its pull request
    await expect(island(page, "air").getByTestId("stack-island-actions").getByTestId("safe-push-button")).toBeVisible()
    await findBranchRow(page, "docs").click({ button: "right" })
    await expect(page.getByRole("menuitem", { name: "Create Pull Request…" })).toBeVisible()
    await page.keyboard.press("Escape")

    // the island's "⋯": the dialog of the stack branch, its text written from the branches of the stack
    await openIslandMenu(page, "air")
    await expect(page.getByRole("menu", { name: "More actions for the air stack" }).getByRole("menuitem")).toHaveText([
      "Safe Push Whole Stack",
      "Dry Run Whole Stack",
      "Patronus",
      "Create Pull Request of the Stack…",
      "Request Review…",
      "Push with Children (7 branches)",
      "Review Whole Stack",
      "Copy",
      "Collapse Stack",
    ])
    await page.getByRole("menuitem", { name: "Create Pull Request of the Stack…" }).click()
    await expect(dialog.getByTestId("create-pull-request-base")).toHaveText("Whole air stack → master")
    await expect(dialog.getByTestId("create-pull-request-includes")).toHaveText(
      "Holds the commits of every branch of the stack: air, bazel, bridge and 4 more: 7 branches · 14 commits",
    )
    await expect(dialog.getByTestId("create-pull-request-title")).toHaveValue("air, with the 6 branches built on it")
    await expect(dialog.getByTestId("create-pull-request-body")).toHaveValue(/^The whole air stack in one Safe Push into master: 7 branches · 14 commits\./)
    await page.keyboard.press("Escape")
    await expectClosed(dialog)
    expect(await pushedBranches(repo)).toEqual([])

    // the root's menu: the same action under "Whole Stack"; Create pushes the stack branch alone, then creates it
    await openWholeStackSubmenu(page, "air")
    await page.getByRole("menuitem", { name: "Create Pull Request of the Stack…" }).click()
    // the click closed the menus: their items stay in the page until their exit ended, beside those of the next menu
    await expectClosed(page.getByRole("menu"))
    await expect(dialog.getByTestId("create-pull-request-base")).toHaveText("Whole air stack → master")
    await expect(dialog.getByTestId("create-pull-request-title")).toHaveValue("air, with the 6 branches built on it")
    const submit = dialog.getByTestId("create-pull-request-submit")
    await submit.click()
    // the push of the stack branch it starts with shows in the button, as the push of a branch does
    await held.arrived()
    await expect(submit).toContainText(/Pushing \d+%/)
    expect(await creates()).toEqual([])
    await runAndWaitForAnswer(page, "execute", () => held.release())
    expect(await creates()).toEqual([expect.objectContaining({ head: "user-name/stack/air", base: "master", title: "air, with the 6 branches built on it" })])
    // it pushed the stack branch alone
    await expectPushedToRemote(repo, [stackBranchOf("air")])
    expect(await pushedBranches(repo)).toEqual([stackBranchOf("air")])
    await expectClosed(dialog)
    await expect(page.locator("[data-slot=toast]").filter({ hasText: "Created pull request #12" })).toContainText("Whole air stack → master")

    // now the stack has it: "Open Pull Request #12" in both menus
    await openIslandMenu(page, "air")
    await page.getByRole("menuitem", { name: "Open Pull Request #12" }).click()
    await expect.poll(() => getOpenedUrls(page)).toEqual([created.url])
    await expectClosed(page.getByRole("menu"))
    await openWholeStackSubmenu(page, "air")
    await page.getByRole("menuitem", { name: "Open Pull Request #12" }).click()
    await expect.poll(() => getOpenedUrls(page)).toEqual([created.url, created.url])
  })

  test("should start the whole stack without review from the pull request dialog its header opens, the popover at the header", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const { slot, repo } = await setupAwaitingCodeOwner(page, setupRepo, syncAndWaitForBranches)
    await repo.setPatronusProfiles({ profiles: [{ id: "broad", name: "Broad Change", description: "All the tests", allowedPushModes: [], skipsReview: null }] })
    await slot.getByTestId("next-step").click()
    const dialog = createPullRequestDialog(page)
    await dialog.getByRole("button", { name: "Safe Push Without Review…" }).click()
    await expectClosed(dialog)

    // as of a branch: the profile that skips the review has to be chosen, then the one robot starts through the API
    const popover = await expectPopoverWithoutReview(page, "Code Insight")
    await expect(popover).toHaveAttribute("aria-label", "Safe Push of the whole air stack")
    await expectPopoverAtSlot(popover, slot)
    await expect(popoverStart(page)).toBeDisabled()
    await chooseProfile(page, "Broad Change")
    await runAndWaitForAnswer(page, "execute", () => popoverStart(page).click())
    await expectPatronusStarts(repo, [wholeStackStartRequest("air", { mergeProfileId: "broad" })])
    expect(await gitHubRequests(repo, "POST", "pulls")).toEqual([])
  })

  test("should offer Safe Push Without Review… of the whole stack in Patronus › of the island's ⋯, and in the dialog of its review window", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const { slot, repo } = await setupAwaitingCodeOwner(page, setupRepo, syncAndWaitForBranches)
    await openIslandMenu(page, "air")
    await openSubmenu(page, "Patronus")
    await page.getByRole("menuitem", { name: "Safe Push Without Review…" }).click()
    const popover = await expectPopoverWithoutReview(page, "Code Insight")
    await expectPopoverAtSlot(popover, slot)
    await page.keyboard.press("Escape")
    await expectClosed(popover)

    // the dialog of the review window asks the main window, whose header has the popover
    const window = await openWholeStackReview(page)
    await window.getByTestId("branch-review-actions").getByRole("button", { name: "Create Pull Request of the Stack…" }).click()
    const dialog = createPullRequestDialog(window)
    await dialog.getByRole("button", { name: "Safe Push Without Review…" }).click()
    await expectClosed(dialog)
    await expectPopoverAtSlot(await expectPopoverWithoutReview(page, "Code Insight"), slot)
    expect((await repo.getPatronusLog()).starts).toEqual([])
  })

  test("should copy the names of the stack branch from Copy › of the island's ⋯ and of the menu of a branch of the stack, the link of its pull request beside them", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    await setupRepo("stack_island", {
      patronus: availableRobots(),
      pullRequests: withStackPullRequests(availablePullRequests(), { air: stackPullRequest("air", 12) }),
    })
    await syncAndWaitForBranches()
    await expect(island(page, "air").getByTestId("stack-island-open-pull-request")).toBeVisible()
    const copies: [string, string][] = [
      ["Copy Full Branch Name", "user-name/stack/air"],
      ["Copy Branch Name", "stack/air"],
      ["Copy Pull Request Link", stackPullRequest("air", 12).url],
    ]
    for (const [name, text] of copies) {
      await openIslandMenu(page, "air")
      await openSubmenu(page, "Copy")
      await page.getByRole("menuitem", { name, exact: true }).click()
      await expect.poll(() => readClipboard(page)).toBe(text)
      await expectClosed(page.getByRole("menu"))
    }

    // the menu of a branch of it: its own Copy › copies the branch, the one under "Whole Stack" the stack branch
    await openWholeStackSubmenu(page, "bazel")
    const wholeStack = page.getByRole("menu", { name: "Stack", exact: true }).getByRole("group", { name: "Whole Stack" })
    await wholeStack.getByRole("menuitem", { name: "Copy", exact: true }).click()
    await page.getByRole("menuitem", { name: "Copy Full Branch Name", exact: true }).click()
    await expect.poll(() => readClipboard(page)).toBe("user-name/stack/air")
  })

  test("should ask the code owners of the whole stack in the pull request its header creates, as the step of a branch does, the move made from the click", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const { slot, repo } = await setupAwaitingCodeOwner(page, setupRepo, syncAndWaitForBranches)

    // the step of the header opens the dialog of the stack branch, the code owner Patronus suggests asked to review
    await slot.getByTestId("next-step").click()
    const dialog = createPullRequestDialog(page)
    await expect(dialog.getByTestId("create-pull-request-base")).toHaveText("Whole air stack → master")
    await expect(dialog.getByTestId("create-pull-request-reviewers").locator("[data-slot=combobox-chip]")).toHaveText(["pshah"])
    await expect(islandNode(page, "air")).toHaveAttribute("data-kind", "yourStep")
    // GitHub creates it only when the test lets it
    await repo.holdRemoteAnswers({ hold: ["createPullRequest"] })
    await dialog.getByTestId("create-pull-request-submit").click()
    // the creation is the move of the whole stack: its node waits for GitHub from the click on
    await expect(islandNode(page, "air")).toHaveAttribute("data-kind", "waiting")
    await runAndWaitForAnswer(page, "execute", () => repo.holdRemoteAnswers({ release: ["createPullRequest"] }))
    expect(await gitHubRequests(repo, "POST", "pulls")).toEqual([expect.objectContaining({ head: "user-name/stack/air" })])
    expect(await gitHubRequests(repo, "POST", "pulls", "*", "requested_reviewers")).toEqual([{ reviewers: ["pshah"] }])
    await expectPushedToRemote(repo, [stackBranchOf("air")])
    // the pull request asks the code owner: the header says the wait beside it, a state its slot offers no action of,
    // and opens the pull request it waits in
    const wait = island(page, "air").getByTestId("stack-island-wait").getByTestId("step-wait")
    await expect(wait).toHaveText("Awaiting review")
    await expect(slot).toHaveAttribute("data-step", "awaiting")
    await expect(slot.getByTestId("next-step")).toHaveCount(0)
    await wait.click()
    await expect.poll(() => getOpenedUrls(page)).toEqual([expect.stringMatching(/\/pull\/\d+$/)])
  })

  test("should show the failed robot of the whole stack in the hover of the island's node, with its actions", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const failed = wholeStackRobot("air", "whole", { status: "failure", finishTime: 1704142800 })
    await setupRepo("stack_island", { patronus: availableRobots(failed) })
    await syncAndWaitForBranches()
    const node = island(page, "air").getByTestId("stack-island-node")
    await expect(node.getByTestId("lane-node")).toHaveAttribute("data-kind", "needsFix")
    await node.hover()
    const details = page.getByTestId("lane-node-details")
    await expect(details.getByText("Safe Push failed on the whole air stack as it is: fix it, or Restart Safe Push")).toBeVisible()
    const robotRow = details.getByTestId("lane-node-robot").getByTestId("robots-row")
    await expect(robotRow.getByRole("button", { name: "Copy Prompt for Agent of the whole air stack" })).toBeVisible()
    await robotRow.getByRole("button", { name: "Open Safe Push of the whole air stack in Patronus" }).click()
    expect(await getOpenedUrls(page)).toEqual([failed.url])
  })

  test("should show the push of the stack branch alone in the header's push when the restart of its robot pushes it, the stack landing from the click", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const { held, repo } = await setupFailedWholeStackRobot(page, setupRepo, syncAndWaitForBranches)
    const push = islandPush(page, "air")
    const rootPush = findBranchRow(page, "air").getByTestId("push-button")
    await expect(push).toBeEnabled()
    // its robot failed on an older stack branch: a new start is the step
    await expect(islandNode(page, "air")).toHaveAttribute("data-kind", "yourStep")
    await expect(getLandingNode(findBranchRow(page, "bazel"))).toHaveAttribute("data-kind", "yourStep")

    // the restart of its robot in the island's "⋯" pushes the stack branch first: the header's push shows it as the
    // pushes of the stack, and only there
    await openIslandMenu(page, "air")
    const restart = page.getByRole("menuitem", { name: "Restart Safe Push" })
    await restart.hover()
    // the tooltip of "⋯" may still be fading out: the item's by its text
    await expect(openTooltip(page, { name: "Pushes the whole air stack and starts it again on the pushed commit" })).toBeVisible()
    await restart.click()
    await held.arrived()
    await expect(push).toHaveAccessibleName(/^Pushing the whole stack \d+%$/)
    await expect(push).toHaveAttribute("aria-busy", "true")
    await expect(push).toBeDisabled()
    // the restart is the move made: the whole stack lands from the click on, every branch of it with it
    await expect(islandNode(page, "air")).toHaveAttribute("data-kind", "landing")
    await expect(getLandingNode(findBranchRow(page, "bazel"))).toHaveAttribute("data-kind", "landing")
    await push.hover()
    // the line of git's progress it shows
    await expect(page.getByTestId("stack-island-push-description")).toHaveText(/^[A-Z][a-z]+ [a-z]+: +\d+% \(\d+\/\d+\)/)
    // one indicator: the root's push (it takes the stack branch of the open pull request of the whole stack along) is
    // its own
    await expect(rootPush).toBeVisible()
    await expect(rootPush).not.toHaveAttribute("aria-busy", "true")
    await page.mouse.move(0, 0)
    expect(await restartedRobots(repo)).toEqual([])

    await runAndWaitForAnswer(page, "execute", () => held.release())
    expect(await restartedRobots(repo)).toEqual(["whole"])
    // the push replaced the stack branch the remote had with the one the sync built
    await expectPushedToRemote(repo, [stackBranchOf("air")])
    await expect(page.locator("[data-slot=toast]").filter({ hasText: "Safe Push restarted" })).toBeVisible()
    // its robot runs: the header has no push to make, nor one that runs
    await expect(push).toHaveCount(0)
  })

  test("should run the restart of the robot of the whole stack once while its push runs: one push, one restart, one toast", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const { held, repo } = await setupFailedWholeStackRobot(page, setupRepo, syncAndWaitForBranches)
    const push = islandPush(page, "air")
    const restart = page.getByRole("menuitem", { name: "Restart Safe Push" })

    // the restart pushes the stack branch first; asked again while that push runs, its item runs and starts nothing
    await openIslandMenu(page, "air")
    await restart.click()
    await held.arrived()
    await expect(push).toHaveAccessibleName(/^Pushing the whole stack \d+%$/)
    await openIslandMenu(page, "air")
    await expect(restart).toHaveAttribute("aria-disabled", "true")
    await restart.click({ force: true })
    await page.keyboard.press("Escape")
    await expect(push).toHaveAccessibleName(/^Pushing the whole stack \d+%$/)
    await runAndWaitForAnswer(page, "execute", () => held.release())
    expect(await restartedRobots(repo)).toEqual(["whole"])
    await expect(page.locator("[data-slot=toast]").filter({ hasText: "Safe Push restarted" })).toHaveCount(1)
    await expect(push).toHaveCount(0)
    await expectPushedToRemote(repo, [stackBranchOf("air")])
    expect(await restartedRobots(repo)).toEqual(["whole"])
    // no error of a second push or restart either
    await expect(page.locator("[data-slot=toast]")).toHaveCount(1)
  })

  test("should offer the restart of the running robot of the whole stack in the header's slot once its stack branch changed since, and run it from there", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // the robot runs on the commit before the newest of the stack branch, which the remote lacks: it lands an older
    // stack, its restart helps; the chip of the robot stays beside it
    const repo = await setupRepo("stack_island", { patronus: availableRobots(wholeStackRobot("air", "whole", { sourceRevision: "~1" })) })
    await syncAndWaitForBranches()
    const header = island(page, "air")
    const slot = header.getByTestId("stack-island-actions").getByTestId("next-step-slot")
    await expect(header.getByTestId("stack-island-robot").getByTestId("patronus-chip")).toBeVisible()
    await expect(slot).toHaveAttribute("data-step", "restart")
    await expect(slot.getByTestId("next-step")).toHaveText("Restart Safe Push")
    await runAndWaitForAnswer(page, "execute", () => slot.getByTestId("next-step").click())
    await expectPushedToRemote(repo, [stackBranchOf("air")])
    expect(await restartedRobots(repo)).toEqual(["whole"])
  })

  test("should show the push of the stack branch alone in the header's push when Request Review… of its pull request pushes it, the stack waiting from the click", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // the code owner of the whole stack has to approve in #12, and nobody asked him yet
    const repo = await setupUnaskedStackPullRequest(setupRepo, syncAndWaitForBranches, "stack_island", "air")
    // the remote lacks the newest commit of the stack branch
    await pushedBefore(page, repo, [stackBranchOf("air")], { lacking: 1 })
    const held = await holdRemotePushes(repo)
    const slot = island(page, "air").getByTestId("stack-island-actions").getByTestId("next-step-slot")
    await expect(slot).toHaveAttribute("data-step", "requestReview")
    await expect(islandNode(page, "air")).toHaveAttribute("data-kind", "yourStep")

    // the reviewers see the commits: the request pushes the stack branch first, its progress in the header's push
    await slot.getByTestId("next-step").click()
    const popover = page.getByTestId("request-review-popover")
    await expect(popover).toContainText("Request a review on #12")
    await expect(popover.getByTestId("request-review-candidate-pshah")).toBeChecked()
    await popover.getByTestId("request-review-submit").click()
    const push = islandPush(page, "air")
    await held.arrived()
    await expect(push).toHaveAccessibleName(/^Pushing the whole stack \d+%$/)
    await expect(push).toHaveAttribute("aria-busy", "true")
    expect(await reviewRequestsOf12(repo)).toEqual([])
    // the request is the move made: the whole stack waits for the reviewer from the click on, its push included
    await expect(islandNode(page, "air")).toHaveAttribute("data-kind", "waiting")

    // the push ends, then the request: the answer of the request comes after both
    await runAndWaitForAnswer(page, "execute", () => held.release())
    await expect(page.locator("[data-slot=toast]", { hasText: "Requested a review from Priya Shah on #12" })).toBeVisible()
    await expectPushedToRemote(repo, [stackBranchOf("air")])
    expect(await reviewRequestsOf12(repo)).toEqual([{ reviewers: ["pshah"] }])
    await expect(push).not.toHaveAttribute("aria-busy", "true")
  })

  test("should ask for a review of the pull request of a small stack from Whole Stack › of the root's menu, the popover at the root's row", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const { repo, popover, rootSlot } = await setupUnaskedSmallStack(page, setupRepo, syncAndWaitForBranches)
    const ask = "Waits for the approval of Code Insight: nobody of it is requested on #12. Ask Priya Shah to review #12"

    // the right-click on the root: "Whole Stack ›" asks the code owner of the whole stack, the popover at the root's row;
    // its candidate comes with the readiness of the whole stack, which the root's row asks for in the background
    await openWholeStackSubmenu(page, "auth")
    await wholeStackRequestReview(page).click()
    await expect(popover).toHaveCount(1)
    await expect(popover).toContainText("Request a review on #12")
    await expect(popover.getByTestId("request-review-candidate-pshah")).toBeChecked()
    await expectPopoverAtSlot(popover, rootSlot)
    await page.keyboard.press("Escape")
    await expectClosed(popover)
    expect(await reviewRequestsOf12(repo)).toEqual([])

    // a menu is built on open: with the readiness known, the item's hover says whom it asks and why, and it asks him
    await openWholeStackSubmenu(page, "auth")
    const item = wholeStackRequestReview(page)
    await item.hover()
    await expect(openTooltip(page, { name: ask })).toBeVisible()
    await item.click()
    await expect(popover.getByTestId("request-review-candidate-pshah")).toBeChecked()
    await expectPopoverAtSlot(popover, rootSlot)
    await runAndWaitForAnswer(page, "execute", () => popover.getByTestId("request-review-submit").click())
    await expect(page.locator("[data-slot=toast]", { hasText: "Requested a review from Priya Shah on #12" })).toBeVisible()
    expect(await reviewRequestsOf12(repo)).toEqual([{ reviewers: ["pshah"] }])
    await expectClosed(popover)
  })

  // a test of its own: with the request above, the surfaces of one small stack ran near the timeout under load
  // (docs/design/e2e-testing.md, "A test of many starts")
  test("should open Request Review… of the pull request of a small stack from the ⋯ of its root's row and of its preview, the popover at the root's row", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const { repo, popover, rootSlot } = await setupUnaskedSmallStack(page, setupRepo, syncAndWaitForBranches)

    // "⋯" of the root's row: the same item, the same popover
    await findBranchRow(page, "auth").getByRole("button", { name: "More actions for auth" }).click()
    await openSubmenu(page, "Stack")
    await wholeStackRequestReview(page).click()
    await expect(popover).toContainText("Request a review on #12")
    await expectPopoverAtSlot(popover, rootSlot)
    await page.keyboard.press("Escape")
    await expectClosed(popover)

    // "⋯" of the root's preview: the preview closes, the popover opens at the root's row
    const preview = await openBranchPreview(page, "auth")
    await preview.getByRole("button", { name: "More actions for auth" }).click()
    await openSubmenu(page, "Stack")
    await wholeStackRequestReview(page).click()
    await expectClosed(preview)
    await expect(popover).toHaveCount(1)
    await expect(popover).toContainText("Request a review on #12")
    await expectPopoverAtSlot(popover, rootSlot)
    // an open asks nobody
    expect(await reviewRequestsOf12(repo)).toEqual([])
  })

  test("should choose the code owner of a readiness of the whole stack that comes after its Request Review… opened", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // the readiness waits: "Whole Stack ›" of the root opens the popover before it knows whom to suggest
    const repo = await setupUnaskedStackPullRequest(setupRepo, syncAndWaitForBranches, "stacked_branches", "auth", { hold: ["readiness"] })
    await expect(findBranchRow(page, "auth").getByTestId("request-review-anchor")).toBeAttached()
    const popover = await openWholeStackRequestReview(page, "auth")
    await expect(popover.getByTestId("request-review-submit")).toBeDisabled()

    // it comes: its code owner is chosen, as in a popover opened after it
    await repo.holdRemoteAnswers({ release: ["readiness"] })
    await expect(popover.getByTestId("request-review-candidate-pshah")).toBeChecked()
    await expect(popover.getByTestId("request-review-submit")).toBeEnabled()
  })

  test("should ask for a review of the pull request of the whole stack from the island's ⋯ and the root's menu, the popover at the header", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    await setupUnaskedStackPullRequest(setupRepo, syncAndWaitForBranches, "stack_island", "air")
    const popover = page.getByTestId("request-review-popover")
    const headerSlot = island(page, "air").getByTestId("stack-island-actions").getByTestId("next-step-slot")
    await expect(headerSlot).toHaveAttribute("data-step", "requestReview")

    // the island's "⋯": the item after its pull request, the popover at the header's slot
    await openIslandMenu(page, "air")
    await expect(page.getByRole("menu", { name: "More actions for the air stack" }).getByRole("menuitem")).toHaveText([
      "Safe Push Whole Stack",
      "Dry Run Whole Stack",
      // its rarer starts: Safe Push When Approved among them, as its pull request waits for a group the user didn't name
      "Patronus",
      "Open Pull Request #12",
      "Request Review…",
      // its pull request is open: the stack branch goes along
      "Push with Children (8 branches)",
      "Review Whole Stack",
      "Copy",
      "Collapse Stack",
    ])
    await page.getByRole("menuitem", { name: "Request Review…" }).click()
    await expect(popover).toHaveCount(1)
    await expect(popover).toContainText("Request a review on #12")
    await expectPopoverAtSlot(popover, headerSlot)
    await page.keyboard.press("Escape")
    await expectClosed(popover)

    // "Whole Stack ›" of the root's menu: the same popover at the header, none at the root's row
    await openWholeStackSubmenu(page, "air")
    await wholeStackRequestReview(page).click()
    await expect(popover).toHaveCount(1)
    await expectPopoverAtSlot(popover, headerSlot)
  })

  test("should open Request Review… of the whole stack at the header while its Safe Push runs and the header offers no step", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRepo("stack_island", {
      patronus: { ...availableRobots(wholeStackRobot("air", "whole")), githubRepository: "acme/monorepo" },
      pullRequests: withStackPullRequests(availablePullRequests(), { air: stackPullRequest("air", 12) }),
    })
    await syncAndWaitForBranches()
    // the start of the robot pushed the stack branch: the request has nothing to push, which the robot would hold
    await repo.pushInTerminal(branchOf(stackBranchOf("air")))
    await runAndWaitForSync(page, () => page.getByTestId("sync-button").click())
    const actions = island(page, "air").getByTestId("stack-island-actions")
    await expect(island(page, "air").getByTestId("stack-island-landing")).toHaveText("Safe Push of the whole stack lands 7 branches")
    await expect(actions.getByTestId("next-step-slot")).toHaveCount(0)

    await openIslandMenu(page, "air")
    await page.getByRole("menuitem", { name: "Request Review…" }).click()
    const popover = page.getByTestId("request-review-popover")
    await expect(popover).toHaveCount(1)
    await expect(popover).toContainText("Request a review on #12")
    await expectPopoverAtSlot(popover, actions)
  })

  test("should keep the places of the pull request in the island's ⋯ while it is open: they load after the sync", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // GitHub answers once the menu is open
    const repo = await setupRepo("stack_island", {
      patronus: { ...availableRobots(), githubRepository: "acme/monorepo" },
      pullRequests: withStackPullRequests(availablePullRequests(), { air: stackPullRequest("air", 12) }),
    })
    await repo.holdRemoteAnswers({ hold: ["pullRequests"] })
    await syncAndWaitForBranches()
    await openIslandMenu(page, "air")
    const menu = page.getByRole("menu", { name: "More actions for the air stack" })
    await expect(menu.getByRole("menuitem", { name: "Create Pull Request of the Stack…" })).toBeVisible()
    const requestReview = menu.getByRole("menuitem", { name: "Request Review…" })
    await expect(requestReview).toBeDisabled()
    const words = await menu.getByRole("menuitem").allTextContents()

    // #12 arrives: the open menu has its open in the place of the creation, and its review asked in its place
    await repo.holdRemoteAnswers({ release: ["pullRequests"] })
    await expect(menu.getByRole("menuitem", { name: "Open Pull Request #12" })).toBeVisible()
    await expect(menu.getByRole("menuitem", { name: "Create Pull Request of the Stack…" })).toHaveCount(0)
    await expect(requestReview).toBeEnabled()
    // the others in their places as they are now (Push with Children counts the branches of the stack's pull request)
    const now = await menu.getByRole("menuitem").allTextContents()
    expect([now.length, now[words.indexOf("Create Pull Request of the Stack…")], now.indexOf("Request Review…")]).toEqual([
      words.length,
      "Open Pull Request #12",
      words.indexOf("Request Review…"),
    ])
    await requestReview.click()
    await expect(page.getByTestId("request-review-popover")).toContainText("Request a review on #12")
  })

  test("should ask for a review of the pull request of a small stack without Patronus from Whole Stack › of the root's menu, the popover at the root's row", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // no Patronus: no next step in any row, the request asks GitHub
    const carol = { login: "carol", name: "Carol Danvers" }
    const repo = await setupRepo("stacked_branches", {
      pullRequests: withStackPullRequests({ ...availablePullRequests(), users: [carol] }, { auth: stackPullRequest("auth", 12) }),
    })
    await syncAndWaitForBranches()
    const popover = page.getByTestId("request-review-popover")
    const root = findBranchRow(page, "auth")
    await expect(root.getByTestId("request-review-anchor")).toHaveCount(1)
    await expect(page.getByTestId("next-step-slot")).toHaveCount(0)

    await openWholeStackRequestReview(page, "auth")
    await expectPopoverAtSlot(popover, root)
    await requestReviewFromSearch(page, popover, "ca", /carol/)
    await expect(page.locator("[data-slot=toast]", { hasText: "Requested a review from Carol Danvers on #12" })).toBeVisible()
    expect(await reviewRequestsOf12(repo)).toEqual([{ reviewers: ["carol"] }])
    await expectClosed(popover)
  })

  test("should ask for a review of the pull request of the whole stack without Patronus from the island's ⋯, the popover at the header", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    await setupRepo("stack_island", { pullRequests: withStackPullRequests(availablePullRequests(), { air: stackPullRequest("air", 12) }) })
    await syncAndWaitForBranches()
    const actions = island(page, "air").getByTestId("stack-island-actions")
    // no step at the header without Patronus: the anchor of the popover takes no room
    await expect(actions.getByTestId("request-review-anchor")).toHaveCount(1)
    await expect(actions.getByTestId("next-step-slot")).toHaveCount(0)

    await openIslandMenu(page, "air")
    await expect(page.getByRole("menu", { name: "More actions for the air stack" }).getByRole("menuitem")).toHaveText([
      "Open Pull Request #12",
      "Request Review…",
      "Push with Children (8 branches)",
      "Review Whole Stack",
      "Copy",
      "Collapse Stack",
    ])
    await page.getByRole("menuitem", { name: "Request Review…" }).click()
    const popover = page.getByTestId("request-review-popover")
    await expect(popover).toContainText("Request a review on #12")
    await expectPopoverAtSlot(popover, actions)
  })

  test("should say on S why the whole stack can't start without its pull request, and create it from the notice", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupAwaitingCodeOwner(page, setupRepo, syncAndWaitForBranches)

    // S on the focused header: the notice says where the approvals count, and its action creates that pull request
    await island(page, "air")
      .getByRole("button", { name: /^air Stack · 7 branches/ })
      .focus()
    await page.keyboard.press("s")
    const notice = page.locator("[data-slot=toast]").filter({ hasText: "Safe Push of the whole air stack needs a pull request" })
    await expect(notice.locator("[data-slot=toast-description]")).toHaveText("Code owners must approve in it: Code Insight")
    await notice.getByRole("button", { name: "Create Pull Request of the Stack…" }).click()
    await expect(createPullRequestDialog(page).getByTestId("create-pull-request-base")).toHaveText("Whole air stack → master")
  })

  test("should count the approvals of the whole stack in its pull request: the header says so apart from the branches', and a branch without its own points to it", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const stack = stackPullRequest("air", 12)
    const repo = await setupRepo("stack_island", {
      patronus: { ...availableRobots(), githubRepository: "acme/monorepo" },
      pullRequests: withStackPullRequests(availablePullRequests(pullRequest("bazel", 5, { reviewDecision: "approved" })), { air: stack }),
    })
    // the code owner of bridge has to approve: in a pull request, and bridge has none of its own
    await repo.setReviewAnswers({ answers: { bridge: AWAITING_CODE_OWNER } })
    await syncAndWaitForBranches()

    // the header: where the approvals of the whole stack count, then the pull requests of the branches, counted apart,
    // " · " between them as between the parts of each
    const stackLine = island(page, "air").getByTestId("stack-island-stack-pull-request")
    const branchesLine = island(page, "air").getByTestId("stack-island-pull-requests")
    await expect(stackLine).toHaveText("Approvals count in #12, the pull request of the whole stack")
    await expect(branchesLine).toHaveText("1 pull request open · 1 approved")
    const separatorBefore = (line: Locator) => line.evaluate(element => getComputedStyle(element, "::before").content)
    expect(await separatorBefore(branchesLine)).toBe('"·"')
    expect(await separatorBefore(stackLine)).toBe("none")
    // the pull request of the whole stack the line names opens beside the header's actions
    await island(page, "air").getByTestId("stack-island-open-pull-request").click()
    expect(await getOpenedUrls(page)).toEqual([stack.url])

    // bridge waits for approvals in a pull request: the one of the whole stack collects them for its Safe Push, once
    // Patronus checked them (its readiness, seconds under load)
    const slot = findBranchRow(page, "bridge").getByTestId("next-step-slot")
    await waitForStepFacts(slot)
    await expect(slot).toHaveAttribute("data-step", "createPullRequest")
    // a state, which its Status cell says: the slot offers no action
    await expect(slot.getByTestId("next-step")).toHaveCount(0)
    const wait = getRowWait(findBranchRow(page, "bridge"))
    await expect(wait).toHaveText("In #12")
    await expect(wait).toHaveAttribute("data-tone", "quiet")
    // the header counts it as what it is: it waits for nobody, the whole stack lands it; the hover says what moves it
    const together = island(page, "air").getByTestId("stack-island-states").locator('[data-state-chip="landsTogether"]')
    await expect(together).toHaveText(/^\d+ lands? together$/)
    await together.hover()
    await expect(page.getByTestId("state-chip-hint")).toHaveText("Waits for nobody: the Safe Push of its whole stack, or of the branch it lands with, lands it too")
    await expect(page.getByTestId("state-chip-reason")).toContainText("Approvals in #12, the pull request of the whole air stack")
    await wait.hover()
    await expect(page.getByTestId("step-wait-hover")).toHaveText(
      "Code owners must approve in a pull request: Code Insight\nApprovals in #12, the pull request of the whole air stack, count for its Safe Push only\nOpen Pull Request #12O",
    )
    await wait.click()
    await expect.poll(() => getOpenedUrls(page)).toEqual([stack.url, stack.url])

    // the branch's own Safe Push still needs approvals of its own: S says so, and where those of the whole stack count
    await findBranchRow(page, "bridge").click()
    await page.keyboard.press("s")
    const notice = page.locator("[data-slot=toast]").filter({ hasText: "Safe Push of bridge needs a pull request" })
    await expect(notice).toContainText("Code owners must approve in it: Code Insight · Approvals in #12, the pull request of the whole air stack, count for its Safe Push only")
  })

  test("should say in the popover of the whole stack only what holds: the branches on the remote stay, no approvals where none are needed", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const popover = await openWholeStackPopoverWithPullRequest(page, setupRepo, syncAndWaitForBranches, null)
    await expect(popover.getByTestId("safe-push-from-pull-request")).toHaveText("Comments /patronus merge on #12: Patronus reports there and closes it once merged.")
    await expect(popover.getByTestId("safe-push-review")).toHaveText("No code-owner review needed.")
    // no code owner has to approve: where approvals would count is no news
    await expect(popover.getByTestId("safe-push-whole-stack-approvals")).toHaveCount(0)
    await expect(popover.getByTestId("safe-push-stack-branch")).toHaveText("Pushes only its stack branch user-name/stack/air: air and bazel stay as they are on the remote.")
  })

  test("should say in the popover of the whole stack that its approvals count in its pull request while Patronus judges them", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const popover = await openWholeStackPopoverWithPullRequest(page, setupRepo, syncAndWaitForBranches, NOT_EVALUATED)
    await expect(popover.getByTestId("safe-push-review")).toHaveText("Patronus doesn't tell yet whose approvals count: Branch Deck can't check alice's approval.")
    await expect(popover.getByTestId("safe-push-whole-stack-approvals")).toHaveText("Approvals count in #12, the pull request of the whole stack.")
  })

  test("should show the running Safe Push of the whole stack after the stack bar of its review, and of each branch of it, which it lands", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // on its stack branch, for 18 minutes; two Safe Pushes of 40 minutes a day ago
    const whole = robot("air", "whole", { name: "Safe Push of the whole air stack", branchName: null, stackRoot: "air", startTime: ROBOTS_NOW - minutes(18) })
    const history = ["a", "b"].map(id =>
      robot(`old-${id}`, `old-${id}`, { status: "success", startTime: ROBOTS_NOW - minutes(24 * 60), finishTime: ROBOTS_NOW - minutes(24 * 60 - 40) }),
    )
    await setupRepo("stack_island", { patronus: availableRobots(whole, ...history) })
    await syncAndWaitForBranches()
    // the header: what it lands in the line, its time in its chip
    await expect(island(page, "air").getByTestId("stack-island-landing")).toHaveText("Safe Push of the whole stack lands 7 branches")
    await expect(island(page, "air").getByTestId("stack-island-robot").getByTestId("robot-time")).toHaveText("18m · ~22m")
    const window = await openWholeStackReview(page)
    const status = window.getByTestId("review-robot")
    await expect(status.getByTestId("robot-time")).toHaveText("18m · ~22m")
    await expect(status.getByTestId("review-robot-lands-with")).toHaveCount(0)
    await status.getByTestId("patronus-chip").hover()
    await expect(window.getByTestId("patronus-popover").getByTestId("patronus-name")).toHaveText("Safe Push of the whole air stack")
    await window.keyboard.press("Escape")

    // the review of a branch of it: the robot of the whole stack lands it, said so
    const branchWindow = await openLinkedSubWindow(page, await openReviewWindow(page, "bazel"))
    const landing = branchWindow.getByTestId("review-robot")
    await expect(landing.getByTestId("review-robot-lands-with")).toHaveText("lands with the whole air stack")
    await expect(landing.getByTestId("robot-time")).toHaveText("18m · ~22m")
  })

  test("should review the whole stack in the window of its stack branch, from the island's menu, the root's menu and the menu of a branch of it", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    await setupRepo("stack_island")
    await syncAndWaitForBranches()

    const reviewWholeStack = () => page.getByRole("menuitem", { name: "Review Whole Stack" }).click()
    await openIslandMenu(page, "air")
    await pressAndExpectReviewOpened(page, reviewWholeStack, 1)
    await openWholeStackSubmenu(page, "air")
    await pressAndExpectReviewOpened(page, reviewWholeStack, 2)
    // a branch of the stack has the same submenu, its root's
    await openWholeStackSubmenu(page, "bazel")
    await pressAndExpectReviewOpened(page, reviewWholeStack, 3)
    for (const opened of await getOpenedSubWindows<BranchReviewWindowData>(page)) {
      expect(opened).toMatchObject({ windowId: "review", title: "Review the whole air stack", data: { chain: ["air"], wholeStack: true } })
    }
  })

  test("should start the Safe Push of the whole stack with S in its review, its popover at the header, and its pull request in the window's dialog", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    await setupRepo("stack_island", { patronus: availableRobots(), pullRequests: availablePullRequests() })
    await syncAndWaitForBranches()
    await expect(island(page, "air").getByTestId("stack-island-actions").getByTestId("safe-push-button")).toBeVisible()
    const window = await openWholeStackReview(page)
    const actions = window.getByTestId("branch-review-actions")
    await expect(actions.getByRole("button")).toHaveText(["Create Pull Request of the Stack…", "Safe Push Whole StackS", "Push with Children (7 branches)", ""])

    // S: asked of the main window, which opens the popover of the whole stack at the header of its island
    await window.keyboard.press("s")
    await expect(safePushPopover(page).getByTestId("safe-push-lands")).toHaveText(
      "Lands 7 branches · 14 commits into master in one Safe Push: air, bazel, … side-fix and side-test.",
    )
    await page.keyboard.press("Escape")

    // "⋯": the whole menu of the whole stack but its review; its starts run at the header of the island in the main
    // window, its pull request in the window's own dialog
    await actions.getByRole("button", { name: "More actions for the whole air stack" }).click()
    await expect(window.getByRole("menuitem")).toHaveText([
      "Safe Push Whole Stack",
      "Dry Run Whole Stack",
      "Create Pull Request of the Stack…",
      "Request Review…",
      "Push with Children (7 branches)",
    ])
    await window.getByRole("menuitem", { name: "Create Pull Request of the Stack…" }).click()
    await expect(createPullRequestDialog(window).getByTestId("create-pull-request-base")).toHaveText("Whole air stack → master")
    await expectClosed(createPullRequestDialog(page))
  })

  test("should create the pull request of the whole stack in its review, in its window, its Safe Push disabled until then", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const { repo } = await setupAwaitingCodeOwner(page, setupRepo, syncAndWaitForBranches)
    const window = await openWholeStackReview(page)
    const actions = window.getByTestId("branch-review-actions")
    const safePush = actions.getByRole("button", { name: /^Safe Push Whole Stack/ })
    await expect(safePush).toBeDisabled()

    // its dialog in the window, its code owners preselected; the main window stays where it is
    await actions.getByRole("button", { name: "Create Pull Request of the Stack…" }).click()
    const dialog = createPullRequestDialog(window)
    await expect(dialog.getByTestId("create-pull-request-base")).toHaveText("Whole air stack → master")
    await expect(dialog.getByTestId("create-pull-request-title")).toHaveValue("air, with the 6 branches built on it")
    await expectClosed(createPullRequestDialog(page))

    // Create: the window pushes the stack branch alone and creates it (the answer of its run first); the toast is there
    await runAndWaitForAnswer(window, "execute", () => dialog.getByTestId("create-pull-request-submit").click())
    expect(await gitHubRequests(repo, "POST", "pulls")).toEqual([expect.objectContaining({ head: "user-name/stack/air", base: "master" })])
    await expectPushedToRemote(repo, [stackBranchOf("air")])
    expect(await pushedBranches(repo)).toEqual([stackBranchOf("air")])
    await expect(window.locator("[data-slot=toast]").filter({ hasText: "Created pull request #12" })).toBeVisible()
  })

  test("should show the robot of the whole stack on the rows of a small stack, hold their pushes and cancel it from the root's menu", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRepo("stacked_branches", { patronus: availableRobots(wholeStackRobot("auth", "whole")) })
    await syncAndWaitForBranches()

    // the root hosts the whole stack, with no island to show it: its row shows the robot whole, its ring and its time;
    // every other branch of the stack says what lands it in place of its push state; the branch outside it doesn't
    await expect(findBranchRow(page, "auth").getByTestId("patronus-chip")).toHaveAccessibleName(/^Safe Push: Running, /)
    await expect(findBranchRow(page, "auth").getByTestId("robot-time")).toBeVisible()
    for (const name of ["login", "oauth", "session"]) {
      await expect(findBranchRow(page, name).getByTestId("landing-span")).toHaveText("lands with the whole auth stack")
      await expect(findBranchRow(page, name).getByTestId("branch-status")).toHaveCount(0)
    }
    await expect(findBranchRow(page, "docs")).toBeVisible()
    await expect(findBranchRow(page, "docs").getByTestId("landing-span")).toHaveCount(0)

    // a push of a branch of it won't land: the menu says why
    await findBranchRow(page, "login").click({ button: "right" })
    const push = page.getByRole("menuitem", { name: /^Push/ }).first()
    await expect(push).toHaveAttribute("aria-disabled", "true")
    await push.hover()
    await expect(openTooltip(page)).toHaveText("A Safe Push of the whole auth stack is running: it lands 1 commit of login with it")
    await page.keyboard.press("Escape")

    // the robots indicator names it as the whole stack
    await page.getByTestId("landing-indicator").click()
    await expect(page.getByTestId("landing-overview").getByTestId("robots-row")).toHaveAttribute("data-branch-name", "Whole auth stack")
    await leaveLandingOverview(page)

    // its actions are the whole stack's, in the root's menu
    await openWholeStackSubmenu(page, "auth")
    await runAndWaitForAnswer(page, "execute", () => page.getByRole("menuitem", { name: "Cancel Safe Push" }).click())
    expect((await repo.getPatronusLog()).cancels).toEqual(["whole"])
    await expect(page.locator("[data-slot=toast]").filter({ hasText: "Safe Push is canceling" })).toContainText("Whole auth stack → master")
  })

  test("should show the running robot of the whole stack in the header of its island with its time and actions, in place of its count, collapsed too", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const whole = wholeStackRobot("air", "whole")
    const repo = await setupRepo("stack_island", { patronus: availableRobots(whole) })
    await syncAndWaitForBranches()
    const air = island(page, "air")
    const robotChip = air.getByTestId("stack-island-robot").getByTestId("patronus-chip")

    // it runs on the stack branch, no branch's: its chip is the landing of the stack, its ring and its time, no
    // "7 landing" beside it; the line below the name says what it lands, its time in the chip
    await expect(air.getByTestId("stack-island-landing")).toHaveText("Safe Push of the whole stack lands 7 branches")
    await expect(robotChip.getByTestId("robot-ring")).toHaveCount(1)
    await expect(robotChip).toHaveAccessibleName(/^Safe Push: Running, /)
    await expect(air.getByTestId("stack-island-states")).toHaveCount(0)
    await expect(air.getByTestId("stack-island-landing").getByTestId("robot-ring")).toHaveCount(0)

    // collapsed, the island still shows it: a click opens it in Patronus, its hover names it and offers its actions
    await air.getByTestId("stack-island-root").click()
    await expect(air).toHaveAttribute("data-state", "closed")
    await clickStatusChipAfterHover(page, robotChip, "patronus-popover")
    expect(await getOpenedUrls(page)).toEqual([whole.url])
    await expect(air).toHaveAttribute("data-state", "closed")
    const popover = await hoverStatusChip(page, robotChip, "patronus-popover")
    await expect(popover.getByTestId("patronus-name")).toHaveText("Safe Push of the whole air stack")
    await runAndWaitForAnswer(page, "execute", () => popover.getByRole("button", { name: "Cancel Safe Push", exact: true }).click())
    expect((await repo.getPatronusLog()).cancels).toEqual(["whole"])
    await expect(robotChip).toHaveText("Canceling")
    await expect(air.getByTestId("stack-island-landing")).toHaveText("Safe Push of the whole stack is canceling")
  })

  test("should say on the rows of an island that the whole stack lands them in place of their push state, its robot in their hover, and cancel it from there", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRepo("stack_island", { patronus: availableRobots(wholeStackRobot("air", "whole")) })
    await syncAndWaitForBranches()
    for (const name of ["air", "bazel", "deploy"]) {
      await expect(findBranchRow(page, name).getByTestId("landing-span")).toHaveText("lands with the whole air stack")
      await expect(findBranchRow(page, name).getByTestId("branch-status")).toHaveCount(0)
    }
    const popover = await hoverStatusChip(page, findBranchRow(page, "bazel").getByTestId("patronus-chip"), "patronus-popover")
    await expect(popover.getByTestId("patronus-name")).toHaveText("Safe Push of the whole air stack")
    await expect(popover.getByTestId("patronus-lands")).toHaveText("A Safe Push of the whole air stack lands this branch with it")
    await runAndWaitForAnswer(page, "execute", () => popover.getByRole("button", { name: "Cancel Safe Push", exact: true }).click())
    expect((await repo.getPatronusLog()).cancels).toEqual(["whole"])
    // a canceling Safe Push lands nothing: the rows say their push state again
    await expect(findBranchRow(page, "bazel").getByTestId("landing-span")).toHaveCount(0)
    await expect(findBranchRow(page, "bazel").getByTestId("branch-status")).toBeVisible()
  })

  test("should close the pull requests of every branch of the whole stack once its Safe Push merged", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const stack = stackPullRequest("auth", 12)
    // the branches of the stack are on the remote as the pull requests show them; oauth has none
    const own = [pullRequest("auth", 4), pullRequest("login", 5), pullRequest("session", 6)]
    // the robot runs on the stack branch as the remote has it, the commits the sync built
    const running = wholeStackRobot("auth", "whole", { pullRequest: { number: 12, url: stack.url } })
    const repo = await setupRepo("stacked_branches", { patronus: availableRobots(running), pullRequests: withStackPullRequests(availablePullRequests(...own), { auth: stack }) })
    await syncAndWaitForBranches()
    await pushedBefore(page, repo, [...STACKED_BRANCHES.filter(name => name !== "docs"), stackBranchOf("auth")])
    await expect(findBranchRow(page, "login").getByTestId("landing-span")).toHaveText("lands with the whole auth stack")
    // the merge reads the pull requests, which load after the sync
    await expect(findBranchRow(page, "auth").getByTestId("pull-request-chip")).toBeVisible()

    // it merged: the pull requests of the branches it landed are closed, saying with what; its own is Patronus'
    await repo.setPatronus(availableRobots({ ...running, status: "success", finishTime: 1704142800 }))
    await emitTauriEvent(page, "tauri://focus")
    await expect(page.locator("[data-slot=toast]").filter({ hasText: "Whole auth stack merged into master" })).toContainText(
      "closes the pull requests of 3 branches: they landed with the whole stack",
    )
    await expect.poll(async () => (await closedPullRequests(repo)).sort((a, b) => a - b)).toEqual([4, 5, 6])
    for (const [, comment] of await pullRequestComments(repo)) {
      expect(comment).toContain("the Safe Push of the whole auth stack")
    }
  })

  test("should say on every branch of the stack that the whole stack landed it until the update, and offer its Safe Push no more", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // auth forks: login and oauth on one side, session on the other
    const repo = await setupRepo("stacked_branches", { patronus: availableRobots() })
    await syncAndWaitForBranches()
    const members = ["auth", "login", "oauth", "session"]

    // each branch offers its own Safe Push, with what it is built on; the root's row hosts the whole stack, its slot the
    // Safe Push of all four
    for (const [name, label] of [
      ["auth", "Safe Push · 4"],
      ["login", "Safe Push · 2"],
      ["oauth", "Safe Push · 3"],
      ["session", "Safe Push · 2"],
    ]) {
      await expect(slotSafePush(page, name!)).toHaveText(label!)
    }
    // the Safe Push of the whole stack, which the root's menu leads with, lands them all in one robot, from its stack branch
    await findBranchRow(page, "auth").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Safe Push Whole Stack" }).click()
    await expect(safePushPopover(page)).toHaveAttribute("aria-label", "Safe Push of the whole auth stack")
    await runAndWaitForAnswer(page, "execute", () => popoverStart(page).click())
    await expectPatronusStarts(repo, [wholeStackStartRequest("auth")])
    // it pushed the stack branch alone, which the robot runs on
    await expectPushedToRemote(repo, [stackBranchOf("auth")])
    expect(await pushedBranches(repo)).toEqual([stackBranchOf("auth")])
    await expect(findBranchRow(page, "session").getByTestId("landing-span")).toHaveText("lands with the whole auth stack")

    // it merged: every branch of the stack says so, until the update archives them
    await repo.setPatronus(availableRobots(mergedWholeAuthStack(1704142800)))
    await emitTauriEvent(page, "tauri://focus")
    await expect(page.locator("[data-slot=toast]").filter({ hasText: "Whole auth stack merged into master" })).toBeVisible()
    for (const name of members) {
      const row = findBranchRow(page, name)
      await expect(row.getByTestId("landed-with")).toHaveText("Landed with the whole auth stack")
      await expect(row.getByTestId("next-step-slot")).toHaveAttribute("data-step", "none")
      await expect(row.getByTestId("branch-status")).toHaveText("landed")
    }
    await expect(findBranchRow(page, "docs").getByTestId("landed-with")).toHaveCount(0)
    await expect(slotSafePush(page, "docs")).toHaveText("Safe Push")
    // the whole stack has nothing left to start either
    // auth landed: its row is its own, "Whole Stack ›" of its menu has the start of the whole stack
    await openWholeStackSubmenu(page, "auth")
    await expect(page.getByRole("menuitem", { name: "Safe Push Whole Stack" })).toHaveAttribute("aria-disabled", "true")
    await page.keyboard.press("Escape")
    await page.keyboard.press("Escape")
    expect(await pushedBranches(repo)).toEqual([stackBranchOf("auth")])
  })

  // a test of its own: the start above and every menu of the branches it landed ran near the timeout under load
  // (docs/design/e2e-testing.md, "A test of many starts")
  test("should offer no Safe Push, Dry Run or push of the branches the whole stack landed, each saying why, the hover of their chip saying so", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // auth forks: login and oauth on one side, session on the other; the robot of the whole stack runs on its stack branch
    const running = wholeStackRobot("auth", "whole")
    const repo = await setupRepo("stacked_branches", { patronus: availableRobots(running) })
    await syncAndWaitForBranches()
    await expect(findBranchRow(page, "login").getByTestId("landing-span")).toHaveText("lands with the whole auth stack")
    await repo.setPatronus(availableRobots({ ...running, status: "success", finishTime: 1704142800 }))
    await emitTauriEvent(page, "tauri://focus")
    await expect(findBranchRow(page, "oauth").getByTestId("landed-with")).toHaveText("Landed with the whole auth stack")

    const chip = findBranchRow(page, "oauth").getByTestId("landed-with")
    await chip.hover()
    await expect(page.getByTestId("landed-with-popover")).toContainText("In master with the Safe Push of the whole auth stack · the update removes the local copies")
    await page.mouse.move(0, 0)

    // a branch of it: no Safe Push, no Dry Run, no push in its menu, each saying why; S says it too
    await expectLandedActions(page, "oauth", "Landed in master with the whole auth stack")
    await expectLandedActions(page, "session", "Landed in master with the whole auth stack")
    // nor Push with Children of the root: nothing of the stack is left, its stack branch neither
    await findBranchRow(page, "auth").click({ button: "right" })
    await openSubmenu(page, "Stack")
    await expectDisabledItems(page, [["Push with Children", "Merged by Patronus: nothing of auth and its children is left to push"]])
    await closeMenus(page)
  })

  test("should land only what is left of the whole stack after a piece landed its main line, and offer nothing once every branch of it landed", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // auth forks: login and oauth on one side, session on the other; the Safe Push of oauth runs
    const running = robot("oauth", "oauth-robot")
    const repo = await setupRunningRobot(page, setupRepo, syncAndWaitForBranches, "stacked_branches", running, "login")

    // it merged: auth, login and oauth are in master, session is what is left of the whole stack
    const merged = await mergeRunningRobot(page, repo, running)
    await expect(page.locator("[data-slot=toast]").filter({ hasText: "oauth merged into master" })).toBeVisible()
    const rest = "Lands 1 branch · 1 commit into master in one Safe Push: session; auth, login and oauth landed with oauth"
    // auth landed: its row is its own, "Whole Stack ›" of its menu has the start of the whole stack
    await openWholeStackSubmenu(page, "auth")
    const item = page.getByRole("menuitem", { name: "Safe Push Whole Stack" })
    await expect(item).not.toHaveAttribute("aria-disabled", "true")
    await item.hover()
    await expect(openTooltip(page).filter({ hasText: rest })).toHaveText(rest)
    // its popover says the same, and its start lands the rest from the stack branch
    await item.click()
    const popover = safePushPopover(page)
    await expect(popover).toHaveAttribute("aria-label", "Safe Push of the whole auth stack")
    await expect(popover.getByTestId("safe-push-lands")).toHaveText(`${rest}.`)
    await runAndWaitForAnswer(page, "execute", () => popoverStart(page).click())
    await expectPatronusStarts(repo, [wholeStackStartRequest("auth")])
    await expectPushedToRemote(repo, [stackBranchOf("auth")])

    // the robot of the whole stack merged too: nothing of it is left; the session polls the robot it started every
    // minute of its clock
    await repo.setPatronus(availableRobots(merged, mergedWholeAuthStack(1704146400)))
    const toast = page.locator("[data-slot=toast]").filter({ hasText: "Whole auth stack merged into master" })
    await moveClockUntil(repo, 61_000, async () => (await toast.count()) === 1)
    await expect(findBranchRow(page, "session").getByTestId("landed-with")).toHaveText("Landed with the whole auth stack")
    await expect(findBranchRow(page, "login").getByTestId("landed-with")).toHaveText("Landed with oauth")
    const reason = "Landed in master with oauth and the whole auth stack"
    await openWholeStackSubmenu(page, "auth")
    const landed = page.getByRole("menuitem", { name: "Safe Push Whole Stack" })
    await expect(landed).toHaveAttribute("aria-disabled", "true")
    await landed.hover()
    await expect(openTooltip(page).filter({ hasText: reason })).toHaveText(reason)
    await expect(page.getByRole("menuitem", { name: "Dry Run Whole Stack" })).toHaveAttribute("aria-disabled", "true")
  })

  test("should say what is left of the whole stack and who landed a branch, and push it, of the table as it is while the view of the robots is of the table before", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const running = robot("oauth", "oauth-robot")
    const repo = await setupRunningRobot(page, setupRepo, syncAndWaitForBranches, "stacked_branches", running, "login")
    await mergeRunningRobot(page, repo, running)
    await expect(findBranchRow(page, "login").getByTestId("landed-with")).toHaveText("Landed with oauth")
    // every view of a newer table fails from now on: the session shows the view of this one
    await repo.holdRemoteAnswers({ fail: ["repositoryView"] })

    // session, which nothing landed, gets a commit: the whole stack lands its two commits, not the one the view counted
    await repo.commit("(auth/session) Keep the session", { "session-keep.txt": "keep\n" }, 1704150000)
    await syncAndWaitForBranches()
    const rest = "Lands 1 branch · 2 commits into master in one Safe Push: session; auth, login and oauth landed with oauth"
    // auth landed: its row is its own, "Whole Stack ›" of its menu has the start of the whole stack
    await openWholeStackSubmenu(page, "auth")
    const item = page.getByRole("menuitem", { name: "Safe Push Whole Stack" })
    await expect(item).not.toHaveAttribute("aria-disabled", "true")
    await item.click()
    await expect(safePushPopover(page).getByTestId("safe-push-lands")).toHaveText(`${rest}.`)
    await page.keyboard.press("Escape")
    await expectClosed(safePushPopover(page))

    // login gets a commit that view never saw: nothing says it landed, its step says that the view failed
    await repo.commit("(auth/login) Fix the form", { "login-fix.txt": "fix\n" }, 1704150600)
    await syncAndWaitForBranches()
    const login = findBranchRow(page, "login")
    await expect(login.getByTestId("next-step")).toHaveText("Refresh Patronus")
    await expect(login.getByTestId("landed-with")).toHaveCount(0)
    await expect(findBranchRow(page, "auth").getByTestId("landed-with")).toHaveText("Landed with oauth")
    // nothing holds its push as landed either: it pushes the commit that view never saw
    await pushBranchFromRow(page, "login")
    await expectPushedToRemote(repo, ["login"])
  })

  test("should hold the header's push and the push of a branch once their Safe Pushes started, while the view of the robots is of the robots before", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // the session shows the view of no robot
    const { repo, push } = await islandOfFailingViews(page, setupRepo, syncAndWaitForBranches)
    await repo.setPatronus(availableRobots(wholeStackRobot("air", "whole"), robot("deploy", "deploy-robot")))
    // nothing ran, so the focus lists no robots: the overview lists them again
    const { listCalls } = await repo.getPatronusLog()
    const overview = await openLandingOverview(page)
    await overview.getByTestId("patronus-refresh").click()
    await expect.poll(async () => (await repo.getPatronusLog()).listCalls).toBe(listCalls + 1)
    await leaveLandingOverview(page)
    // the robots as they are hold deploy and the branches its Safe Push lands, and the robot of the whole stack the rest
    await expect(push).toHaveCount(0)
    await openIslandMenu(page, "air")
    await expectDisabledItems(page, [[/^Push with Children/, "A Safe Push of deploy is running: it lands 2 commits of air with it"]])
    await closeMenus(page)
    await findBranchRow(page, "deploy").getByRole("button", { name: "More actions for deploy" }).click()
    const pushDeploy = page.getByRole("menu", { name: "More actions for deploy" }).getByRole("menuitem", { name: "Push Branch P" })
    await expect(pushDeploy).toBeDisabled()
    await page.keyboard.press("Escape")
    expect(await remotePushes(repo)).toEqual([])
  })

  test("should take the whole stack branch along in the header's push once its own robot ended, while the view of the robots says it runs", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const running = wholeStackRobot("air", "whole")
    const repo = await setupRepo("stack_island", { patronus: availableRobots(running) })
    await syncAndWaitForBranches()
    // its Safe Push put the stack branch on the remote; the sync rebuilt it with 2 commits that remote lacks
    await pushedBefore(page, repo, [stackBranchOf("air")], { lacking: 2 })
    const push = islandPush(page, "air")
    // while its robot runs it holds the stack branch and every branch it lands
    await expect(push).toHaveCount(0)
    // every view of newer robots fails from now on: the session shows the one of the robot running
    await repo.holdRemoteAnswers({ fail: ["repositoryView"] })
    await repo.setPatronus(availableRobots({ ...running, status: "failure", finishTime: 1704142800 }))
    await emitTauriEvent(page, "tauri://focus")
    // the robots as they are hold nothing: the header's push takes the stack branch along
    await expect(push).toHaveAccessibleName("Push with Children (8 branches)")
    await runAndWaitForAnswer(page, "execute", () => push.click())
    expect((await remotePushes(repo)).at(-1)).toEqual(["air", "bazel", "bridge", "deploy", "runtime", "side-fix", "side-test", "stack:air"])
  })

  test("should leave the whole stack branch out of the header's push once a branch of it is parked, while the view of the robots is of the table before", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // the session shows the view of the table before the park
    const { repo, push } = await islandOfFailingViews(page, setupRepo, syncAndWaitForBranches)
    await findBranchRow(page, "side-test").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Park Branch…" }).click()
    await expect(page.getByTestId("inline-park-input").getByRole("textbox")).toBeFocused()
    await runAndWaitForSync(page, () => page.keyboard.press("Enter"))
    // the stack branch holds the commits of parked side-test: it stays local, the others go
    await expect(push).toHaveAccessibleName("Push with Children (6 branches)")
    await runAndWaitForAnswer(page, "execute", () => push.click())
    expect((await remotePushes(repo)).at(-1)).toEqual(["air", "bazel", "bridge", "deploy", "runtime", "side-fix"])
  })

  test("should refuse the restart of the failed robot of the whole stack once Safe Pushes of its branches landed every branch of it, on every surface that offers it", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // the robot of the whole stack failed on the stack branch the remote has; then the user landed it in pieces: the
    // Safe Pushes of deploy and side-test run, between them they land every branch of the stack
    const failed = wholeStackRobot("air", "whole", { status: "failure", finishTime: 1704139300 })
    const deploy = robot("deploy", "deploy-robot")
    const sideTest = robot("side-test", "side-test-robot")
    const repo = await setupRepo("stack_island", { patronus: availableRobots(failed, deploy, sideTest) })
    await syncAndWaitForBranches()
    // the remote has the stack branch as the sync built it
    await pushedBefore(page, repo, [stackBranchOf("air")])
    const restartInOverview = (overview: Locator) => overview.getByRole("button", { name: "Restart Safe Push of the whole air stack" })
    // while they run, its restart waits for them: the robot of a branch lands a part of the stack
    await expect(findBranchRow(page, "side-fix").getByTestId("landing-span")).toHaveText("lands with side-test")
    await openIslandMenu(page, "air")
    await expectDisabledItems(page, [["Restart Safe Push", "A Safe Push of deploy is running: wait until it merges"]])
    await page.keyboard.press("Escape")
    await expectClosed(page.getByRole("menu"))
    // while they run, the failed robot is finished history: the landing overview tells it in the line of the last day
    const running = await openLandingOverview(page)
    await expect(running.getByTestId("landing-finished")).toContainText("the whole air stack failed")
    await expect(restartInOverview(running)).toHaveCount(0)
    await leaveLandingOverview(page)

    // both merged: nothing of the stack is left to restart, with or without a push of its stack branch
    await mergeRunningRobots(page, repo, [deploy, sideTest], 1704142800, [failed])
    await expect(findBranchRow(page, "side-fix").getByTestId("landed-with")).toHaveText("Landed with side-test")
    const reason = "Landed in master with deploy and side-test"
    // the island's "⋯"
    await openIslandMenu(page, "air")
    await expectDisabledItems(page, [["Restart Safe Push", reason]])
    await page.keyboard.press("Escape")
    await expectClosed(page.getByRole("menu"))
    // "Whole Stack ›" of the root's menu
    await openWholeStackSubmenu(page, "air")
    await expectDisabledItems(page, [["Restart Safe Push", reason]])
    await page.keyboard.press("Escape")
    await page.keyboard.press("Escape")
    await expectClosed(page.getByRole("menu"))
    // the header offers no step, and the landing overview has the stack in master, its failed robot no move any more
    await expect(island(page, "air").getByTestId("stack-island-actions").getByTestId("next-step-slot")).toHaveAttribute("data-step", "none")
    const overview = await openLandingOverview(page)
    await expect(landingRow(overview.getByTestId("landing-in-master"), "air").getByTestId("landing-row-reason")).toHaveText(reason)
    await expect(restartInOverview(overview)).toHaveCount(0)
    expect(await restartedRobots(repo)).toEqual([])
  })

  test("should say that the pull request of the whole stack no longer matches it once a piece landed the root, and close it only when asked", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const running = robot("login", "login-robot")
    const repo = await setupRepo("stacked_branches", {
      patronus: availableRobots(running),
      pullRequests: withStackPullRequests(availablePullRequests(), { auth: stackPullRequest("auth", 12) }),
    })
    await syncAndWaitForBranches()
    await expect(findBranchRow(page, "auth").getByTestId("landing-span")).toHaveText("lands with login")
    // the merge reads the pull requests, which load after the sync: #12 is known once its Request Review… is at the root
    await expect(findBranchRow(page, "auth").getByTestId("request-review-anchor")).toBeAttached()

    // the Safe Push of login lands auth, the root: the pull request of the whole stack shows a stack that is no more
    await repo.setPatronus(availableRobots({ ...running, status: "success", finishTime: 1704142800 }))
    await emitTauriEvent(page, "tauri://focus")
    const merged = page.locator("[data-slot=toast]").filter({ hasText: "login merged into master" })
    await expect(merged).toContainText("Safe Push · #12 no longer matches the auth stack: login landed")
    expect(gitHubWrites(await repo.getGitHubLog())).toEqual([])
    // read: closed, it would cover the items of the root's menu
    await closeToast(merged)

    // the root's preview says it and asks in the root's row
    const preview = await openBranchPreview(page, "auth")
    const notice = preview.getByTestId("orphaned-stack-pull-request")
    await expect(notice).toContainText("#12 no longer matches the auth stack: login landed.")
    await notice.getByRole("button", { name: "Close Pull Request #12…" }).click()
    await expectClosed(preview)
    const confirm = page.locator('tr[data-branch-of="auth"]').filter({ has: page.getByRole("button", { name: "Close Pull Request", exact: true }) })
    await expect(confirm).toContainText("Close pull request #12")
    await page.keyboard.press("Escape")
    await expect(confirm).toHaveCount(0)
    expect(gitHubWrites(await repo.getGitHubLog())).toEqual([])

    // the root's menu: the same, and the close goes to GitHub only from the confirmation
    await openWholeStackSubmenu(page, "auth")
    await page.getByRole("menuitem", { name: "Close Pull Request #12…" }).click()
    await confirm.getByRole("button", { name: "Close Pull Request", exact: true }).click()
    await expect.poll(() => closedPullRequests(repo)).toEqual([12])
    expect(await pullRequestComments(repo)).toEqual([[12, "Closed in Branch Deck: #12 no longer matches the auth stack: login landed."]])
    await expect(page.locator("[data-slot=toast]").filter({ hasText: "Closed pull request #12" })).toBeVisible()
  })

  test("should offer the close of the pull request of the whole stack in the island header once it no longer matches", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupAirLandedWithBazel(page, setupRepo, syncAndWaitForBranches)
    const line = island(page, "air").getByTestId("orphaned-stack-pull-request")
    await expect(line).toContainText("#12 no longer matches the air stack")
    // the line is in the toggle of the header: the close is beside its actions
    await expect(island(page, "air").getByTestId("stack-island-open-pull-request")).toHaveCount(0)
    await island(page, "air").getByRole("button", { name: "Close Pull Request #12…" }).click()
    const confirm = page.locator('tr[data-branch-of="air"]').filter({ has: page.getByRole("button", { name: "Close Pull Request", exact: true }) })
    await expect(confirm).toContainText("Close pull request #12")
  })

  test("should say on the rows of the frame that the close of the pull request of the whole stack waits for the first sync, in the island header and its menu", async ({
    page,
    setupRepo,
  }) => {
    // the session of a warm start syncs as it opens
    const repo = await setupAirLandedWithBazel(page, setupRepo, () => Promise.resolve(), { warmStart: true })
    const close = island(page, "air").getByRole("button", { name: "Close Pull Request #12…" })
    await expect(close).toBeEnabled()
    // the frame holds what its session knew: what landed the root comes after the merge, under load after the button
    await expect(island(page, "air").getByTestId("orphaned-stack-pull-request")).toContainText("#12 no longer matches the air stack: bazel landed")

    // the next start shows the frame its session saved, what landed the root with it, its first sync held
    await repo.holdRemoteAnswers({ hold: ["sync"] })
    await reloadWarm(page, repo)
    await expect(page.locator("[data-cached=true]")).toBeVisible()
    await expect(island(page, "air").getByTestId("orphaned-stack-pull-request")).toContainText("#12 no longer matches the air stack: bazel landed")
    await expect(close).toBeDisabled()
    // the hover of a disabled button is its wrapper's
    await close.locator("..").hover()
    await expect(page.locator("[data-slot=tooltip-content][data-open]", { hasText: "Waits for the first sync" })).toBeVisible()
    await openIslandMenu(page, "air")
    await expectWaitingForTheFirstSync(page, page.getByRole("menuitem", { name: "Close Pull Request #12…" }))

    await releaseTheFirstSync(page, repo)
    await expect(close).toBeEnabled()
    await openIslandMenu(page, "air")
    await page.getByRole("menuitem", { name: "Close Pull Request #12…" }).click()
    const confirm = page.locator('tr[data-branch-of="air"]').filter({ has: page.getByRole("button", { name: "Close Pull Request", exact: true }) })
    await expect(confirm).toContainText("Close pull request #12")
    expect(await closedPullRequests(repo)).toEqual([])
  })

  test("should hold the confirmation of the close of the pull request of the whole stack while another process holds its state, and close it after", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // docs heads no stack, and its stack branch still has #12: it no longer matches
    const repo = await setupRepo("stacked_branches", { pullRequests: withStackPullRequests(availablePullRequests(), { docs: stackPullRequest("docs", 12) }) })
    await syncAndWaitForBranches()
    const preview = await openBranchPreview(page, "docs")
    await preview.getByTestId("orphaned-stack-pull-request").getByRole("button", { name: "Close Pull Request #12…" }).click()
    const confirm = page.locator('tr[data-branch-of="docs"]').filter({ has: page.getByRole("button", { name: "Close Pull Request", exact: true }) })
    const submit = confirm.getByRole("button", { name: "Close Pull Request", exact: true })
    await expect(submit).toBeEnabled()

    // bd of another process writes the state of #12 meanwhile: the confirmation waits for it, and says so
    await repo.setForeignOperation({ kind: "closePullRequest", number: 12, comment: "Closed by an agent." }, [{ kind: "pullRequest", number: 12, field: "state" }])
    await expect(submit).toBeDisabled()
    await expect(submit).toHaveAttribute("data-disabled-reason", "bd: Closing #12…")
    await submit.hover()
    await expect(page.locator("[data-slot=tooltip-content][data-open]", { hasText: "bd: Closing #12…" })).toBeVisible()
    expect(await closedPullRequests(repo)).toEqual([])

    // its record left the registry: the same confirmation closes #12, once
    await repo.setForeignOperation(null)
    await expect(submit).toBeEnabled()
    await submit.click()
    await expect.poll(() => closedPullRequests(repo)).toEqual([12])
    expect(await pullRequestComments(repo)).toEqual([[12, "Closed in Branch Deck: #12 no longer matches the docs stack: it no longer forks."]])
  })
})
