// @spec openspec/specs/branch/landing-routes/spec.md
import type { Locator, Page } from "@playwright/test"
import type { ChecksSummary, PullRequest } from "../../../src/lib/bindings"
import type { ReviewRunRequest } from "../../../src/lib/review-runs"
import { test, expect, expectErrorLog } from "../fixtures/test-fixtures"
import { findBranchRow, getLandingNode, getRowWait } from "../helpers/branch-helpers"
import { expectWaitingForTheFirstSync, releaseTheFirstSync, reloadWarm } from "../helpers/common-setup"
import { availablePullRequests, createPullRequestDialog, gitHubMutations, gitHubWrites, pullRequest } from "../helpers/pull-request-helpers"
import { virtualBranch } from "../helpers/push-helpers"
import { openSafePushWithKey, popoverStart, safePushPopover, startFromPreviewFooter } from "../helpers/safe-push-helpers"
import type { SetupRepoOptions } from "../helpers/setup-options"
import { emitTauriEvent, runAndWaitForAnswer } from "../helpers/sync-helpers"
import type { TestRepositoryBuilder } from "../helpers/test-repository"
import { landPastTheTimeOfAToast } from "../helpers/toast-helpers"
import { expectClosed, routeAnswerAfter, waitForStepFacts, openTooltip } from "../helpers/wait-helpers"

// the `issue_links` template: 7 branches off Patronus, none pushed; JIRA-456 has 3 commits. The repository lands by a merge
// of the pull request on GitHub (`branchdeck.landing=pull-request`, `origin` pushing to acme/monorepo), which allows
// every merge method and auto-merge; JIRA-456 has the open pull request #7 into master on its copy

const BRANCH = "JIRA-456"
const PASSING: ChecksSummary = { state: "passing", passed: 3, failed: 0, pending: 0, failedNames: [] }
const RUNNING: ChecksSummary = { state: "pending", passed: 2, failed: 0, pending: 1, failedNames: [] }

/** The pull request #7 of JIRA-456 as GitHub lists it, approved and green unless `patch` says otherwise */
function seven(patch: Partial<PullRequest> = {}): PullRequest {
  return pullRequest(BRANCH, 7, { baseRefName: "master", reviewDecision: "approved", checks: PASSING, mergeState: "clean", ...patch })
}

/** The GitHub of the pull request `pull` of a repository that allows every merge method and auto-merge */
function merging(pull: PullRequest) {
  return { ...availablePullRequests(pull), mergeMethods: { rebase: true, merge: true, squash: true, autoMerge: true } }
}

/**
 * The GitHub of a repository that allows every merge method, with the open pull request #12 of the stack branch of the
 * whole stack of `root`, approved and green; its empty head is the stack branch the sync built
 */
function mergingStack(root: string, patch: Partial<PullRequest> = {}) {
  const stack = pullRequest(root, 12, {
    title: `The whole ${root} stack`,
    headRefName: `user-name/stack/${root}`,
    baseRefName: "master",
    reviewDecision: "approved",
    checks: PASSING,
    mergeState: "clean",
    ...patch,
  })
  return { ...availablePullRequests(), mergeMethods: { rebase: true, merge: true, squash: true, autoMerge: true }, stackPullRequests: { [root]: stack } }
}

/**
 * The merge of a whole stack always asks first, at the start of its island: what it lands, the push of its stack branch
 * the remote lacks before it; Enter merges
 */
async function confirmStackMerge(page: Page): Promise<void> {
  const popover = safePushPopover(page)
  await expect(popover).toHaveAttribute("data-decision", "confirm")
  await expect(popover.getByTestId("safe-push-lands")).toHaveText("GitHub merges #12 of the whole air stack with the 6 branches it is built on into master by rebase: 14 commits.")
  await expect(popover.getByTestId("safe-push-stack-branch")).toHaveText("Pushes its stack branch user-name/stack/air.")
  await expect(popoverStart(page)).toHaveText("Merge #12")
  await expect(popoverStart(page)).toBeFocused()
  await mergeAndWait(page, () => page.keyboard.press("Enter"))
}

/**
 * The press that merges, and the answer of the landing it starts (`execute`): the merge, the update that follows it and
 * its sync are one operation, which takes seconds under load; the remote and the page then only show what it did
 */
async function mergeAndWait(page: Page, press: () => Promise<unknown>): Promise<void> {
  await runAndWaitForAnswer(page, "execute", press)
}

/**
 * GitHub merged #12 of the whole stack of `root` on its stack branch by rebase: the remote's master is the stack branch,
 * and the update that follows drops the originals, the stack with them
 */
async function expectStackMerged(page: Page, repo: TestRepositoryBuilder, root: string, copy: string): Promise<void> {
  expect(gitHubMutations(await repo.getGitHubLog())).toEqual([["mergePullRequest", { id: "PR_12", method: "REBASE", head: copy }]])
  expect((await repo.getRemoteBranches())["master"]).toBe(copy)
  await expect(findBranchRow(page, root)).toHaveCount(0)
  await expect(findBranchRow(page, "docs")).toBeVisible()
}

/** The repository of `issue_links` that lands by a merge of the pull request `pull`, synced, the facts of the steps in */
async function setup(
  page: Page,
  setupRepo: (template: string, options?: SetupRepoOptions) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<unknown>,
  pull: PullRequest = seven(),
): Promise<TestRepositoryBuilder> {
  const repo = await setupRepo("issue_links", { pullRequests: merging(pull), landing: { setting: "pull-request", gitHub: "acme/monorepo" } })
  await syncAndWaitForBranches()
  await waitForStepFacts(findBranchRow(page, BRANCH).getByTestId("next-step-slot"))
  return repo
}

/** The step of the row: "Merge #7" while GitHub can merge it */
function mergeStep(page: Page): Locator {
  return findBranchRow(page, BRANCH).getByTestId("safe-push-button")
}

/**
 * The toast of the merge or the auto-merge of #7, by its title: the one shown, not the toast of the merge running that
 * it replaced, which keeps the words while its slide out ends (as the window paints)
 */
function mergeToast(page: Page, title: string): Locator {
  return page.locator("[data-slot=toast]:not([data-ending-style])", { hasText: title })
}

/**
 * GitHub merged #7 on the head the user saw by rebase (`expectedHeadOid`): the remote's master is the copy, the toast
 * says what landed, and the update that follows drops the originals. After the answer of the merge (`mergeAndWait`)
 */
async function expectMerged(page: Page, repo: TestRepositoryBuilder, copy: string): Promise<void> {
  expect(gitHubMutations(await repo.getGitHubLog())).toEqual([["mergePullRequest", { id: "PR_7", method: "REBASE", head: copy }]])
  expect((await repo.getRemoteBranches())["master"]).toBe(copy)
  const toast = mergeToast(page, `Merged #7 of ${BRANCH} into master · 3 commits`)
  await expect(toast).toBeVisible()
  await expect(toast).toContainText(`${BRANCH} landed in origin/master · Updated master`)
  await expect(findBranchRow(page, BRANCH)).toHaveCount(0)
}

/**
 * Merge #7, whose `execute` fails after the page heard the end of the merge, before the update told its end: by its
 * `answer` (an error of the backend), or by the call (null: a failed IPC, the page mock throws). The update ends with
 * `failure` in the toast of the merge, with Update Project, and the toast goes in its time
 */
async function failAfterTheMerge(page: Page, repo: TestRepositoryBuilder, answer: { code: "internal"; message: string } | null, failure: string): Promise<void> {
  await expect(mergeStep(page)).toHaveText("Merge #7")
  const toasts = page.locator("[data-slot=toast]", { hasText: `Merged #7 of ${BRANCH} into master · 3 commits` })
  await routeAnswerAfter(page, "execute", message => message.kind === "done", answer)
  await runAndWaitForAnswer(page, "execute", () => mergeStep(page).click())
  expect(gitHubMutations(await repo.getGitHubLog())).toEqual([["mergePullRequest", expect.objectContaining({ id: "PR_7" })]])
  await expect(toasts).toContainText(`Cannot update the project: ${failure}`)
  await expect(toasts).not.toContainText("Rebuilding on the new master…")
  await expect(toasts.getByRole("button", { name: "Update Project" })).toBeVisible()
  await expect(toasts).toHaveCount(1)
  await page.clock.fastForward(11_000)
  await expectClosed(toasts)
}

test.describe("Merge #7", () => {
  test("should merge the approved green pull request from the slot of the row by rebase, and update after it", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches)
    await expect(mergeStep(page)).toHaveText("Merge #7")
    await expect(getLandingNode(findBranchRow(page, BRANCH))).toHaveAttribute("data-kind", "ready")
    const copy = await repo.revision(virtualBranch(BRANCH))
    // it asks nothing: the click merges at once
    await mergeAndWait(page, () => mergeStep(page).click())
    await expectMerged(page, repo, copy)
  })

  test("should keep the toast of the merge while the update after it waits, past the time of a toast, and tell the update's end in it", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches)
    await expect(mergeStep(page)).toHaveText("Merge #7")
    // the sync of the update after the merge waits past the time of a toast: the toast stays, then the update ends in it
    const toasts = await landPastTheTimeOfAToast(page, repo, () => mergeStep(page).click(), `Merged #7 of ${BRANCH} into master · 3 commits`, "Rebuilding on the new master…")
    await expect(toasts).toContainText(`${BRANCH} landed in origin/master · Updated master`)
    await expect(toasts).toHaveCount(1)
  })

  test("should end the toast of the merge with the error its start answered after the merge, never keep it rebuilding", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await failAfterTheMerge(page, await setup(page, setupRepo, syncAndWaitForBranches), { code: "internal", message: "The journal is not writable" }, "The journal is not writable")
  })

  test("should end the toast of the merge with the failure of the call of its start after the merge, never keep it rebuilding", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // the mock says why the call failed (as a failed IPC does); the bindings answer it as the error of the start
    // (`commandError` of src/lib/api-error.ts, a warning of the log), which the toast tells
    expectErrorLog(page, /^console\.error: \[Test Mock\] Cannot run execute: Error: The mock server answered execute without a result$/)
    await failAfterTheMerge(page, await setup(page, setupRepo, syncAndWaitForBranches), null, "The mock server answered execute without a result")
  })

  test("should open the popover of Merge #7 with S on the row, naming the method", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches)
    const copy = await repo.revision(virtualBranch(BRANCH))
    const popover = await openSafePushWithKey(page, BRANCH)
    await expect(popover.getByTestId("safe-push-lands")).toHaveText(`GitHub merges #7 of ${BRANCH} into master by rebase: 3 commits.`)
    await expect(popover.getByTestId("safe-push-dry-run")).toHaveCount(0)
    await expect(popoverStart(page)).toHaveText("Merge #7")
    await expect(popoverStart(page)).toBeFocused()
    await mergeAndWait(page, () => page.keyboard.press("Enter"))
    await expectMerged(page, repo, copy)
  })

  test("should merge from the menu of the row", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches)
    const copy = await repo.revision(virtualBranch(BRANCH))
    await findBranchRow(page, BRANCH).click({ button: "right" })
    await mergeAndWait(page, () => page.getByRole("menuitem", { name: "Merge #7" }).click())
    await expectMerged(page, repo, copy)
  })

  test("should say Merge #7 of the frame of a warm start waits for the first sync, and merge once that sync committed", async ({ page, setupRepo }) => {
    // a start warm already, so the quit saves the frame of the session with #7 in it
    const repo = await setupRepo("issue_links", { warmStart: true, pullRequests: merging(seven()), landing: { setting: "pull-request", gitHub: "acme/monorepo" } })
    await waitForStepFacts(findBranchRow(page, BRANCH).getByTestId("next-step-slot"))
    await expect(mergeStep(page)).toHaveText("Merge #7")
    const copy = await repo.revision(virtualBranch(BRANCH))
    // the next start, its first sync held: the rows and the green #7 of the frame, which GitHub may have changed since
    await repo.holdRemoteAnswers({ hold: ["sync"] })
    await reloadWarm(page, repo)
    await expect(page.locator("[data-cached=true]")).toBeVisible()
    await findBranchRow(page, BRANCH).click({ button: "right" })
    const merge = page.getByRole("menuitem", { name: "Merge #7" })
    await expectWaitingForTheFirstSync(page, merge)

    await releaseTheFirstSync(page, repo)
    await findBranchRow(page, BRANCH).click({ button: "right" })
    await mergeAndWait(page, () => merge.click())
    await expectMerged(page, repo, copy)
  })

  test("should merge from the footer of the branch preview", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches)
    const copy = await repo.revision(virtualBranch(BRANCH))
    // the start is the row's: the preview closes, the merge asks nothing
    await mergeAndWait(page, () => startFromPreviewFooter(page, BRANCH, "Merge #7"))
    await expectMerged(page, repo, copy)
  })

  test("should merge when the review window asks the main window", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches)
    const copy = await repo.revision(virtualBranch(BRANCH))
    // the button of the title bar of the review window, run by the main window at the row
    await mergeAndWait(page, () =>
      emitTauriEvent(page, "review/run", { id: "merge", repositoryPath: repo.path, subject: BRANCH, itemId: "merge-pull-request" } satisfies ReviewRunRequest),
    )
    await expectMerged(page, repo, copy)
  })

  test("should merge the pull request of the stack branch of a whole stack from the header of its island", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRepo("stack_island", { pullRequests: mergingStack("air"), landing: { setting: "pull-request", gitHub: "acme/monorepo" } })
    await syncAndWaitForBranches()
    await waitForStepFacts(findBranchRow(page, "air").getByTestId("next-step-slot"))
    const start = page.getByTestId("stack-island-actions").getByTestId("safe-push-button")
    await expect(start).toHaveText("Merge #12")
    const copy = await repo.revision("user-name/stack/air")
    await start.click()
    await confirmStackMerge(page)
    await expectStackMerged(page, repo, "air", copy)
  })

  test("should merge a whole stack from the menu of its root, which leads with it", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRepo("stack_island", { pullRequests: mergingStack("air"), landing: { setting: "pull-request", gitHub: "acme/monorepo" } })
    await syncAndWaitForBranches()
    await waitForStepFacts(findBranchRow(page, "air").getByTestId("next-step-slot"))
    const copy = await repo.revision("user-name/stack/air")
    // the row of the root hosts the whole stack: its menu leads with the merge of the pull request of the stack
    await findBranchRow(page, "air").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Merge #12" }).click()
    await confirmStackMerge(page)
    await expectStackMerged(page, repo, "air", copy)
  })

  test("should enable the auto-merge while the required checks run, and offer Update Project once GitHub merged it", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, seven({ mergeState: "blocked", checks: RUNNING }))
    await expect(mergeStep(page)).toHaveText("Auto-Merge #7")
    const copy = await repo.revision(virtualBranch(BRANCH))
    await mergeAndWait(page, () => mergeStep(page).click())
    expect(gitHubMutations(await repo.getGitHubLog())).toEqual([["enablePullRequestAutoMerge", { id: "PR_7", method: "REBASE", head: copy }]])
    const enabled = mergeToast(page, "Auto-Merge of #7 is on")
    await expect(enabled).toContainText("GitHub merges it into master by rebase once its checks pass")
    // a state of the pull request, which the Status cell says
    await expect(getRowWait(findBranchRow(page, BRANCH))).toHaveText("Merges when checks pass")
    await expect(getLandingNode(findBranchRow(page, BRANCH))).toHaveAttribute("data-kind", "landing")
    // the checks passed, GitHub merged it: the listing of the next sync tells it (a sync lists at most once a minute,
    // on the clock of the session), no update ran by itself
    await repo.setPullRequests(merging(seven({ state: "merged", autoMerge: "rebase" })))
    await repo.advanceBackendClock(61_000)
    await syncAndWaitForBranches()
    const merged = mergeToast(page, "Merged #7 into master")
    await expect(merged).toBeVisible()
    await expect(merged.getByRole("button", { name: "Update Project" })).toBeVisible()
  })

  test("should cancel the auto-merge from the menu of the row", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, seven({ mergeState: "blocked", checks: RUNNING, autoMerge: "rebase" }))
    await expect(getRowWait(findBranchRow(page, BRANCH))).toHaveText("Merges when checks pass")
    await findBranchRow(page, BRANCH).click({ button: "right" })
    await mergeAndWait(page, () => page.getByRole("menuitem", { name: "Cancel Auto-Merge" }).click())
    expect(gitHubMutations(await repo.getGitHubLog())).toEqual([["disablePullRequestAutoMerge", { id: "PR_7" }]])
    await expect(mergeToast(page, "Canceled the auto-merge of #7")).toBeVisible()
  })

  test("should cancel the auto-merge of the whole stack from the ⋯ of its island", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const waiting = mergingStack("air", { mergeState: "blocked", checks: RUNNING, autoMerge: "rebase" })
    const repo = await setupRepo("stack_island", { pullRequests: waiting, landing: { setting: "pull-request", gitHub: "acme/monorepo" } })
    await syncAndWaitForBranches()
    await expect(page.getByTestId("stack-island-wait").getByTestId("step-wait")).toHaveText("Merges when checks pass")
    await page.getByRole("button", { name: "More actions for the air stack" }).click()
    await mergeAndWait(page, () => page.getByRole("menuitem", { name: "Cancel Auto-Merge" }).click())
    expect(gitHubMutations(await repo.getGitHubLog())).toEqual([["disablePullRequestAutoMerge", { id: "PR_12" }]])
    await expect(mergeToast(page, "Canceled the auto-merge of #12")).toBeVisible()
  })

  test("should offer Create Pull Request… into master when GitHub merged the pull request into a parent's branch, saying why, and create it", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // #7 was merged into the branch of its parent core after core had landed: master lacks its commits (#163)
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, seven({ state: "merged", baseRefName: "user-name/virtual/core" }))
    await waitForStepFacts(page.getByTestId("next-step-slot"))
    const step = findBranchRow(page, BRANCH).getByTestId("next-step-slot").getByTestId("next-step")
    await expect(step).toHaveText("Create Pull Request…")
    await findBranchRow(page, BRANCH).click({ button: "right" })
    await page.getByRole("menuitem", { name: "Merge" }).hover()
    await expect(openTooltip(page)).toHaveText("#7 was merged into user-name/virtual/core, not master: create a pull request into master to land it")
    await page.keyboard.press("Escape")

    await step.click()
    const dialog = createPullRequestDialog(page)
    await dialog.getByTestId("create-pull-request-submit").click()
    await expectClosed(dialog)
    expect(gitHubWrites(await repo.getGitHubLog())).toContainEqual([
      "POST",
      "/repos/acme/monorepo/pulls",
      expect.objectContaining({ head: `user-name/virtual/${BRANCH}`, base: "master" }),
    ])
  })

  test("should disable Merge with the reason while the pull request waits for the approvals its base requires", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, seven({ mergeState: "blocked", reviewDecision: "reviewRequired" }))
    await expect(getRowWait(findBranchRow(page, BRANCH))).toHaveText("Awaiting approval")
    await expect(getLandingNode(findBranchRow(page, BRANCH))).toHaveAttribute("data-kind", "waiting")
    await findBranchRow(page, BRANCH).click({ button: "right" })
    await expect(page.getByRole("menuitem", { name: "Merge" })).toBeDisabled()
    await page.keyboard.press("Escape")
    // S says why, and merges nothing
    await page.keyboard.press("s")
    expect(gitHubMutations(await repo.getGitHubLog())).toEqual([])
  })
})
