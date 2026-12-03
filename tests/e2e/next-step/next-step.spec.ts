// @spec openspec/specs/branch/next-step/spec.md
import type { Locator, Page } from "@playwright/test"
import type { PatronusProfile, PatronusReviewRequirement, PullRequest } from "../../../src/lib/bindings"
import { test, expect, expectErrorLog } from "../fixtures/test-fixtures"
import { openActivityWindow } from "../helpers/activity-helpers"
import { waitForTransitionsSettled } from "../helpers/aria-snapshot-helpers"
import { findBranchRow, getLandingNode, getRowWait } from "../helpers/branch-helpers"
import {
  APPROVED_BY_CODE_OWNER,
  AWAITING_CODE_OWNER,
  NO_REVIEW_NEEDED,
  NOT_EVALUATED,
  availableRobots,
  codeOwner,
  evaluatedGroup,
  robot,
  startRequest,
  setupApprovalsDismissedByPush,
} from "../helpers/patronus-helpers"
import { availablePullRequests, createPullRequestDialog, getOpenedUrls, gitHubRequests, gitHubWrites, pullRequest, repoPath, reviewer } from "../helpers/pull-request-helpers"
import { expectPushedToRemote, holdRemotePushes, pushedBefore, pushedToast, pushedBranches } from "../helpers/push-helpers"
import { addRecentProject, switchRepository } from "../helpers/repository-switch-helpers"
import { availableReviewRequests } from "../helpers/review-request-helpers"
import { openBranchPreview } from "../helpers/review-status-helpers"
import { openReviewWindow } from "../helpers/review-window-helpers"
import { chooseProfile, expectPopoverWithoutReview, openSafePushWithKey, popoverStart, safePushPopover, slotSafePush } from "../helpers/safe-push-helpers"
import { openSubmenu } from "../helpers/selection-helpers"
import { openLinkedSubWindow } from "../helpers/sub-window-helpers"
import { moveClockUntil, pushedRemote, runAndWaitForAnswer } from "../helpers/sync-helpers"
import type { SyncOverrides, TestRepositoryBuilder } from "../helpers/test-repository"
import { holdToast } from "../helpers/toast-helpers"
import { expectClosed, waitForStepFacts, openTooltip } from "../helpers/wait-helpers"

const BRANCH = "JIRA-456"

/** The pull request of the screenshot of 2026-10-17: the bot approved, the code owner is asked */
/** IJPL Code Platform has to approve, Ilya Korennoy is suggested and not asked */
const UNASKED_CODE_OWNER: PatronusReviewRequirement = {
  ...AWAITING_CODE_OWNER,
  groups: [evaluatedGroup("IJPL Code Platform", false, [codeOwner("Ilya Korennoy", "ikorennoy", { suggested: true, approvalState: "reviewing" })])],
}

const AWAITED = pullRequest(BRANCH, 1078, { reviewers: [reviewer("junie-jetbrains", "approved"), reviewer("ikorennoy", "requested")] })

/**
 * issue_links mirrored to `acme/monorepo`, JIRA-456 pushed (its remote branch has its commits; not on the remote with
 * `unpushed`), with these pull requests; Patronus answers the review pre-check of JIRA-456 with `answer`
 */
async function setup(
  page: Page,
  setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<unknown>,
  answer: PatronusReviewRequirement,
  pullRequests: PullRequest[],
  robots = availableRobots(),
  { unpushed = false, otherRepository, ...options }: { unpushed?: boolean; otherRepository?: string } & Record<string, unknown> = {},
): Promise<TestRepositoryBuilder> {
  const repo = await setupRepo("issue_links", {
    patronus: { ...robots, githubRepository: "acme/monorepo" },
    pullRequests: gitHubOf(...pullRequests),
    syncOverrides: unpushed ? undefined : pushedRemote(BRANCH),
    ...options,
  })
  await repo.setReviewAnswers({ answers: { [BRANCH]: answer } })
  // a second recent project before the first sync: its reload costs no second sync
  if (otherRepository !== undefined) {
    await addRecentProject(page, otherRepository)
  }
  await syncAndWaitForBranches()
  await expect(page.getByTestId("unassigned-commits-section")).toBeVisible()
  await waitForStepFacts(page.getByTestId("next-step-slot"))
  return repo
}

/** The GitHub of these pull requests, the code owner Ilya Korennoy a collaborator; the next pull request created is #1079 */
function gitHubOf(...pullRequests: PullRequest[]) {
  return { ...availablePullRequests(...pullRequests), users: [{ login: "ikorennoy", name: "Ilya Korennoy" }], nextNumber: 1079 }
}

/**
 * JIRA-456 not on the remote (or as `syncOverrides` has it), its approvals missing, no pull request: the creations of
 * its "Create pull request" dialog reach the fake GitHub (`POST pulls` of its log)
 */
async function setupUnpushedCreation(
  page: Page,
  setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<unknown>,
  syncOverrides?: SyncOverrides,
) {
  return setup(page, setupRepo, syncAndWaitForBranches, AWAITING_CODE_OWNER, [], availableRobots(), { unpushed: true, syncOverrides })
}

function slot(page: Page) {
  return findBranchRow(page, BRANCH).getByTestId("next-step-slot")
}

/** A click on the Safe Push of JIRA-456's slot, which offers it, that has something to say: its popover at the slot */
async function clickSafePushForPopover(page: Page) {
  await expect(slot(page)).toHaveAttribute("data-step", "safePush")
  await slotSafePush(page, BRANCH).click()
  const popover = safePushPopover(page)
  await expect(popover).toHaveAttribute("data-decision", "confirm")
  return popover
}

/** "Safe Push" (its key S in the name), not "Safe Push With Profile…" nor "Safe Push Without Review…" */
const SAFE_PUSH_ITEM = { name: /^Safe Push( S)?$/ }

/**
 * The start of JIRA-456 from #1078 (`/patronus merge`): the comment reached the fake GitHub, whose bot answers it with
 * 👍, and Patronus lists the robot it started from then on, so a list the engine asks after the 👍 has it; the engine
 * reads the bot's reply and the robots on the clock of the session, which the test moves until the start answered;
 * then the toast of the started robot, with Open in Patronus and Cancel Safe Push
 */
async function expectStartedFromPullRequest(page: Page, repo: TestRepositoryBuilder) {
  // the start posts the comment once it ran its checks, seconds under load
  await expect.poll(() => gitHubRequests(repo, "POST", "issues", 1078, "comments"), { timeout: 0 }).toEqual([{ body: "/patronus merge --keep-source-branch" }])
  const started = robot(BRANCH, "pr-robot", { sourceRevision: null, startTime: Math.floor(Date.now() / 1000), pullRequest: { number: 1078, url: AWAITED.url } })
  await repo.setPatronus(availableRobots(started))
  const toast = page.locator("[data-slot=toast]", { hasText: "Safe Push started" })
  await moveClockUntil(repo, 3000, async () => (await toast.count()) === 1)
  await expectStartedToast(page)
}

/** The toast of a started Safe Push: Open in Patronus, and Cancel Safe Push below the text */
async function expectStartedToast(page: Page) {
  const toast = page.locator("[data-slot=toast]", { hasText: "Safe Push started" })
  await expect(toast).toBeVisible()
  await expect(toast.getByRole("button", { name: "Open in Patronus" })).toBeVisible()
  await expect(toast.getByRole("button", { name: "Cancel Safe Push" })).toBeVisible()
}

/** JIRA-456 with its open pull request #7 into `base`, a virtual branch: the step retargets it */
async function setupRetarget(
  page: Page,
  setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<unknown>,
  base: string,
): Promise<TestRepositoryBuilder> {
  const repo = await setup(page, setupRepo, syncAndWaitForBranches, NO_REVIEW_NEEDED, [pullRequest(BRANCH, 7, { baseRefName: base })])
  await expect(slot(page)).toHaveAttribute("data-step", "retarget")
  return repo
}

/**
 * GitHub got the retarget of pull request `number` into master, the toast said so, and the step of `stepSlot` is the
 * Safe Push that counts its approvals now. After the answer of the retarget (`execute`)
 */
async function expectRetargeted(page: Page, repo: TestRepositoryBuilder, number = 7, stepSlot = slot(page)) {
  expect(gitHubWrites(await repo.getGitHubLog())).toEqual([["PATCH", repoPath("pulls", number), { base: "master" }]])
  await expect(page.locator("[data-slot=toast]", { hasText: `Retargeted #${number} to master` })).toBeVisible()
  await expect(stepSlot).toHaveAttribute("data-step", "safePush")
}

async function openMenu(page: Page) {
  await findBranchRow(page, BRANCH).click({ button: "right" })
  return page.getByRole("menu")
}

/**
 * The branch menu with Safe Push and Safe Push With Profile… disabled, and Dry Run `dryRun` (it needs no approval); its
 * Patronus › stays open
 */
async function expectSafePushItemsDisabled(page: Page, dryRun: "enabled" | "disabled"): Promise<Locator> {
  const menu = await openMenu(page)
  await expect(menu.getByRole("menuitem", SAFE_PUSH_ITEM)).toBeDisabled()
  await openSubmenu(page, "Patronus")
  await expect(menu.getByRole("menuitem", { name: "Safe Push With Profile…" })).toBeDisabled()
  const dryRunItem = menu.getByRole("menuitem", { name: "Dry Run" })
  await (dryRun === "enabled" ? expect(dryRunItem).toBeEnabled() : expect(dryRunItem).toBeDisabled())
  return menu
}

test.describe("Next step", () => {
  test("should wait for the code owner the pull request asks, never offer a Safe Push that fails, and say why on S", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setup(page, setupRepo, syncAndWaitForBranches, AWAITING_CODE_OWNER, [AWAITED])

    // the wait is a state: the Status cell says it and opens the pull request it waits in; the slot offers no action
    await expect(slot(page)).toHaveAttribute("data-step", "awaiting")
    await expect(slot(page).getByTestId("next-step")).toHaveCount(0)
    const wait = getRowWait(findBranchRow(page, BRANCH))
    await expect(wait).toHaveText("Awaiting review")
    await expect(wait).toHaveAttribute("data-tone", "quiet")
    await wait.hover()
    await expect(page.getByTestId("step-wait-hover")).toHaveText("Awaiting Ilya Korennoy · IJPL Code Platform\nOpen Pull Request #1078O")
    // the chip of the pull request keeps its own state: the row doesn't say it twice
    await expect(findBranchRow(page, BRANCH).getByTestId("pull-request-chip")).not.toContainText("Awaiting")
    await wait.click()
    expect(await getOpenedUrls(page)).toEqual([AWAITED.url])
    // O on the focused row opens it too
    await findBranchRow(page, BRANCH).focus()
    await page.keyboard.press("o")
    await expect.poll(() => getOpenedUrls(page)).toEqual([AWAITED.url, AWAITED.url])

    // "⋯": Safe Push and its profile disabled with the reason, Dry Run needs no approval, Check Approvals Again
    const menu = await expectSafePushItemsDisabled(page, "enabled")
    await expect(menu.getByRole("menuitem", { name: "Check Approvals Again" })).toBeEnabled()
    await menu.getByRole("menuitem", SAFE_PUSH_ITEM).hover()
    await expect(openTooltip(page, { name: "Waits for" })).toHaveText("Waits for the approval of IJPL Code Platform: Ilya Korennoy is requested on #1078")
    await page.keyboard.press("Escape")

    // S on the row: the same reason, a precondition, and no popover
    await findBranchRow(page, BRANCH).focus()
    await page.keyboard.press("s")
    const toast = page.locator("[data-slot=toast]", { hasText: `Safe Push of ${BRANCH} waits for Ilya Korennoy` })
    await expect(toast).toHaveAttribute("data-type", "info")
    await expect(toast).toContainText("IJPL Code Platform · requested on #1078")
    await expect(toast.getByRole("button", { name: "Open Pull Request" })).toBeVisible()
    await expectClosed(safePushPopover(page))
  })

  test("should say in the popover that Patronus doesn't tell whose approvals count, and refuse the start once they are missing", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // a Patronus that doesn't evaluate the pull request yet: nobody can tell whether the bot's approval counts
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, NOT_EVALUATED, [AWAITED])
    // GitHub waits for ikorennoy: the Status cell says so, S still opens the start
    await expect(getRowWait(findBranchRow(page, BRANCH))).toHaveText("Awaiting review")
    const popover = await openSafePushWithKey(page, BRANCH)
    await expect(popover).toHaveAttribute("data-decision", "confirm")
    await expect(popover.getByTestId("safe-push-review")).toHaveText("Patronus doesn't tell yet whose approvals count: Branch Deck can't check junie-jetbrains's approval.")
    await expect(popover.getByTestId("safe-push-from-pull-request")).toHaveText("Comments /patronus merge on #1078: Patronus reports there and closes it once merged.")
    await popover.getByRole("button", { name: "Cancel" }).click()
    await expectClosed(popover)

    // Patronus evaluates it now: Check Approvals Again asks again, not the kept answer
    await repo.setReviewAnswers({ answers: { [BRANCH]: AWAITING_CODE_OWNER } })
    const menu = await openMenu(page)
    await openSubmenu(page, "Patronus")
    await menu.getByRole("menuitem", { name: "Check Approvals Again" }).click()
    await expect.poll(async () => (await repo.getReviewReadinessCalls()).some(call => call.recheck && call.branches.includes(BRANCH))).toBe(true)
    await expect(getRowWait(findBranchRow(page, BRANCH))).toHaveText("Awaiting review")
    await getRowWait(findBranchRow(page, BRANCH)).hover()
    await expect(page.getByTestId("step-wait-hover")).toHaveText("Awaiting Ilya Korennoy · IJPL Code Platform\nOpen Pull Request #1078O")

    // the menu's Safe Push says why: Patronus would fail it
    const menuAgain = await openMenu(page)
    await expect(menuAgain.getByRole("menuitem", SAFE_PUSH_ITEM)).toBeDisabled()
    await page.keyboard.press("Escape")
    // S says why in a toast, and opens no popover
    await findBranchRow(page, BRANCH).focus()
    await page.keyboard.press("s")
    await expect(page.locator("[data-slot=toast]", { hasText: `Safe Push of ${BRANCH} waits for Ilya Korennoy` })).toHaveAttribute("data-type", "info")
    await expectClosed(safePushPopover(page))
  })

  test("should wait for the code owner a stacked branch's own pull request asks, not for its root", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // oauth is built on auth and login; its pull request goes into master, its Safe Push lands the three of them
    const own = pullRequest("oauth", 8, { reviewers: [reviewer("junie-jetbrains", "approved"), reviewer("ikorennoy", "requested")] })
    const repo = await setupRepo("stacked_branches", { patronus: { ...availableRobots(), githubRepository: "acme/monorepo" }, pullRequests: availablePullRequests(own) })
    await repo.setReviewAnswers({ answers: { oauth: AWAITING_CODE_OWNER } })
    await syncAndWaitForBranches()

    const row = findBranchRow(page, "oauth")
    const oauthSlot = row.getByTestId("next-step-slot")
    await expect(oauthSlot).toHaveAttribute("data-step", "awaiting")
    await expect(getRowWait(row)).toHaveText("Awaiting review")
    await getRowWait(row).hover()
    await expect(page.getByTestId("step-wait-hover")).toHaveText("Awaiting Ilya Korennoy · IJPL Code Platform\nOpen Pull Request #8O")
    // Patronus is asked for the stacked branch itself, its start the comment on #8
    expect((await repo.getReviewReadinessCalls()).some(call => call.branches.includes("oauth"))).toBe(true)
    // S says why, naming the branch, and opens no form
    await row.focus()
    await page.keyboard.press("s")
    const toast = page.locator("[data-slot=toast]", { hasText: "Safe Push of oauth waits for Ilya Korennoy" })
    await expect(toast).toHaveAttribute("data-type", "info")
    await expect(toast).toContainText("IJPL Code Platform · requested on #8")
    await expectClosed(safePushPopover(page))
  })

  test("should offer Safe Push once the code owner approved, name whose approval counts, and start it from the pull request with a click", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const approved = pullRequest(BRANCH, 1078, { reviewers: [reviewer("junie-jetbrains", "approved"), reviewer("ikorennoy", "approved")] })
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, APPROVED_BY_CODE_OWNER, [approved])
    await expect(slot(page)).toHaveAttribute("data-step", "safePush")
    await slotSafePush(page, BRANCH).hover()
    await expect(openTooltip(page, { name: "Lands" })).toHaveText(`Lands ${BRANCH} into master once the checks passS`)

    // S: the popover names whose approval counts and where the start comments
    const popover = await openSafePushWithKey(page, BRANCH)
    await expect(popover.getByTestId("safe-push-review")).toHaveText("Approved by Ilya Korennoy for IJPL Code Platform.")
    await expect(popover.getByTestId("safe-push-from-pull-request")).toHaveText("Comments /patronus merge on #1078: Patronus reports there and closes it once merged.")
    await expect(popoverStart(page)).toBeEnabled()
    await page.keyboard.press("Escape")
    await expectClosed(popover)

    // nothing to say: the click starts at once, a comment on the pull request
    await slotSafePush(page, BRANCH).click()
    await expectStartedFromPullRequest(page, repo)
    await expectClosed(safePushPopover(page))
  })

  test("should keep Safe Push while Patronus doesn't tell whose approvals count, and say so before it starts", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const botApproved = pullRequest(BRANCH, 1078, { reviewers: [reviewer("junie-jetbrains", "approved")] })
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, NOT_EVALUATED, [botApproved])
    const popover = await clickSafePushForPopover(page)
    await expect(popover.getByTestId("safe-push-review")).toHaveText("Patronus doesn't tell yet whose approvals count: Branch Deck can't check junie-jetbrains's approval.")
    await expect(popoverStart(page)).toHaveText("Safe Push")
    await popoverStart(page).click()
    await expectClosed(popover)
    await expectStartedFromPullRequest(page, repo)
  })

  test("should wait for the reviewer GitHub asks while Patronus can't judge the approvals, keep Safe Push, and tell the approval", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // the screenshot of 2026-10-18: a bot approved #1078, Patronus doesn't tell whose approvals count, ikorennoy is asked
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, NOT_EVALUATED, [AWAITED], availableRobots(), { reviewRequests: availableReviewRequests([]) })
    await expect(slot(page)).toHaveAttribute("data-step", "awaiting")
    await expect(getRowWait(findBranchRow(page, BRANCH))).toHaveText("Awaiting review")
    // the node waits, never "Ready to land"
    const node = findBranchRow(page, BRANCH).getByTestId("lane-node")
    await expect(node).toHaveAttribute("data-kind", "waiting")
    await findBranchRow(page, BRANCH).getByTestId("lane-node-target").hover()
    await expect(page.getByTestId("lane-node-details").filter({ hasText: "Waits for ikorennoy" })).toHaveText(
      "Waits for ikorennoy on #1078 · Patronus can't tell yet whether the approvals there count: the start checks them\nOpen Pull Request #1078",
    )
    await page.mouse.move(0, 0)
    // Patronus may still take it: S opens the start, which says that it checks the approvals
    const popover = await openSafePushWithKey(page, BRANCH)
    await expect(popover).toHaveAttribute("data-decision", "confirm")
    await expect(popover.getByTestId("safe-push-review")).toContainText("Patronus doesn't tell yet whose approvals count")
    await page.keyboard.press("Escape")
    await expectClosed(popover)

    // ikorennoy approves: GitHub waits for nobody, Patronus still can't judge, the approval is news
    await repo.setPullRequests(availablePullRequests(pullRequest(BRANCH, 1078, { reviewers: [reviewer("junie-jetbrains", "approved"), reviewer("ikorennoy", "approved")] })))
    // the session's poll of the review requests lists the pull requests while a subject waits for approvals
    const toast = page.locator("[data-slot=toast]", { hasText: `ikorennoy approved ${BRANCH}` })
    await moveClockUntil(repo, 300_000, () => toast.isVisible())
    await expect(toast).toBeVisible()
    await expect(slot(page)).toHaveAttribute("data-step", "safePush")
    // nobody judged it yet: the user's step, not "Ready to land"
    await expect(node).toHaveAttribute("data-kind", "yourStep")
  })

  test("should offer Create Pull Request… with the code owner when approvals count only in one", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setup(page, setupRepo, syncAndWaitForBranches, AWAITING_CODE_OWNER, [])
    await expect(slot(page)).toHaveAttribute("data-step", "createPullRequest")
    const step = slot(page).getByTestId("next-step")
    await expect(step).toHaveText("Create Pull Request…")

    const menu = await openMenu(page)
    await menu.getByRole("menuitem", SAFE_PUSH_ITEM).hover()
    await expect(openTooltip(page, { name: "Code owners" })).toHaveText("Code owners must approve in a pull request: IJPL Code Platform")
    await page.keyboard.press("Escape")

    await step.click()
    const dialog = createPullRequestDialog(page)
    await expect(dialog.getByTestId("create-pull-request-reviewers").locator("[data-slot=combobox-chip]")).toHaveText(["ikorennoy"])
  })

  test("should create the pull request of a branch not on the remote yet: Create pushes it, Cancel pushes nothing, the move made from the click", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupUnpushedCreation(page, setupRepo, syncAndWaitForBranches)
    // the step of the slot, never a "push first": the push is the dialog's to make
    await expect(slot(page)).toHaveAttribute("data-step", "createPullRequest")
    const step = slot(page).getByTestId("next-step")
    await expect(step).toBeEnabled()
    await step.click()
    const dialog = createPullRequestDialog(page)
    await expect(dialog.getByTestId("create-pull-request-submit")).toHaveText(/^Create Pull Request/)
    await page.keyboard.press("Escape")
    await expectClosed(dialog)
    expect(await pushedBranches(repo)).toEqual([])

    // the menu offers it too, and its Create pushes the branch, then creates the pull request
    const menu = await openMenu(page)
    await menu.getByRole("menuitem", { name: "Create Pull Request…" }).click()
    await expect(dialog).toBeVisible()
    const node = getLandingNode(findBranchRow(page, BRANCH))
    await expect(node).toHaveAttribute("data-kind", "yourStep")
    // GitHub creates it only when the test lets it
    await repo.holdRemoteAnswers({ hold: ["createPullRequest"] })
    await dialog.getByTestId("create-pull-request-submit").click()
    // the creation is the move made: the branch waits for GitHub from the click on, the push and the mirror included
    await expect(node).toHaveAttribute("data-kind", "waiting")
    await runAndWaitForAnswer(page, "execute", () => repo.holdRemoteAnswers({ release: ["createPullRequest"] }))
    await expect(page.locator("[data-slot=toast]", { hasText: "Created pull request #1079" })).toBeVisible()
    await expectClosed(dialog)
    await expectPushedToRemote(repo, [BRANCH])
    // GitHub got the pull request, after the push, with the code owner Patronus suggests as its reviewer
    expect(gitHubWrites(await repo.getGitHubLog())).toEqual([
      ["POST", repoPath("pulls"), expect.objectContaining({ head: `user-name/virtual/${BRANCH}`, base: "master" })],
      ["POST", repoPath("issues", 1079, "assignees"), { assignees: ["user-name"] }],
      ["POST", repoPath("pulls", 1079, "requested_reviewers"), { reviewers: ["ikorennoy"] }],
    ])
    // one action, one toast: the push says nothing of its own
    await expect(pushedToast(page, BRANCH)).toHaveCount(0)
  })

  test("should create the pull request of the dialog of the review window in its repository when the main window opens another during its push", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
    otherRepository,
  }) => {
    // the push goes to the test server: its real push to the remote of the template
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, AWAITING_CODE_OWNER, [], availableRobots(), { unpushed: true, otherRepository })
    // the review window of the branch, beside the main window: its Create Pull Request… opens its dialog there
    const window = await openLinkedSubWindow(page, await openReviewWindow(page, BRANCH))
    await window.getByTestId("branch-review-actions").getByRole("button", { name: "Create Pull Request…" }).click()
    const dialog = createPullRequestDialog(window)
    await expect(dialog.getByTestId("create-pull-request-submit")).toBeEnabled()
    // the remote takes the push of the creation only when the test lets it
    await repo.holdRemoteAnswers({ hold: ["push"] })
    await dialog.getByTestId("create-pull-request-submit").click()
    await repo.arrival("push")

    // the main window opens another repository while the push runs: the window creates it in its own repository
    await switchRepository(page, otherRepository)
    await runAndWaitForAnswer(window, "execute", () => repo.holdRemoteAnswers({ release: ["push"] }))
    await expect(window.locator("[data-slot=toast]", { hasText: "Created pull request #1079" })).toBeVisible()
    await expectClosed(dialog)
    await expectPushedToRemote(repo, [BRANCH])
    expect(gitHubWrites(await repo.getGitHubLog())).toContainEqual(["POST", repoPath("pulls"), expect.objectContaining({ head: `user-name/virtual/${BRANCH}` })])

    // back in it, the row has its pull request
    await switchRepository(page, repo.path)
    await expect(findBranchRow(page, BRANCH).getByTestId("pull-request-chip")).toHaveText("#1079")
  })

  test("should open GitHub's form of a branch not on the remote yet from its preview, after the push", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, NO_REVIEW_NEEDED, [], availableRobots(), { unpushed: true })
    const preview = await openBranchPreview(page, BRANCH)
    await preview.getByRole("button", { name: "Create Pull Request…" }).click()
    const dialog = createPullRequestDialog(page)
    await runAndWaitForAnswer(page, "execute", () => dialog.getByTestId("create-pull-request-on-github").click())
    await expectClosed(dialog)
    await expectPushedToRemote(repo, [BRANCH])
    // the run waited until GitHub had the pushed branch, and wrote nothing to GitHub
    expect(await gitHubRequests(repo, "GET", "branches", "user-name", "virtual", BRANCH)).toHaveLength(1)
    expect(gitHubWrites(await repo.getGitHubLog())).toEqual([])
    expect(await getOpenedUrls(page)).toEqual([expect.stringMatching(new RegExp(`/compare/master\\.\\.\\.user-name/virtual/${BRANCH}\\?`))])
  })

  test("should keep the dialog, with the reason, when the push would drop commits of the remote branch", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    expectErrorLog(page, /^Cannot create pull request: The remote branch of JIRA-456 has 2 commits that JIRA-456 lacks/)
    const theirs = { remoteExists: true, unpushedCommits: [], myUnpushedCount: 0, commitsBehind: 2, fastForward: false, remoteTip: "theirs" }
    const repo = await setupUnpushedCreation(page, setupRepo, syncAndWaitForBranches, { remote: { [BRANCH]: theirs } })
    await slot(page).getByTestId("next-step").click()
    const dialog = createPullRequestDialog(page)
    await dialog.getByTestId("create-pull-request-submit").click()
    const error = page.locator("[data-slot=toast]", { hasText: "Cannot create pull request" })
    await expect(error).toContainText(`The remote branch of ${BRANCH} has 2 commits that ${BRANCH} lacks: push it from its row, which shows them`)
    await expect(dialog).toBeVisible()
    expect(await pushedBranches(repo)).toEqual([])
    expect(gitHubWrites(await repo.getGitHubLog())).toEqual([])
  })

  test("should start the Safe Push of a branch that needs no review with a click, and offer Create Pull Request… in its menu", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, NO_REVIEW_NEEDED, [])

    // S: the popover says that no review is needed
    const popover = await openSafePushWithKey(page, BRANCH)
    await expect(popover.getByTestId("safe-push-review")).toHaveText("No code-owner review needed.")
    await popover.getByRole("button", { name: "Cancel" }).click()
    await expectClosed(popover)
    expect((await repo.getPatronusLog()).starts).toEqual([])

    // the click has nothing to say: it starts at once, with the default checks; the toast cancels it
    await expect(slot(page)).toHaveAttribute("data-step", "safePush")
    await slotSafePush(page, BRANCH).click()
    await expectStartedToast(page)
    await expectClosed(safePushPopover(page))
    expect((await repo.getPatronusLog()).starts).toEqual([startRequest(BRANCH)])
    await runAndWaitForAnswer(page, "execute", () => page.locator("[data-slot=toast]", { hasText: "Safe Push started" }).getByRole("button", { name: "Cancel Safe Push" }).click())
    // the robot Patronus started
    expect((await repo.getPatronusLog()).cancels).toEqual(["started-1"])

    // the pull request is the menu's
    const menu = await openMenu(page)
    await menu.getByRole("menuitem", { name: "Create Pull Request…" }).click()
    await expect(createPullRequestDialog(page)).toBeVisible()
  })

  test("should ask the code owner nobody asked yet from Request Review…, then wait for him from the click on", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // the bot approved, nobody of IJPL Code Platform is asked
    const unasked = pullRequest(BRANCH, 1078, { reviewers: [reviewer("junie-jetbrains", "approved")] })
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, UNASKED_CODE_OWNER, [unasked])
    await expect(slot(page)).toHaveAttribute("data-step", "requestReview")
    const step = slot(page).getByTestId("next-step")
    await expect(step).toHaveText("Request Review…")
    await step.hover()
    await expect(page.getByTestId("next-step-hover")).toHaveText(
      "Waits for the approval of IJPL Code Platform: nobody of it is requested on #1078. Ask Ilya Korennoy to review #1078",
    )

    await step.click()
    const popover = page.getByTestId("request-review-popover")
    await expect(popover).toContainText("Request a review on #1078")
    await expect(popover.getByTestId("request-review-candidate-ikorennoy")).toBeChecked()
    // GitHub lists the request from now on
    await repo.setPullRequests(gitHubOf({ ...unasked, reviewers: [...unasked.reviewers, reviewer("ikorennoy", "requested")] }))
    const node = getLandingNode(findBranchRow(page, BRANCH))
    await expect(node).toHaveAttribute("data-kind", "yourStep")
    // GitHub asks the reviewer, and Patronus answers again, only when the test lets them: the wait shows before
    await repo.holdRemoteAnswers({ hold: ["requestReviewers", "readiness"] })
    await popover.getByTestId("request-review-submit").click()
    // the request is the move made: the branch waits for the reviewer from the click on
    await expect(node).toHaveAttribute("data-kind", "waiting")
    await runAndWaitForAnswer(page, "execute", () => repo.holdRemoteAnswers({ release: ["requestReviewers"] }))
    await expect(page.locator("[data-slot=toast]", { hasText: "Requested a review from Ilya Korennoy on #1078" })).toBeVisible()
    expect(await gitHubRequests(repo, "POST", "pulls", 1078, "requested_reviewers")).toEqual([{ reviewers: ["ikorennoy"] }])
    await expectClosed(popover)
    // the pull request asks him now: the wait, while Patronus is still to answer again
    await expect(slot(page)).toHaveAttribute("data-step", "awaiting")
    await expect(node).toHaveAttribute("data-kind", "waiting")
    await repo.holdRemoteAnswers({ release: ["readiness"] })
    await expect(slot(page)).toHaveAttribute("data-step", "awaiting")
  })

  test("should push the commits the remote lacks as the first step of Request Review…", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const unasked = pullRequest(BRANCH, 1078, { reviewers: [reviewer("junie-jetbrains", "approved")] })
    // a commit the remote lacks: the reviewers would see the old commits without the push
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, UNASKED_CODE_OWNER, [unasked], availableRobots(), { unpushed: true })
    await pushedBefore(page, repo, [BRANCH], { lacking: 1 })
    await expect(slot(page)).toHaveAttribute("data-step", "requestReview")
    const step = slot(page).getByTestId("next-step")
    await expect(step).toBeEnabled()
    await step.click()
    const popover = page.getByTestId("request-review-popover")
    // the answer of the request comes after its push: seconds under load
    await runAndWaitForAnswer(page, "execute", () => popover.getByTestId("request-review-submit").click())
    await expect(page.locator("[data-slot=toast]", { hasText: "Requested a review from Ilya Korennoy on #1078" })).toBeVisible()
    await expectPushedToRemote(repo, [BRANCH])
    expect(await gitHubRequests(repo, "POST", "pulls", 1078, "requested_reviewers")).toEqual([{ reviewers: ["ikorennoy"] }])
    // one action, one toast
    await expect(pushedToast(page, BRANCH)).toHaveCount(0)
  })

  test("should open Request Review… from the notice of S while nobody of a group is asked", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setup(page, setupRepo, syncAndWaitForBranches, UNASKED_CODE_OWNER, [pullRequest(BRANCH, 1078)])
    await expect(slot(page)).toHaveAttribute("data-step", "requestReview")
    await findBranchRow(page, BRANCH).focus()
    await page.keyboard.press("s")
    const notice = page.locator("[data-slot=toast]", { hasText: `Safe Push of ${BRANCH} waits for a review request` })
    await expect(notice).toContainText("nobody is requested on #1078")
    // the notice runs the step the slot offers
    await notice.getByRole("button", { name: "Request Review…" }).click()
    await expect(page.getByTestId("request-review-popover")).toContainText("Request a review on #1078")
  })

  test("should open Request Review… from the branch menu, at the row's next step", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setup(page, setupRepo, syncAndWaitForBranches, AWAITING_CODE_OWNER, [AWAITED])
    await expect(slot(page)).toHaveAttribute("data-step", "awaiting")
    const menu = await openMenu(page)
    await menu.getByRole("menuitem", { name: "Request Review…" }).click()
    const popover = page.getByTestId("request-review-popover")
    await expect(popover).toContainText("Request a review on #1078")
    // asked already: the code owner is no candidate, the search finds others
    await expect(popover.getByTestId("request-review-candidates")).toHaveCount(0)
    await page.keyboard.press("Escape")
    await expectClosed(popover)
  })

  test("should retarget a pull request while a review is requested in it: both reach GitHub, neither refuses the other", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // #1078 goes into a virtual branch and nobody of the code owners is asked: a retarget and a review request
    const unasked = pullRequest(BRANCH, 1078, { reviewers: [reviewer("junie-jetbrains", "approved")], baseRefName: "user-name/virtual/feature-auth" })
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, UNASKED_CODE_OWNER, [unasked])
    const menu = await openMenu(page)
    await menu.getByRole("menuitem", { name: "Request Review…" }).click()
    const popover = page.getByTestId("request-review-popover")
    // the approvals into a virtual branch don't count: no code owner to offer, the search finds whom to ask
    await popover.getByTestId("request-review-reviewer-search").fill("ikor")
    await page.getByRole("option", { name: /ikorennoy/ }).click()
    // GitHub answers the request only when the test lets it
    await repo.holdRemoteAnswers({ hold: ["requestReviewers"] })
    await popover.getByTestId("request-review-submit").click()
    await repo.arrival("requestReviewers")

    // the retarget writes the base of the pull request, the request its reviewers: it runs while the request waits
    await page.keyboard.press("Escape")
    const retarget = slot(page).getByRole("button", { name: "Retarget #1078" })
    await expect(retarget).toBeEnabled()
    // its answer comes while the request still waits at GitHub: the next answer of an operation is the retarget's
    await runAndWaitForAnswer(page, "execute", () => retarget.click())
    expect((await repo.getGitHubLog()).requests.filter(it => it.method === "PATCH").map(it => [it.path, it.body])).toEqual([[repoPath("pulls", 1078), { base: "master" }]])
    await expect(page.locator("[data-slot=toast]", { hasText: "Retargeted #1078 to master" })).toBeVisible()
    await expect(page.locator("[data-slot=toast]", { hasText: "Cannot retarget" })).toHaveCount(0)

    await runAndWaitForAnswer(page, "execute", () => repo.holdRemoteAnswers({ release: ["requestReviewers"] }))
    await expect(page.locator("[data-slot=toast]", { hasText: "Requested a review from Ilya Korennoy on #1078" })).toBeVisible()
    expect(await gitHubRequests(repo, "POST", "pulls", 1078, "requested_reviewers")).toEqual([{ reviewers: ["ikorennoy"] }])
  })

  test("should retarget a pull request into the branch of a parent that landed, whose approvals don't count", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // the base is the branch of a parent that is no branch of the table any more
    const repo = await setupRetarget(page, setupRepo, syncAndWaitForBranches, "user-name/virtual/landed-parent")
    await runAndWaitForAnswer(page, "execute", () => slot(page).getByRole("button", { name: "Retarget #7" }).click())
    await expectRetargeted(page, repo)
  })

  test("should retarget a pull request into a virtual branch first when its Safe Push starts, then start from it", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRetarget(page, setupRepo, syncAndWaitForBranches, "user-name/virtual/landed-parent")
    // the start retargets it itself (D11): S says so in the popover, the menu offers the start
    const popover = await openSafePushWithKey(page, BRANCH)
    await expect(popover.getByTestId("safe-push-retarget")).toHaveText(
      `Retargets #7 of ${BRANCH} from user-name/virtual/landed-parent to master first: every pull request of a virtual branch goes into master.`,
    )
    await expect(popover.getByTestId("safe-push-from-pull-request")).toHaveText("Comments /patronus merge on #7: Patronus reports there and closes it once merged.")
    await page.keyboard.press("Escape")
    await expectClosed(popover)
    const menu = await openMenu(page)
    await menu.getByRole("menuitem", SAFE_PUSH_ITEM).click()
    // the retarget first, then the comment on the pull request it moved into master, once the start ran its checks:
    // seconds under load (its answer waits for Patronus to report the robot of the comment, which the fake never starts)
    await expect
      .poll(async () => gitHubWrites(await repo.getGitHubLog()), { timeout: 0 })
      .toEqual([
        ["PATCH", repoPath("pulls", 7), { base: "master" }],
        ["POST", repoPath("issues", 7, "comments"), { body: "/patronus merge --keep-source-branch" }],
      ])
  })

  test("should retarget a pull request into the virtual branch of a branch in the table, as a parent's, whose approvals don't count", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // the base is the branch of another branch of the table: every pull request of a virtual branch goes into master
    const repo = await setupRetarget(page, setupRepo, syncAndWaitForBranches, "user-name/virtual/feature-auth")
    await slot(page).getByRole("button", { name: "Retarget #7" }).hover()
    await expect(page.getByTestId("next-step-hover")).toContainText("Approvals in #7 don't count: its base is user-name/virtual/feature-auth, a virtual branch.")
    // the menu offers the same retarget
    const menu = await openMenu(page)
    await runAndWaitForAnswer(page, "execute", () => menu.getByRole("menuitem", { name: "Retarget #7 to master" }).click())
    await expectRetargeted(page, repo)
  })

  test("should retarget the pull request of a stacked branch into its parent's branch from its slot, whose approvals don't count", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // an older Branch Deck opened #8 of oauth into the branch of login, its parent: every pull request goes into master
    const own = pullRequest("oauth", 8, { baseRefName: "user-name/virtual/login" })
    const repo = await setupRepo("stacked_branches", { patronus: { ...availableRobots(), githubRepository: "acme/monorepo" }, pullRequests: availablePullRequests(own) })
    await repo.setReviewAnswers({ answers: { oauth: NO_REVIEW_NEEDED } })
    await syncAndWaitForBranches()

    const oauthSlot = findBranchRow(page, "oauth").getByTestId("next-step-slot")
    await expect(oauthSlot).toHaveAttribute("data-step", "retarget")
    await runAndWaitForAnswer(page, "execute", () => oauthSlot.getByRole("button", { name: "Retarget #8" }).click())
    await expectRetargeted(page, repo, 8, oauthSlot)
  })

  test("should open a pull request into another base that may be meant, and keep its retarget in the menu", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setup(page, setupRepo, syncAndWaitForBranches, NO_REVIEW_NEEDED, [pullRequest(BRANCH, 7, { baseRefName: "release-252" })])
    await expect(slot(page)).toHaveAttribute("data-step", "otherBase")
    await expect(slot(page).getByTestId("next-step")).toHaveCount(0)
    const wait = getRowWait(findBranchRow(page, BRANCH))
    await expect(wait).toHaveText("Into release-252")
    await expect(wait).toHaveAttribute("data-tone", "quiet")
    await wait.hover()
    await expect(page.getByTestId("step-wait-hover")).toHaveText("Approvals in #7 don't count: its base is release-252. Open Pull Request #7O")
    // its words, not a copy of the tooltip: the key as every description says one
    await expect(wait).toHaveAccessibleDescription("Approvals in #7 don't count: its base is release-252. Open Pull Request #7 · Shortcut: O")
    await wait.click()
    expect(await getOpenedUrls(page)).toEqual([pullRequest(BRANCH, 7).url])
    const menu = await openMenu(page)
    await expect(menu.getByRole("menuitem", { name: "Retarget #7 to master" })).toBeEnabled()
    await expect(menu.getByRole("menuitem", SAFE_PUSH_ITEM)).toBeDisabled()
    await page.keyboard.press("Escape")
    // S says it in a short title
    await findBranchRow(page, BRANCH).focus()
    await page.keyboard.press("s")
    const toast = page.locator("[data-slot=toast]", { hasText: `Approvals in #7 of ${BRANCH} don't count` })
    await expect(toast).toContainText("Its base is release-252, not master")
    await expect(toast.getByRole("button", { name: "Open Pull Request" })).toBeVisible()
  })

  test("should offer nothing after a merge, and say so in the menu", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const merged = robot(BRANCH, "merged-robot", { status: "success", finishTime: 1704142800 })
    await setup(page, setupRepo, syncAndWaitForBranches, NO_REVIEW_NEEDED, [], availableRobots(merged))
    await expect(slot(page)).toHaveAttribute("data-step", "none")
    const menu = await expectSafePushItemsDisabled(page, "disabled")
    await menu.getByRole("menuitem", SAFE_PUSH_ITEM).hover()
    await expect(openTooltip(page, { name: "Merged" })).toHaveText("Merged by Patronus")
  })

  test("should tell the approval that arrives with a poll, with Safe Push of the branch first", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // the session polls the review requests: the poll asks for the user's pull requests too while a subject waits
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, AWAITING_CODE_OWNER, [AWAITED], availableRobots(), { reviewRequests: availableReviewRequests([]) })
    await expect(slot(page)).toHaveAttribute("data-step", "awaiting")

    const approved = pullRequest(BRANCH, 1078, { reviewers: [reviewer("junie-jetbrains", "approved"), reviewer("ikorennoy", "approved")] })
    await repo.setPullRequests(availablePullRequests(approved))
    await repo.setReviewAnswers({ answers: { [BRANCH]: APPROVED_BY_CODE_OWNER } })
    const toast = page.locator("[data-slot=toast]", { hasText: `Ilya Korennoy approved ${BRANCH}` })
    await moveClockUntil(repo, 300_000, () => toast.isVisible())
    await expect(toast).toBeVisible()
    await expect(toast).toContainText("#1078 · IJPL Code Platform")
    await expect(toast.getByRole("button", { name: "Open Pull Request" })).toBeVisible()
    // the row has the step already
    await expect(slot(page)).toHaveAttribute("data-step", "safePush")

    // the toast's Safe Push has nothing to say: it starts at once, a comment on the pull request
    await toast.getByRole("button", { name: "Safe Push", exact: true }).click()
    await expectStartedFromPullRequest(page, repo)
    await expectClosed(safePushPopover(page))
    // Activity keeps it
    const activity = await openActivityWindow(page)
    await expect(activity.getByTestId("activity-list")).toContainText(`Ilya Korennoy approved ${BRANCH}`)
  })

  test("should turn the toast of the approval into the start of the branch, in place, when the row starts it", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, AWAITING_CODE_OWNER, [AWAITED], availableRobots(), { reviewRequests: availableReviewRequests([]) })
    const approved = pullRequest(BRANCH, 1078, { reviewers: [reviewer("ikorennoy", "approved")] })
    await repo.setPullRequests(availablePullRequests(approved))
    await repo.setReviewAnswers({ answers: { [BRANCH]: APPROVED_BY_CODE_OWNER } })
    const approval = page.locator("[data-slot=toast]", { hasText: `Ilya Korennoy approved ${BRANCH}` })
    await moveClockUntil(repo, 300_000, () => approval.isVisible())
    const toast = await holdToast(approval)
    await expect(toast.getByRole("button", { name: "Safe Push", exact: true })).toBeVisible()

    // the row's Safe Push, not the toast's: the start is the next state of the approvals of the branch
    await expect(slot(page)).toHaveAttribute("data-step", "safePush")
    await slotSafePush(page, BRANCH).click()
    await expectStartedFromPullRequest(page, repo)
    await expect(toast.locator("[data-slot=toast-title]")).toHaveText("Safe Push started")
    await expect(toast.getByRole("button", { name: "Safe Push", exact: true })).toHaveCount(0)
    await expect(page.locator("[data-slot=toast]")).toHaveCount(1)
  })

  test("should offer only the push when it dismisses the approvals Patronus counts", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // JIRA-456 has a commit the remote lacks; the code owner approved #1078, and the rules dismiss stale reviews
    const approved = pullRequest(BRANCH, 1078, { reviewers: [reviewer("ikorennoy", "approved")] })
    const repo = await setupApprovalsDismissedByPush(setupRepo, syncAndWaitForBranches, BRANCH, approved)
    await pushedBefore(page, repo, [BRANCH], { lacking: 1 })
    const reason = "The push dismisses the approvals of #1078: push first, then ask for the review again"

    // S: the popover says why it can't start, and offers the push alone
    const popover = await openSafePushWithKey(page, BRANCH)
    await expect(popover.getByTestId("safe-push-status")).toHaveAttribute("data-kind", "refuse")
    await expect(popover.getByTestId("safe-push-status")).toHaveText(reason)
    await expect(popover.getByTestId("safe-push-dismisses")).toHaveText(
      "The push dismisses the approvals of #1078: the rules of the repository dismiss stale reviews when new commits are pushed.",
    )
    await expect(popoverStart(page)).toBeDisabled()
    await runAndWaitForAnswer(page, "execute", () => popover.getByTestId("safe-push-push-only").click())
    await expectPushedToRemote(repo, [BRANCH])
    await page.keyboard.press("Escape")
    await expectClosed(popover)

    // the remote lacks the commit again: the other surface can push too
    await pushedBefore(page, repo, [BRANCH], { lacking: 1 })

    // a click says it in a toast, whose action is the push alone
    await slotSafePush(page, BRANCH).click()
    const toast = page.locator("[data-slot=toast]", { hasText: `Safe Push of ${BRANCH} can't start` })
    await expect(toast).toHaveAttribute("data-type", "info")
    await expect(toast).toContainText(reason)
    await expectClosed(safePushPopover(page))
    await runAndWaitForAnswer(page, "execute", () => toast.getByRole("button", { name: "Push Branch", exact: true }).click())
    await expectPushedToRemote(repo, [BRANCH])
  })

  test("should ask Patronus again from Check Approvals Again, after the pull request from GitHub", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, AWAITING_CODE_OWNER, [AWAITED])
    await expect(slot(page)).toHaveAttribute("data-step", "awaiting")
    await repo.setReviewAnswers({ answers: { [BRANCH]: APPROVED_BY_CODE_OWNER } })
    const menu = await openMenu(page)
    await openSubmenu(page, "Patronus")
    await menu.getByRole("menuitem", { name: "Check Approvals Again" }).click()
    await expect(slot(page)).toHaveAttribute("data-step", "safePush")
    expect((await repo.getReviewReadinessCalls()).at(-1)).toEqual({ branches: [BRANCH], recheck: true })
  })

  test.describe("Safe Push without review", () => {
    const LSC = {
      id: "lsc",
      name: "Large Scale Change",
      description: "ALWAYS(!) READ FIRST: https://jb.gg/ulc. Disables mandatory review.",
      allowedPushModes: [],
      skipsReview: null,
    }
    const EMERGENCY: PatronusProfile[] = [{ id: "emergency", name: "Emergency", description: "For EMERGENCY USE ONLY, skips ALL checks", allowedPushModes: [], skipsReview: true }]
    /**
     * The merge profiles Patronus offers on master (`patronusProfiles`). Whether a regular one skips the review only the
     * options of the branch's last robot say (none here); a profile they say checks it is left out (`getBypassProfiles`)
     */
    const PROFILES = { profiles: [LSC], emergencyProfiles: EMERGENCY }

    /** Row 7 for JIRA-456 (the code owner must approve in a pull request it doesn't have), with `PROFILES`; the repository */
    async function setupRow7(page: Page, setupRepo: Parameters<typeof setup>[1], syncAndWaitForBranches: () => Promise<unknown>): Promise<TestRepositoryBuilder> {
      const repo = await setup(page, setupRepo, syncAndWaitForBranches, AWAITING_CODE_OWNER, [], availableRobots(), { patronusProfiles: PROFILES })
      return repo
    }

    /** The toast of the started Safe Push, after Patronus got one start of JIRA-456 with the merge profile `profileId` */
    async function expectStartedWith(page: Page, repo: TestRepositoryBuilder, profileId: string) {
      await expectStartedToast(page)
      expect((await repo.getPatronusLog()).starts).toEqual([startRequest(BRANCH, { mergeProfileId: profileId })])
    }

    /** The dialog of the pull request from the slot of row 7, and its Safe Push Without Review… */
    async function openWithoutReview(page: Page) {
      await expect(slot(page)).toHaveAttribute("data-step", "createPullRequest")
      await slot(page).getByTestId("next-step").click()
      const dialog = createPullRequestDialog(page)
      return { dialog, withoutReview: dialog.getByRole("button", { name: "Safe Push Without Review…" }) }
    }

    // the step of the row stays "Create Pull Request…" while the start runs: the slot shows the start, not the step
    test("should show the steps of a start without review in the slot of its row, with its Cancel, which leaves the push and starts no robot", async ({
      page,
      setupRepo,
      syncAndWaitForBranches,
    }) => {
      // unpushed: the start pushes the branch first
      const repo = await setup(page, setupRepo, syncAndWaitForBranches, AWAITING_CODE_OWNER, [], availableRobots(), { patronusProfiles: PROFILES, unpushed: true })
      const { dialog, withoutReview } = await openWithoutReview(page)
      await withoutReview.click()
      await expectClosed(dialog)
      const popover = await expectPopoverWithoutReview(page, "IJPL Code Platform")
      await chooseProfile(page, "Large Scale Change")
      const pushes = await holdRemotePushes(repo)
      await popoverStart(page).click()
      await expectClosed(popover)

      // the push sends: its progress in the slot of the row, its Cancel beside it
      await pushes.arrived()
      const start = slotSafePush(page, BRANCH)
      await expect(start).toHaveAttribute("aria-busy", "true")
      const cancel = slot(page).getByRole("button", { name: "Cancel", exact: true })
      await cancel.hover()
      await expect(openTooltip(page, { name: "Cancel the Safe Push" })).toHaveText("Cancel the Safe Push of JIRA-456: the push goes to its end, no robot starts")
      await cancel.click()
      await runAndWaitForAnswer(page, "execute", () => pushes.release())
      await expect(page.locator("[data-slot=toast]", { hasText: "Canceled the Safe Push of JIRA-456 before its robot started" })).toContainText("The push stays")
      expect((await repo.getPatronusLog()).starts).toEqual([])
      await expectPushedToRemote(repo, [BRANCH])
      // the start is over: the step of the row again
      await expect(cancel).toHaveCount(0)
      await expect(slot(page).getByTestId("next-step")).toHaveText("Create Pull Request…")
    })

    test("should start from the pull request dialog with the profile the user chooses", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupRow7(page, setupRepo, syncAndWaitForBranches)

      const { dialog, withoutReview } = await openWithoutReview(page)
      await withoutReview.hover()
      await expect(openTooltip(page, { name: "Starts the Safe Push" })).toHaveText(
        "Starts the Safe Push with a merge profile that skips the code-owner review, such as Large Scale Change",
      )
      await withoutReview.click()
      await expectClosed(dialog)

      // the popover at the row's slot, without review: no profile is chosen for the user
      const popover = await expectPopoverWithoutReview(page, "IJPL Code Platform")
      const start = popoverStart(page)
      await expect(start).toHaveText("Safe Push Without Review")
      await expect(start).toBeDisabled()
      await start.click({ force: true })
      expect((await repo.getPatronusLog()).starts).toEqual([])

      // the profiles that may skip the review, the emergency one apart; no default checks
      await popover.getByTestId("safe-push-profile").click()
      await expect(page.getByRole("option")).toHaveText(["Large Scale Change", "Emergency"])
      await page.getByRole("option", { name: "Large Scale Change" }).click()
      await expect(popover.getByTestId("safe-push-profile-description")).toHaveText(LSC.description)
      await expect(popover.getByTestId("safe-push-profile-note")).toHaveText(
        "Patronus tells only when the robot starts whether Large Scale Change skips the code-owner review: if it doesn't, the Safe Push fails at once.",
      )
      await expect(popover).toHaveAttribute("data-decision", "confirm")
      await start.click()
      await expectClosed(popover)
      await expectStartedWith(page, repo, "lsc")
    })

    test("should keep the pull request dialog's footer in one line inside the dialog", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await setupRow7(page, setupRepo, syncAndWaitForBranches)
      const { dialog, withoutReview } = await openWithoutReview(page)
      const onGitHub = dialog.getByTestId("create-pull-request-on-github")
      const submit = dialog.getByTestId("create-pull-request-submit")
      const title = dialog.getByTestId("create-pull-request-title")
      for (const element of [withoutReview, onGitHub, submit, title]) {
        await expect(element).toBeVisible()
      }
      // the code owner Patronus names comes as a chip of the reviewers, seconds under load, and the body grows by its
      // line: the footer moved down between two reads of it once. Measure with it there, the zoom of the open settled
      await expect(dialog.getByTestId("create-pull-request-reviewers").locator("[data-slot=combobox-chip]")).toHaveText(["ikorennoy"], { timeout: 0 })
      await waitForTransitionsSettled(page)

      const box = async (element: Locator) => {
        const result = await element.boundingBox()
        expect(result).not.toBeNull()
        return result!
      }
      const expectInside = async () => {
        const frame = await box(dialog)
        for (const element of [withoutReview, onGitHub, submit, title]) {
          const inner = await box(element)
          expect(inner.x).toBeGreaterThanOrEqual(frame.x)
          expect(inner.x + inner.width).toBeLessThanOrEqual(frame.x + frame.width)
        }
        return frame
      }
      const center = (it: { y: number; height: number }) => it.y + it.height / 2

      // 1280 wide: the dialog is a form, its footer one line
      expect((await expectInside()).width).toBeCloseTo(48 * 16, 0)
      const line = center(await box(withoutReview))
      expect(Math.abs(center(await box(onGitHub)) - line)).toBeLessThanOrEqual(1)
      expect(Math.abs(center(await box(submit)) - line)).toBeLessThanOrEqual(1)

      // the review window at 150%: the dialog keeps its margin, the actions wrap below the button that can't
      await page.setViewportSize({ width: 640, height: 720 })
      await expect.poll(async () => (await box(dialog)).width).toBeLessThanOrEqual(640 - 2 * 16)
      const frame = await expectInside()
      expect(frame.x).toBeGreaterThanOrEqual(16)
      expect(frame.x + frame.width).toBeLessThanOrEqual(640 - 16)
      const button = await box(withoutReview)
      expect((await box(submit)).y).toBeGreaterThanOrEqual(button.y + button.height)
    })

    /**
     * "Safe Push Without Review…" of Patronus › in the menu of row 7, below "Safe Push With Profile…", which stays and
     * says why it can't start
     */
    async function openWithoutReviewFromMenu(page: Page) {
      await expect(slot(page)).toHaveAttribute("data-step", "createPullRequest")
      const menu = await openMenu(page)
      await openSubmenu(page, "Patronus")
      const withProfile = menu.getByRole("menuitem", { name: "Safe Push With Profile…" })
      await expect(withProfile).toBeDisabled()
      await withProfile.hover()
      await expect(openTooltip(page, { name: "Code owners" })).toHaveText("Code owners must approve in a pull request: IJPL Code Platform")
      await menu.getByRole("menuitem", { name: "Safe Push Without Review…" }).click()
    }

    test("should say that an emergency profile skips all checks, and start with it", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupRow7(page, setupRepo, syncAndWaitForBranches)
      await (await openWithoutReview(page)).withoutReview.click()
      await expectEmergencyStart(page, repo)
    })

    test("should start with the emergency profile from Safe Push Without Review… of Patronus › in the menu", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupRow7(page, setupRepo, syncAndWaitForBranches)
      await openWithoutReviewFromMenu(page)
      await expectEmergencyStart(page, repo)
    })

    /** The popover of the Safe Push without review: Emergency chosen, its warning, and the start with it by Enter */
    async function expectEmergencyStart(page: Page, repo: TestRepositoryBuilder) {
      const popover = await expectPopoverWithoutReview(page, "IJPL Code Platform")
      await chooseProfile(page, "Emergency")
      const note = popover.getByTestId("safe-push-profile-note")
      await expect(note).toHaveAttribute("data-kind", "emergency")
      await expect(note).toHaveText("Emergency skips all checks of the Safe Push, not only the code-owner review: Patronus pushes into the target without testing it.")
      // the start takes Enter once it can run
      await expect(popoverStart(page)).toBeEnabled()
      await popoverStart(page).focus()
      await page.keyboard.press("Enter")
      await expectStartedWith(page, repo, "emergency")
    }

    test("should start with the profile of the last robot when its options said it skips the review", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      // a Large Scale Change that failed on its tests: the approvals still missing don't hold its profile back
      const failed = robot(BRANCH, "lsc-robot", { status: "failure", finishTime: 1704142800, profile: { id: "lsc", name: "Large Scale Change", skipsReview: true } })
      const repo = await setup(page, setupRepo, syncAndWaitForBranches, AWAITING_CODE_OWNER, [], availableRobots(failed), {
        patronusProfiles: PROFILES,
      })
      // the menu is built when it opens: Patronus has answered with the failed robot first
      await expect(findBranchRow(page, BRANCH).getByTestId("patronus-chip")).toBeVisible()

      // a profile other than the default checks: the menu's Safe Push opens the popover first
      const menu = await openMenu(page)
      await menu.getByRole("menuitem", SAFE_PUSH_ITEM).click()
      const popover = safePushPopover(page)
      await expect(popover).toHaveAttribute("data-decision", "confirm")
      await expect(popover.getByTestId("safe-push-profile")).toContainText("Large Scale Change")
      await expect(popover.getByTestId("safe-push-profile-source")).toHaveText(`The profile of the last Safe Push of ${BRANCH}.`)
      await expect(popover.getByTestId("safe-push-review")).toHaveText("Starts without the approvals of IJPL Code Platform: Large Scale Change skips the code-owner review.")
      await popoverStart(page).click()
      await expectClosed(popover)
      await expectStartedWith(page, repo, "lsc")
    })

    test("should not offer it in the dialog of a branch whose Safe Push needs no pull request", async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await setup(page, setupRepo, syncAndWaitForBranches, NO_REVIEW_NEEDED, [])
      const menu = await openMenu(page)
      await menu.getByRole("menuitem", { name: "Create Pull Request…" }).click()
      const dialog = createPullRequestDialog(page)
      await expect(dialog.getByTestId("create-pull-request-submit")).toBeVisible()
      await expect(dialog.getByRole("button", { name: "Safe Push Without Review…" })).toHaveCount(0)
    })
  })
})
