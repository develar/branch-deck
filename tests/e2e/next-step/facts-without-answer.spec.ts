// @spec openspec/specs/branch/next-step/spec.md
// @spec openspec/specs/branch/pull-requests/spec.md
import type { Locator, Page } from "@playwright/test"
import type { PatronusReviewRequirement, PullRequest } from "../../../src/lib/bindings"
import { test, expect } from "../fixtures/test-fixtures"
import { findBranchRow, getLandingNode } from "../helpers/branch-helpers"
import { clearClipboard, readClipboard } from "../helpers/clipboard-helpers"
import { APPROVED_BY_CODE_OWNER, AWAITING_CODE_OWNER, availableRobots, failedFastTests, robot, unavailableRobots } from "../helpers/patronus-helpers"
import { availablePullRequests, createPullRequestDialog, gitHubRequests, pullRequest, reviewer, unavailablePullRequests } from "../helpers/pull-request-helpers"
import { hoverStatusChip, landingRow, openLandingOverview } from "../helpers/review-status-helpers"
import {
  expectSafePushWaitingOnS,
  expectStatusAboveOneRowOfButtons,
  openSafePushWithKey,
  popoverDryRun,
  popoverStart,
  safePushPopover,
  slotSafePush,
} from "../helpers/safe-push-helpers"
import { openSubmenu } from "../helpers/selection-helpers"
import { oneCommitUnpushedRemote, pushedRemote, runAndWaitForAnswer } from "../helpers/sync-helpers"
import type { HeldAnswer, TestRepositoryBuilder } from "../helpers/test-repository"
import { expectClosed, openTooltip, waitForStepFacts } from "../helpers/wait-helpers"

const BRANCH = "JIRA-456"

/** #1078 of JIRA-456, approved by the code owner Patronus counts */
const APPROVED = pullRequest(BRANCH, 1078, { reviewers: [reviewer("ikorennoy", "approved")] })

/** "Safe Push" (its key S in the name), not "Safe Push With Profile…" nor "Safe Push Without Review…" */
const SAFE_PUSH_ITEM = { name: /^Safe Push( S)?$/ }

/**
 * issue_links mirrored to `acme/monorepo`, JIRA-456 pushed (the remote status of its syncs), with these pull requests,
 * Patronus answering the review pre-check of JIRA-456 with `answer`; the answers `held` are held at the fakes from
 * before the first sync, so the rows come before them
 */
async function setupHeld(
  setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
  answer: PatronusReviewRequirement,
  pullRequests: PullRequest[],
  held: HeldAnswer[],
): Promise<TestRepositoryBuilder> {
  const repo = await setupRepo("issue_links", {
    patronus: { ...availableRobots(), githubRepository: "acme/monorepo" },
    pullRequests: { ...availablePullRequests(...pullRequests), users: [{ login: "ikorennoy", name: "Ilya Korennoy" }] },
    syncOverrides: pushedRemote(BRANCH),
  })
  await repo.setReviewAnswers({ answers: { [BRANCH]: answer } })
  await repo.holdRemoteAnswers({ hold: held })
  return repo
}

/** Patronus fails from now on, asked again from the landing overview, which says it */
async function failPatronusRefresh(page: Page, repo: TestRepositoryBuilder): Promise<void> {
  await repo.setPatronus(unavailableRobots({ status: "error", message: "Patronus is down" }))
  const overview = await openLandingOverview(page)
  await overview.getByTestId("patronus-refresh").click()
  await expect(overview.getByTestId("patronus-status-line")).toContainText("Patronus: ")
  await page.keyboard.press("Escape")
  await expectClosed(overview)
}

/**
 * ABC-123 whose Safe Push the CI failed, not the approvals; why it failed held at the fake of Patronus: its slot, its step
 * and the menu items that wait for why
 */
async function setupFailedRobot(page: Page, setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>, syncAndWaitForBranches: () => Promise<unknown>) {
  const failed = "ABC-123"
  const repo = await setupRepo("issue_links", { patronus: availableRobots(robot(failed, "failed-robot", { status: "failure", finishTime: 1704142800 })) })
  await repo.setPatronusDetails({ ...failedFastTests("failed-robot"), problems: { "failed-robot": [] } })
  await repo.holdRemoteAnswers({ hold: ["robotProblems"] })
  await syncAndWaitForBranches()
  const failedSlot = findBranchRow(page, failed).getByTestId("next-step-slot")
  return { repo, failed, failedSlot, step: failedSlot.getByTestId("next-step"), unknownFailure: [{ name: "Restart Safe Push" }, { name: "Copy Prompt for Agent" }] }
}

function slot(page: Page) {
  return findBranchRow(page, BRANCH).getByTestId("next-step-slot")
}

/** The page asked for `answer`, which the fake holds: the page shows what it shows before it */
async function expectHeld(repo: TestRepositoryBuilder, answer: HeldAnswer): Promise<void> {
  await repo.arrival(answer)
}

/** The step waits with "Checking…", disabled, `reason` on hover, the node of the row pending too */
async function expectChecking(page: Page, reason: string): Promise<void> {
  await expect(slot(page)).toHaveAttribute("data-step", "pending")
  const step = slot(page).getByTestId("next-step")
  await expect(step).toHaveText("Checking…")
  await expect(step).toBeDisabled()
  await expect(step).toHaveAttribute("aria-busy", "true")
  await step.hover()
  await expect(page.getByTestId("next-step-hover")).toHaveText(reason)
  await expect(getLandingNode(findBranchRow(page, BRANCH))).toHaveAttribute("data-kind", "waiting")
}

/** "⋯" of the row: Safe Push disabled with `reason`, which its hover says */
async function expectMenuSafePushDisabled(page: Page, reason: string | RegExp): Promise<void> {
  await expectMenuItemsDisabled(page, BRANCH, [SAFE_PUSH_ITEM], reason)
}

/** "⋯" of the row of `branch`: the `items` disabled with `reason`, which the hover of each says, each in a menu of its own */
async function expectMenuItemsDisabled(page: Page, branch: string, items: Array<{ name: string | RegExp }>, reason: string | RegExp): Promise<void> {
  for (const name of items) {
    await findBranchRow(page, branch).click({ button: "right" })
    const item = page.getByRole("menu").getByRole("menuitem", name)
    await expect(item).toBeDisabled()
    await item.hover()
    // the open one: the pointer crossed the item above on its way, whose tooltip closes
    await expect(openTooltip(page, { name: reason }).and(page.locator("[data-open]"))).toBeVisible()
    await page.keyboard.press("Escape")
    await expectClosed(page.getByRole("menu"))
  }
}

/**
 * The robot of `branch` in the landing overview and in the details of its chip: no restart and no prompt to take, the
 * details saying why (`reason`). The overview shows the branch waiting with its step while the problems are to come
 * (`checking`), its robot to fix with the restart and the prompt disabled once Patronus didn't give them
 */
async function expectRobotSurfacesWait(page: Page, branch: string, reason: string | RegExp, overviewShows: "checking" | "robot"): Promise<void> {
  const overview = await openLandingOverview(page)
  if (overviewShows === "checking") {
    await expect(landingRow(overview, branch).getByTestId("next-step")).toHaveText("Checking…")
    await expect(overview.getByRole("button", { name: `Restart Safe Push of ${branch}` })).toHaveCount(0)
  } else {
    const robotRow = overview.locator(`[data-testid="robots-row"][data-branch-name="${branch}"]`)
    await expect(robotRow.getByRole("button", { name: `Restart Safe Push of ${branch}` })).toBeDisabled()
    await expect(robotRow.getByRole("button", { name: `Copy Prompt for Agent of ${branch}` })).toBeDisabled()
  }
  await page.mouse.move(0, 0)
  await expectClosed(overview)
  const details = await hoverStatusChip(page, findBranchRow(page, branch).getByTestId("patronus-chip"), "patronus-popover")
  await expect(details.getByTestId("patronus-problems-unknown")).toHaveText(reason)
  await expect(details.getByRole("button", { name: "Restart Safe Push" })).toBeDisabled()
  await page.mouse.move(0, 0)
  await expectClosed(details)
}

/** Check Approvals Again of the row's "Patronus ›": GitHub is asked for the pull requests, then Patronus again */
async function checkApprovalsAgain(page: Page, branch = BRANCH): Promise<void> {
  await findBranchRow(page, branch).click({ button: "right" })
  await openSubmenu(page, "Patronus")
  await page.getByRole("menuitem", { name: "Check Approvals Again" }).click()
  await expectClosed(page.getByRole("menu"))
}

/** S on the row says why the step refuses the start, as an `info` notice: no popover, no start */
async function expectNoticeOnS(page: Page, title: string, description: string): Promise<void> {
  await findBranchRow(page, BRANCH).focus()
  await page.keyboard.press("s")
  const toast = page.locator("[data-slot=toast]", { hasText: title })
  await expect(toast).toHaveAttribute("data-type", "info")
  await expect(toast).toContainText(description)
  await expectClosed(safePushPopover(page))
}

test.describe("Next step before the answers", () => {
  test("should wait with Checking… for the pull requests and the approvals, the menu saying why and S opening the popover that waits, then start the Safe Push they allow", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupHeld(setupRepo, APPROVED_BY_CODE_OWNER, [APPROVED], ["pullRequests", "readiness"])
    await syncAndWaitForBranches()

    // GitHub hasn't listed the pull requests: no pull request is known, which is no "no pull request"
    await expectHeld(repo, "pullRequests")
    await expectChecking(page, "Waits for GitHub to list the pull requests")
    await expect(findBranchRow(page, BRANCH).getByTestId("pull-request-chip")).toHaveCount(0)
    await expectMenuSafePushDisabled(page, "Waits for GitHub to list the pull requests")
    // a Dry Run needs no pull request: it stays enabled
    await expectSafePushWaitingOnS(page, BRANCH, "Waits for GitHub to list the pull requests", "enabled")

    // GitHub answered: the pull request is there, Patronus is asked whether its approvals count
    await repo.holdRemoteAnswers({ release: ["pullRequests"] })
    await expect(findBranchRow(page, BRANCH).getByTestId("pull-request-chip")).toBeVisible()
    await expectHeld(repo, "readiness")
    await expectChecking(page, "Waits for Patronus to check the approvals")
    await expectMenuSafePushDisabled(page, "Waits for Patronus to check the approvals")

    // Patronus answered: the Safe Push it allows, S opens its popover, a click starts it from the pull request
    await repo.holdRemoteAnswers({ release: ["readiness"] })
    await expect(slot(page)).toHaveAttribute("data-step", "safePush")
    await expect(getLandingNode(findBranchRow(page, BRANCH))).toHaveAttribute("data-kind", "ready")
    const popover = await openSafePushWithKey(page, BRANCH)
    await expect(popover.getByTestId("safe-push-review")).toHaveText("Approved by Ilya Korennoy for IJPL Code Platform.")
    await page.keyboard.press("Escape")
    await expectClosed(popover)
    // no start before: the comment of the click is the first one
    expect(await gitHubRequests(repo, "POST", "issues", 1078, "comments")).toEqual([])
    await slotSafePush(page, BRANCH).click()
    await expect.poll(() => gitHubRequests(repo, "POST", "issues", 1078, "comments")).toEqual([{ body: "/patronus merge --keep-source-branch" }])
  })

  test(
    "should open the popover of S while the step waits for Patronus, focused and waiting in the words of the step, then focus its start once Patronus answers and start with Enter",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupHeld(setupRepo, APPROVED_BY_CODE_OWNER, [APPROVED], ["robots"])
      await syncAndWaitForBranches()
      await expectHeld(repo, "robots")
      await expectChecking(page, "Waits for the answer of Patronus")

      // S opens the popover, which takes the focus and waits as the step does; Enter starts nothing yet
      await findBranchRow(page, BRANCH).focus()
      await page.keyboard.press("s")
      const popover = safePushPopover(page)
      const status = popover.getByTestId("safe-push-status")
      await expect(status).toHaveText("Waits for the answer of Patronus")
      await expect(status).toHaveAttribute("data-kind", "wait")
      // once: the option of a review after landing, disabled with the same reason, doesn't repeat it
      await expect(popover.getByText("Waits for the answer of Patronus", { exact: true })).toHaveCount(1)
      // the status on its own line, the buttons in one row; Patronus runs a Dry Run too: it waits as well
      await expectStatusAboveOneRowOfButtons(page)
      await expect(popoverDryRun(page)).toBeDisabled()
      await expect(popoverStart(page)).toBeDisabled()
      await expect(popover).toBeFocused()
      await page.keyboard.press("Enter")

      // Patronus answered: the start is enabled in place and takes the focus, Enter starts it once
      await repo.holdRemoteAnswers({ release: ["robots"] })
      await expect(status).toHaveCount(0)
      await expect(popoverStart(page)).toBeEnabled()
      await expect(popoverStart(page)).toBeFocused()
      await expect(popoverDryRun(page)).toBeEnabled()
      expect(await gitHubRequests(repo, "POST", "issues", 1078, "comments")).toEqual([])
      await page.keyboard.press("Enter")
      await expect.poll(() => gitHubRequests(repo, "POST", "issues", 1078, "comments")).toEqual([{ body: "/patronus merge --keep-source-branch" }])
    },
  )

  test("should end the wait of the popover of S with why Patronus failed once its answer fails, as the step says it alone with its Refresh Patronus, never Checking…", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupHeld(setupRepo, APPROVED_BY_CODE_OWNER, [APPROVED], ["robots"])
    await syncAndWaitForBranches()
    await expectHeld(repo, "robots")
    await findBranchRow(page, BRANCH).focus()
    await page.keyboard.press("s")
    const status = safePushPopover(page).getByTestId("safe-push-status")
    await expect(status).toHaveText("Waits for the answer of Patronus")

    // Patronus fails: the popover refuses with its failure in place, the step offers its refresh
    await repo.holdRemoteAnswers({ fail: ["robots"], release: ["robots"] })
    await expect(slot(page).getByTestId("next-step")).toHaveText("Refresh Patronus")
    await expect(status).toHaveAttribute("data-kind", "refuse")
    await expect(status).toHaveText(/^Patronus: \S/)
    await expect(popoverStart(page)).toBeDisabled()
    await expect(popoverDryRun(page)).toBeDisabled()
    await expectStatusAboveOneRowOfButtons(page)
    // one thing said: no line of how the start would go ("the robot checks the approvals when it starts")
    const popover = safePushPopover(page)
    await expect(popover.getByTestId("safe-push-review")).toHaveCount(0)
    expect(await gitHubRequests(repo, "POST", "issues", 1078, "comments")).toEqual([])

    // its way out, Refresh Patronus beside the refusal as in the slot: Patronus answers now, and the popover follows
    await repo.holdRemoteAnswers({ release: ["robots"] })
    await popover.getByTestId("safe-push-step-help").click()
    await expect(status).toHaveCount(0)
    await expect(popoverStart(page)).toBeEnabled()
    await expect(popover.getByTestId("safe-push-review")).toHaveText("Approved by Ilya Korennoy for IJPL Code Platform.")
    await page.keyboard.press("Escape")
    await expectClosed(popover)
  })

  test("should never offer Create Pull Request… before GitHub lists the pull requests, say a failed listing, and keep the last listing through a failed refresh", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupHeld(setupRepo, AWAITING_CODE_OWNER, [], ["pullRequests"])
    // GitHub fails its first answer
    await repo.setPullRequests(unavailablePullRequests({ status: "error", message: "offline" }))
    await syncAndWaitForBranches()

    // the branch may have a pull request: neither the step nor the menu creates one
    await expectHeld(repo, "pullRequests")
    await expectChecking(page, "Waits for GitHub to list the pull requests")
    await findBranchRow(page, BRANCH).click({ button: "right" })
    const create = page.getByRole("menu").getByRole("menuitem", { name: "Create Pull Request…" })
    await expect(create).toBeDisabled()
    await create.hover()
    await expect(openTooltip(page, { name: "Waits for GitHub to list the pull requests" })).toBeVisible()
    await page.keyboard.press("Escape")

    // GitHub failed: the pull requests are unknown, the start counts no approval of one and says why
    await repo.holdRemoteAnswers({ release: ["pullRequests"] })
    await expect(slot(page)).toHaveAttribute("data-step", "safePush")
    await expect(slot(page).getByTestId("next-step")).toHaveCount(0)
    await slotSafePush(page, BRANCH).hover()
    await expect(openTooltip(page, { name: "Lands" })).toHaveText(
      `Lands ${BRANCH} into master once the checks pass · GitHub: offline: Patronus checks the approvals when the robot startsS`,
    )
    await expect(getLandingNode(findBranchRow(page, BRANCH))).toHaveAttribute("data-kind", "yourStep")

    // GitHub lists none now, Patronus needs the code owner: the pull request is the step
    await repo.setPullRequests(availablePullRequests())
    await checkApprovalsAgain(page)
    await expect(slot(page)).toHaveAttribute("data-step", "createPullRequest")
    await expect(slot(page).getByTestId("next-step")).toHaveText("Create Pull Request…")

    // a refresh GitHub fails keeps the last listing: the step stays, never a Safe Push the approvals refuse
    const rechecks = async () => (await repo.getReviewReadinessCalls()).filter(call => call.recheck).length
    const before = await rechecks()
    await repo.setPullRequests(unavailablePullRequests({ status: "error", message: "offline" }))
    await checkApprovalsAgain(page)
    // Patronus is asked again once the failed answer of GitHub is in
    await expect.poll(rechecks).toBeGreaterThan(before)
    await expect(slot(page)).toHaveAttribute("data-step", "createPullRequest")
    await expect(slot(page).getByTestId("next-step")).toBeEnabled()
  })

  test("should preselect the code owners in Create Pull Request… from the answer that comes after the dialog opened", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupHeld(setupRepo, AWAITING_CODE_OWNER, [], ["readiness"])
    await syncAndWaitForBranches()
    await expectHeld(repo, "readiness")
    await expectChecking(page, "Waits for Patronus to check the approvals")

    // GitHub listed no pull request: the dialog opens, its code owners still to come
    await findBranchRow(page, BRANCH).click({ button: "right" })
    await page.getByRole("menu").getByRole("menuitem", { name: "Create Pull Request…" }).click()
    const dialog = createPullRequestDialog(page)
    await expect(dialog).toContainText("Asking Patronus for the code owners…")
    await expect(dialog.getByTestId("create-pull-request-reviewers").locator("[data-slot=combobox-chip]")).toHaveCount(0)

    // Patronus names them: the code owner is chosen, as the dialog would have opened with him
    await repo.holdRemoteAnswers({ release: ["readiness"] })
    await expect(dialog.getByTestId("create-pull-request-reviewers").locator("[data-slot=combobox-chip]")).toHaveText(["ikorennoy"])
  })

  test("should say in Request Review… while Patronus names no code owners, when it fails to, and when the rules of the branch can't be read", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // a commit the remote lacks and a pull request someone approved: the request pushes into it, so the rules matter
    const repo = await setupRepo("issue_links", {
      patronus: { ...availableRobots(), githubRepository: "acme/monorepo" },
      pullRequests: availablePullRequests(pullRequest(BRANCH, 1078, { reviewers: [reviewer("junie-jetbrains", "approved")], baseRefName: "master" })),
      syncOverrides: oneCommitUnpushedRemote(BRANCH),
    })
    await repo.holdRemoteAnswers({ hold: ["readiness"], fail: ["branchRules"] })
    await syncAndWaitForBranches()
    await expectHeld(repo, "readiness")

    await findBranchRow(page, BRANCH).click({ button: "right" })
    await page.getByRole("menu").getByRole("menuitem", { name: "Request Review…" }).click()
    const popover = page.getByTestId("request-review-popover")
    await expect(popover).toContainText("Request a review on #1078")
    // asked, not answered: no code owner is known, which is no "none needed"
    const codeOwners = popover.getByTestId("request-review-code-owners-unknown")
    await expect(codeOwners).toHaveText("Asking Patronus which code owners must approve…")
    // the push may take the approval away: rules GitHub didn't give are said, never read as keeping it
    await expect(popover.getByTestId("request-review-rules-unknown")).toHaveText(
      "Cannot check whether the push of the new commits keeps the approvals of #1078: the fixture fails this read.",
    )

    // Patronus fails the check: the popover says so, the reviewers are the user's to choose
    await repo.holdRemoteAnswers({ fail: ["readiness"], release: ["readiness"] })
    await expect(codeOwners).toHaveText(/^Patronus didn't answer which code owners must approve \(.+\): ask the reviewers yourself\.$/)
    await expect(popover.getByTestId("request-review-candidates")).toHaveCount(0)
  })

  test("should offer the login instead of a Safe Push while the Safe Push CLI is not logged in, and a refresh while Patronus fails", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const login = "Run ./safePush.cmd once to log in to Patronus"
    const repo = await setupRepo("issue_links", { patronus: unavailableRobots({ status: "notLoggedIn" }) })
    await syncAndWaitForBranches()

    // no robot is known: the step is the login, its command copied from the slot (the tests run as Windows: PowerShell)
    const step = slot(page).getByTestId("next-step")
    await expect(slot(page)).toHaveAttribute("data-step", "pending")
    await expect(step).toHaveText("Copy Login Command")
    await step.hover()
    await expect(page.getByTestId("next-step-hover")).toHaveText(`${login}: the command goes to the clipboard, for a terminal`)
    await step.click()
    await expect.poll(() => readClipboard(page)).toMatch(/^cd .+; \.\\safePush\.cmd$/)
    await expectMenuSafePushDisabled(page, login)
    // S says why no Safe Push starts, the login from its toast
    await clearClipboard(page)
    await expectNoticeOnS(page, `Safe Push of ${BRANCH} can't start`, login)
    await page
      .locator("[data-slot=toast]", { hasText: `Safe Push of ${BRANCH} can't start` })
      .getByRole("button", { name: "Copy Login Command" })
      .click()
    await expect.poll(() => readClipboard(page)).toMatch(/safePush\.cmd$/)

    // logged in, Patronus fails (asked again from the landing overview): the step asks it again, and the answer decides
    // the Safe Push
    await failPatronusRefresh(page, repo)
    await expect(step).toHaveText("Refresh Patronus")
    // the failure of the fake (its 500) is the reason
    await expectMenuSafePushDisabled(page, /^Patronus: \S/)
    await repo.setPatronus({ ...availableRobots(), githubRepository: "acme/monorepo" })
    await step.click()
    await expect(slot(page)).toHaveAttribute("data-step", "safePush")
  })

  test("should leave the Safe Push without review to the user while GitHub is signed out, from the pull request dialog", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("issue_links", {
      patronus: { ...availableRobots(), githubRepository: "acme/monorepo" },
      pullRequests: unavailablePullRequests({ status: "signedOut" }),
      syncOverrides: pushedRemote(BRANCH),
    })
    await syncAndWaitForBranches()
    // no pull request is known and the approvals may be missing (row 7): the start without review stays possible
    await expect(slot(page)).toHaveAttribute("data-step", "safePush")
    await findBranchRow(page, BRANCH).click({ button: "right" })
    await page.getByRole("menu").getByRole("menuitem", { name: "Create Pull Request…" }).click()
    const dialog = createPullRequestDialog(page)
    await dialog.getByRole("button", { name: "Safe Push Without Review…" }).click()
    await expectClosed(dialog)
    await expect(safePushPopover(page)).toBeVisible()
    await expect(popoverStart(page)).toHaveText("Safe Push Without Review")
    await page.keyboard.press("Escape")
    await expectClosed(safePushPopover(page))

    // Patronus › offers it too, beside the start with a profile, which nothing holds back here
    await findBranchRow(page, BRANCH).click({ button: "right" })
    const menu = page.getByRole("menu")
    await openSubmenu(page, "Patronus")
    await expect(menu.getByRole("menuitem", { name: "Safe Push With Profile…" })).toBeEnabled()
    await expect(menu.getByRole("menuitem", { name: "Safe Push Without Review…" })).toBeEnabled()
  })

  test("should offer no start while Patronus gave no view of its robots, and stand on what it listed through a failed refresh", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupHeld(setupRepo, APPROVED_BY_CODE_OWNER, [APPROVED], [])
    await repo.holdRemoteAnswers({ fail: ["repositoryView"] })
    await syncAndWaitForBranches()

    // what the robots hold, land and need is unknown, which is no "none": the step asks Patronus again
    const step = slot(page).getByTestId("next-step")
    const noView = "Patronus didn't tell what its robots hold and land (the fixture fails this read)"
    await expect(step).toHaveText("Refresh Patronus")
    await step.hover()
    await expect(page.getByTestId("next-step-hover")).toHaveText(noView)
    await expectMenuSafePushDisabled(page, noView)
    await repo.holdRemoteAnswers({ release: ["repositoryView"] })
    await step.click()
    await expect(slot(page)).toHaveAttribute("data-step", "safePush")

    // a refresh that fails after the list leaves the steps on the robots it listed, as GitHub's last listing stays
    await failPatronusRefresh(page, repo)
    await expect(slot(page)).toHaveAttribute("data-step", "safePush")
    await expect(slotSafePush(page, BRANCH)).toBeEnabled()
  })

  test("should restart a failed Safe Push and copy its prompt only once Patronus tells why it failed", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const { repo, failed, failedSlot, step, unknownFailure } = await setupFailedRobot(page, setupRepo, syncAndWaitForBranches)

    // why it failed is still to come: no restart, no prompt as if it hadn't failed for the approvals
    await expectHeld(repo, "robotProblems")
    await expect(failedSlot).toHaveAttribute("data-step", "pending")
    await expect(step).toHaveText("Checking…")
    await expectMenuItemsDisabled(page, failed, unknownFailure, "Waits for Patronus to tell why the Safe Push failed")
    await expectRobotSurfacesWait(page, failed, "Waits for Patronus to tell why the Safe Push failed", "checking")

    // Patronus tells it: the restart and the prompt act
    await repo.holdRemoteAnswers({ release: ["robotProblems"] })
    await expect(failedSlot).toHaveAttribute("data-step", "restart")
    await findBranchRow(page, failed).click({ button: "right" })
    await page.getByRole("menu").getByRole("menuitem", { name: "Copy Prompt for Agent" }).click()
    await expect.poll(() => readClipboard(page)).toContain(`Safe Push of \`${failed}\` into \`master\` failed`)
    await runAndWaitForAnswer(page, "execute", () => step.click())
    expect((await repo.getPatronusLog()).restarts).toEqual(["failed-robot"])
  })

  // the failed answer apart from the one to come: one test of both took 30 s under load
  test("should say a failed answer of why a Safe Push failed, its restart disabled until Check Approvals Again asks again", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const { repo, failed, failedSlot, step, unknownFailure } = await setupFailedRobot(page, setupRepo, syncAndWaitForBranches)
    await expectHeld(repo, "robotProblems")

    // Patronus fails to tell it: the restart stays disabled, with the failure and the way to ask again
    await repo.holdRemoteAnswers({ fail: ["robotProblems"], release: ["robotProblems"] })
    const failure = /^Patronus didn't tell why the Safe Push failed \(.+\): Check Approvals Again asks again$/
    await expect(step).toHaveText("Restart Safe Push")
    await expect(step).toBeDisabled()
    await step.hover()
    await expect(page.getByTestId("next-step-hover")).toHaveText(failure)
    await expectMenuItemsDisabled(page, failed, unknownFailure, failure)
    await expectRobotSurfacesWait(page, failed, failure, "robot")

    // asked again, Patronus tells it: the restart acts
    await repo.holdRemoteAnswers({ release: ["robotProblems"] })
    await checkApprovalsAgain(page, failed)
    await expect(failedSlot).toHaveAttribute("data-step", "restart")
    await expect(step).toBeEnabled()
  })

  test("should refuse in the backend a restart the session offers not, before any push or restart: while Patronus tells why the Safe Push failed, and once it failed to tell it", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const { repo, step } = await setupFailedRobot(page, setupRepo, syncAndWaitForBranches)
    await expectHeld(repo, "robotProblems")
    // a window of a state before, or another client, asks for the restart no menu offers now: the backend decides as
    // the menus do (`robot_actions`), before it pushes or restarts anything
    const restart = { repositoryPath: repo.path, intent: { kind: "restartRobot", robotId: "failed-robot" } }
    const run = { ...restart, fingerprint: "", accepted: [] }
    const refused = (code: string, message: string | RegExp) => ({
      status: "error",
      error: expect.objectContaining({ code, message: typeof message === "string" ? message : expect.stringMatching(message) }),
    })
    const waits = refused("plan_changed", "Waits for Patronus to tell why the Safe Push failed: nothing was pushed or restarted")
    expect(await repo.invoke("prepare", restart)).toEqual(waits)
    expect(await repo.invoke("execute", run)).toEqual(waits)

    // Patronus fails to tell it: refused with the failure
    await repo.holdRemoteAnswers({ fail: ["robotProblems"], release: ["robotProblems"] })
    await expect(step).toHaveText("Restart Safe Push")
    await expect(step).toBeDisabled()
    const notTold = refused("patronus_error", /^Patronus didn't tell why the Safe Push failed \(.+\): nothing was pushed or restarted$/)
    await expect.poll(async () => repo.invoke("prepare", restart)).toEqual(notTold)
    expect(await repo.invoke("execute", run)).toEqual(notTold)
    expect((await repo.getPatronusLog()).restarts).toEqual([])
  })
})

/** The menu of the row of JIRA-456, opened by a right click */
async function openRowMenu(page: Page): Promise<Locator> {
  await findBranchRow(page, BRANCH).click({ button: "right" })
  const menu = page.getByRole("menu")
  await expect(menu).toBeVisible()
  return menu
}

/** The words of the items of `menu`, in their order: a place is an index */
function itemWords(menu: Locator): Promise<string[]> {
  return menu.getByRole("menuitem").allTextContents()
}

/** The pointer rests on the middle of `item`: the point, which later reads what lies under it (`itemAt`) */
async function restOn(page: Page, item: Locator): Promise<{ x: number; y: number }> {
  const box = await item.boundingBox()
  expect(box).not.toBeNull()
  const point = { x: box!.x + box!.width / 2, y: box!.y + box!.height / 2 }
  await page.mouse.move(point.x, point.y)
  return point
}

/** The words of the menu item under `point` */
function itemAt(page: Page, point: { x: number; y: number }): Promise<string | null> {
  return page.evaluate(({ x, y }) => document.elementFromPoint(x, y)?.closest("[role=menuitem]")?.textContent ?? null, point)
}

/** `item` of the open menu is disabled, its hover saying `reason` */
async function expectItemWaits(page: Page, item: Locator, reason: string): Promise<void> {
  await expect(item).toBeDisabled()
  // the reason is the description of the item for a screen reader, its tooltip closed too
  await expect(item).toHaveAccessibleDescription(reason)
  await item.hover()
  await expect(openTooltip(page, { name: reason })).toBeVisible()
  // the open tooltip adds no second description (Base UI links none)
  await expect(item).toHaveAccessibleDescription(reason)
}

const LISTING = "Waits for GitHub to list the pull requests"

/**
 * issue_links mirrored to acme/monorepo (origin a path, `branchdeck.githubRepository`) with the pull requests
 * `pullRequests`, the listing held: the menu of the row, opened before it, "Create Pull Request…" waiting in it, the
 * pointer resting on Rename…; then GitHub lists them: Create is enabled in its place, the open menu shows the items it
 * showed, the one under the pointer too. Returns the menu and the words it showed
 */
async function listWhileTheMenuShows(
  page: Page,
  setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<unknown>,
  pullRequests: PullRequest[],
): Promise<{ menu: Locator; words: string[] }> {
  const repo = await setupRepo("issue_links", { pullRequests: availablePullRequests(...pullRequests) })
  await repo.holdRemoteAnswers({ hold: ["pullRequests"] })
  await syncAndWaitForBranches()
  await expectHeld(repo, "pullRequests")

  const menu = await openRowMenu(page)
  const create = menu.getByRole("menuitem", { name: "Create Pull Request…" })
  await expectItemWaits(page, create, LISTING)
  await expect(menu.getByRole("menuitem", { name: /^(Merge|Safe Push)/ })).toHaveCount(0)
  const words = await itemWords(menu)
  const pointer = await restOn(page, menu.getByRole("menuitem", { name: "Rename…" }))

  await repo.holdRemoteAnswers({ release: ["pullRequests"] })
  await expect(create).toBeEnabled()
  await expect.poll(() => itemWords(menu)).toEqual(words)
  expect(await itemAt(page, pointer)).toBe("Rename…")
  return { menu, words }
}

test.describe("Places of the menu before the answers", () => {
  test("should keep Safe Push in its place while Patronus answers, disabled until it does, and the item under the pointer where it was @webkit", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupHeld(setupRepo, APPROVED_BY_CODE_OWNER, [APPROVED], ["robots"])
    await syncAndWaitForBranches()
    await expectHeld(repo, "robots")
    // GitHub listed #1078 already: only the answer of Patronus is to come
    await expect(findBranchRow(page, BRANCH).getByTestId("pull-request-chip")).toBeVisible()

    // origin is on Space: the starts of Patronus are there from the first view, waiting for it
    const menu = await openRowMenu(page)
    const safePush = menu.getByRole("menuitem", SAFE_PUSH_ITEM)
    await expectItemWaits(page, safePush, "Waits for the answer of Patronus")
    const words = await itemWords(menu)
    const pointer = await restOn(page, menu.getByRole("menuitem", { name: /^Push Branch/ }))

    // Patronus answers, then checks the approvals: the same items in the same places, Safe Push enabled
    await repo.holdRemoteAnswers({ release: ["robots"] })
    await expect(safePush).toBeEnabled()
    await expect.poll(() => itemWords(menu)).toEqual(words)
    expect(await itemAt(page, pointer)).toMatch(/^Push Branch/)
  })

  test("should keep Merge, Create Pull Request… and Request Review… in their places while GitHub lists, the open pull request in the place of Create @webkit", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const seven = pullRequest(BRANCH, 7, { baseRefName: "master", reviewDecision: "approved", mergeState: "clean" })
    const repo = await setupRepo("issue_links", { pullRequests: availablePullRequests(seven), landing: { setting: null, gitHub: "acme/monorepo" } })
    await repo.holdRemoteAnswers({ hold: ["pullRequests"] })
    await syncAndWaitForBranches()
    await expectHeld(repo, "pullRequests")

    // origin pushes to acme/monorepo: its merge and its pull request are there from the first view, waiting for GitHub
    const menu = await openRowMenu(page)
    const merge = menu.getByRole("menuitem", { name: /^Merge/ })
    const create = menu.getByRole("menuitem", { name: "Create Pull Request…" })
    const requestReview = menu.getByRole("menuitem", { name: "Request Review…" })
    await expectItemWaits(page, merge, "Waits for GitHub to tell what you may do in the repository")
    await expectItemWaits(page, create, LISTING)
    await expectItemWaits(page, requestReview, LISTING)
    const words = await itemWords(menu)
    const pointer = await restOn(page, menu.getByRole("menuitem", { name: "Rename…" }))

    // GitHub lists #7: the merge of it in the place of Merge, its open in the place of Create, its review asked
    await repo.holdRemoteAnswers({ release: ["pullRequests"] })
    await expect(menu.getByRole("menuitem", { name: /^Open Pull Request #7/ })).toBeVisible()
    await expect(merge).toBeEnabled()
    await expect(requestReview).toBeEnabled()
    const answered = words.map(word => (word.startsWith("Merge") ? "Merge #7S" : word === "Create Pull Request…" ? "Open Pull Request #7O" : word))
    await expect.poll(() => itemWords(menu)).toEqual(answered)
    expect(await itemAt(page, pointer)).toBe("Rename…")
    // the next open shows the same
    await page.keyboard.press("Escape")
    await expectClosed(menu)
    const reopened = await openRowMenu(page)
    await expect.poll(() => itemWords(reopened)).toEqual(answered)
  })

  test("should show the open of a closed pull request GitHub lists while the menu shows at its next open, the items under the pointer where they were", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // GitHub lists the closed #5: the open menu takes no item in
    const { menu } = await listWhileTheMenuShows(page, setupRepo, syncAndWaitForBranches, [pullRequest(BRANCH, 5, { state: "closed" })])

    // at the next open "Open Pull Request #5" follows Create
    await page.keyboard.press("Escape")
    await expectClosed(menu)
    const reopened = await itemWords(await openRowMenu(page))
    expect(reopened[reopened.indexOf("Create Pull Request…") + 1]).toMatch(/^Open Pull Request #5/)
  })

  test("should never offer Merge on a mirror origin doesn't push to, and keep Create Pull Request… in its place while GitHub lists", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // GitHub lists none: nothing moves, still no merge, and Request Review… says what comes first
    const { menu } = await listWhileTheMenuShows(page, setupRepo, syncAndWaitForBranches, [])
    await expect(menu.getByRole("menuitem", { name: /^(Merge|Safe Push)/ })).toHaveCount(0)
    await expectItemWaits(
      page,
      menu.getByRole("menuitem", { name: "Request Review…" }),
      `${BRANCH} has no open pull request: Create Pull Request… asks for a review as it opens one`,
    )
  })

  test("should offer no start and no pull request on a local remote from the first view", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // origin is a path and nothing names a repository of GitHub: neither Patronus nor GitHub can add a slot
    const repo = await setupRepo("issue_links")
    await repo.holdRemoteAnswers({ hold: ["robots", "pullRequests"] })
    await syncAndWaitForBranches()

    const menu = await openRowMenu(page)
    const words = await itemWords(menu)
    expect(words[0]).toMatch(/^Push Branch/)
    expect(words.filter(word => /^(Safe Push|Merge|Push to master|Create Pull Request|Patronus)/.test(word))).toEqual([])
    await page.keyboard.press("Escape")
    await expectClosed(menu)

    await repo.holdRemoteAnswers({ release: ["robots", "pullRequests"] })
    await waitForStepFacts(slot(page))
    const reopened = await openRowMenu(page)
    await expect.poll(() => itemWords(reopened)).toEqual(words)
  })
})
