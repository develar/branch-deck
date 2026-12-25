// @spec openspec/specs/branch/whole-stack/spec.md
import type { Locator, Page } from "@playwright/test"
import { allowErrorLog, expect, test } from "../fixtures/test-fixtures"
import { availableRobots, robot, expectPatronusStarts, wholeStackStartRequest } from "../helpers/patronus-helpers"
import { availablePullRequests } from "../helpers/pull-request-helpers"
import { remotePushes } from "../helpers/push-helpers"
import { closeRefusal, popoverStart, safePushPopover } from "../helpers/safe-push-helpers"
import type { SetupRepoOptions } from "../helpers/setup-options"
import { runAndWaitForAnswer, syncFromMenu } from "../helpers/sync-helpers"
import type { RemoteCommit, TestRepositoryBuilder } from "../helpers/test-repository"
import { closeToast } from "../helpers/toast-helpers"
import { expectClosed } from "../helpers/wait-helpers"

const STACK = "user-name/stack/air"
const ME = "Test User <test@example.com>"

/** The commits of the user that left the stack, as they are on its remote branch */
const SIGN: RemoteCommit = { subject: "Sign the files", author: ME, timestamp: 1704200000, files: { "sign.txt": "sign\n" } }
const PUBLISH: RemoteCommit = { subject: "Publish the client", author: ME, timestamp: 1704200100, files: { "publish.txt": "publish\n" } }

/** A commit of someone else on the remote stack branch */
const THEIRS: RemoteCommit = { subject: "Fix the bridge", author: "Ann <ann@example.com>", timestamp: 1704200200, files: { "theirs.txt": "theirs\n" } }

/** The island of the air stack */
function island(page: Page): Locator {
  return page.locator('[data-testid="stack-island"][data-stack-root="air"]')
}

/**
 * The air stack whose remote stack branch has `remote` beyond the stack, `here` of them on HEAD as commits of the branch
 * `signing` beside the stack; the remote had the stack branch at `pushed` before
 */
async function stackBehindItsRemote(
  page: Page,
  setupRepo: (template: string, options?: SetupRepoOptions) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<void>,
  remote: readonly RemoteCommit[],
  here: readonly RemoteCommit[] = [],
  options: SetupRepoOptions = {},
  pushed: string = STACK,
): Promise<TestRepositoryBuilder> {
  const repo = await setupRepo("stack_island", { patronus: availableRobots(), ...options })
  await syncAndWaitForBranches()
  await repo.pushInTerminal(STACK, { revision: pushed })
  for (const commit of remote) {
    await repo.commitOnRemote(STACK, commit)
  }
  await repo.fetchInTerminal()
  for (const commit of here) {
    await repo.commit(`(signing) ${commit.subject}`, commit.files, commit.timestamp)
  }
  await syncFromMenu(page)
  return repo
}

/** Opens the popover of the Safe Push of the whole stack from the header of its island */
async function openWholeStackSafePush(page: Page): Promise<Locator> {
  const safePush = island(page).getByTestId("stack-island-actions").getByTestId("next-step-slot").getByTestId("safe-push-button")
  await runAndWaitForAnswer(page, "prepare", () => safePush.click())
  const popover = safePushPopover(page)
  await expect(popover).toHaveAttribute("aria-label", "Safe Push of the whole air stack")
  return popover
}

/** Patronus refuses every start, so no robot holds the stack after the push */
async function refuseStarts(page: Page, repo: TestRepositoryBuilder): Promise<void> {
  await repo.refusePatronusStarts("Patronus is restarting")
  allowErrorLog(page, /^Cannot start the Safe Push of .*: Patronus is restarting$/, "the refusal keeps a robot from holding the stack")
}

/** Opens the "⋯" of the island header */
async function openStackMenu(page: Page): Promise<void> {
  await island(page).getByRole("button", { name: "More actions for the air stack" }).click()
}

/** Opens the popover of Safe Push Whole Stack from the "⋯": the slot of the header reviews the commits of someone else first */
async function openWholeStackSafePushFromMenu(page: Page): Promise<Locator> {
  await openStackMenu(page)
  await runAndWaitForAnswer(page, "prepare", () => page.getByRole("menuitem", { name: "Safe Push Whole Stack" }).click())
  return safePushPopover(page)
}

test.describe("Remote commits of a whole stack", () => {
  test("should start the Safe Push of a whole stack whose commits moved to another branch, saying where they are", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await stackBehindItsRemote(page, setupRepo, syncAndWaitForBranches, [SIGN, PUBLISH], [SIGN, PUBLISH])
    await refuseStarts(page, repo)
    const popover = await openWholeStackSafePush(page)
    await expect(popover.getByTestId("safe-push-moved")).toHaveText("2 commits moved to signing: the push takes them off the remote branch, nothing is lost.")

    await runAndWaitForAnswer(page, "execute", () => popoverStart(page).click())
    await expectPatronusStarts(repo, [wholeStackStartRequest("air")])
    expect(await remotePushes(repo)).toEqual([["stack:air"]])
    expect((await repo.getRemoteBranches())[STACK]).toBe(await repo.revision(STACK))
    await closeRefusal(page)
  })

  test("should list the commits nobody else has in the popover of the Safe Push, and replace them only over the head it showed", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // Sign the files moved to a branch of its own, Publish the client is nowhere else, and Ann pushed a fix
    const repo = await stackBehindItsRemote(page, setupRepo, syncAndWaitForBranches, [SIGN, PUBLISH, THEIRS], [SIGN])
    await refuseStarts(page, repo)
    const popover = await openWholeStackSafePushFromMenu(page)
    await expect(popover.getByTestId("safe-push-status")).toHaveText("The remote branch of the whole air stack has 2 commits that the stack lacks: a push drops them")
    const dropped = popover.getByTestId("dropped-commits")
    await expect(dropped).toContainText("Fix the bridge")
    await expect(dropped).toContainText("Publish the client")
    await expect(dropped).not.toContainText("Sign the files")
    await expect(popoverStart(page)).toHaveCount(0)
    expect(await remotePushes(repo)).toEqual([])

    await runAndWaitForAnswer(page, "execute", () => popover.getByRole("button", { name: "Replace and Safe Push" }).click())
    await expectPatronusStarts(repo, [wholeStackStartRequest("air")])
    expect(await remotePushes(repo)).toEqual([["stack:air"]])
    expect((await repo.getRemoteBranches())[STACK]).toBe(await repo.revision(STACK))
    await closeRefusal(page)
  })

  test("should review the remote commits of the whole stack from its menu, and replace them with a push of its stack branch alone", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await stackBehindItsRemote(page, setupRepo, syncAndWaitForBranches, [THEIRS])
    await openStackMenu(page)
    await page.getByRole("menuitem", { name: "Review Remote Commits…" }).click()
    const dialog = page.getByTestId("remote-commits-dialog")
    await expect(dialog.getByTestId("remote-commits-description")).toHaveText(
      "The remote branch of the whole air stack has a commit that the stack lacks. A push replaces the remote branch and drops it.",
    )
    await expect(dialog.getByTestId("dropped-commits")).toContainText("Fix the bridge")
    await runAndWaitForAnswer(page, "execute", () => dialog.getByRole("button", { name: "Replace Remote Commits" }).click())
    await expectClosed(dialog)
    expect(await remotePushes(repo)).toEqual([["stack:air"]])
    expect((await repo.getRemoteBranches())[STACK]).toBe(await repo.revision(STACK))
    await closeToast(page.locator("[data-slot=toast]", { hasText: "Force pushed the whole stack branch of air" }))

    // nothing of the remote is left to review
    await openStackMenu(page)
    await expect(page.getByRole("menuitem", { name: "Push with Children" }).first()).toBeVisible()
    await expect(page.getByRole("menuitem", { name: "Review Remote Commits…" })).toHaveCount(0)
  })

  test("should say the remote commits in the dialog of the pull request of the stack before its text is written, and create it once they are replaced", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const pullRequests = { ...availablePullRequests(), nextNumber: 12 }
    const repo = await stackBehindItsRemote(page, setupRepo, syncAndWaitForBranches, [THEIRS], [], { pullRequests })
    await openStackMenu(page)
    await page.getByRole("menuitem", { name: "Create Pull Request of the Stack…" }).click()
    const dialog = page.getByTestId("create-pull-request-dialog")
    const drops = dialog.getByTestId("create-pull-request-drops")
    await expect(drops).toContainText("The remote branch of the whole air stack has a commit that the stack lacks")
    await expect(drops.getByTestId("dropped-commits")).toContainText("Fix the bridge")
    await expect(dialog.getByTestId("create-pull-request-submit")).toBeDisabled()

    await runAndWaitForAnswer(page, "execute", () => drops.getByRole("button", { name: "Replace Remote Commits" }).click())
    await expect(drops).toHaveCount(0)
    expect((await repo.getRemoteBranches())[STACK]).toBe(await repo.revision(STACK))
    // the dialog said it: no toast of the push lies over Create
    const submit = dialog.getByTestId("create-pull-request-submit")
    await expect(submit).toBeEnabled()
    await expect(page.locator("[data-slot=toast]", { hasText: "Force pushed" })).toHaveCount(0)
    await runAndWaitForAnswer(page, "execute", () => submit.click())
    await expectClosed(dialog)
    expect(await remotePushes(repo)).toEqual([["stack:air"]])
  })

  test("should show the remote commits when the restart of the robot of the whole stack would drop them, and replace and restart from there", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // it failed on the commit before the newest of the stack branch, which the remote lacks: the restart pushes first
    const failed = robot("air", "whole", { branchName: null, stackRoot: "air", status: "failure", sourceRevision: "~1", finishTime: 1704142800 })
    const repo = await stackBehindItsRemote(page, setupRepo, syncAndWaitForBranches, [THEIRS], [], { patronus: availableRobots(failed) }, `${STACK}~1`)
    await openStackMenu(page)
    await page.getByRole("menuitem", { name: "Restart Safe Push" }).click()
    const dialog = page.getByTestId("remote-commits-dialog")
    await expect(dialog.getByTestId("dropped-commits")).toContainText("Fix the bridge")
    expect((await repo.getPatronusLog()).restarts).toEqual([])

    await runAndWaitForAnswer(page, "execute", () => dialog.getByRole("button", { name: "Replace and Restart" }).click())
    await expectClosed(dialog)
    expect((await repo.getPatronusLog()).restarts).toEqual(["whole"])
    expect((await repo.getRemoteBranches())[STACK]).toBe(await repo.revision(STACK))
  })
})
