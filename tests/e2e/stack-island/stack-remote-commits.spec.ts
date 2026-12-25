// @spec openspec/specs/branch/whole-stack/spec.md
import type { Locator, Page } from "@playwright/test"
import { allowErrorLog, expect, test } from "../fixtures/test-fixtures"
import { availableRobots, expectPatronusStarts, wholeStackStartRequest } from "../helpers/patronus-helpers"
import { remotePushes } from "../helpers/push-helpers"
import { closeRefusal, popoverStart, safePushPopover } from "../helpers/safe-push-helpers"
import type { SetupRepoOptions } from "../helpers/setup-options"
import { runAndWaitForAnswer, syncFromMenu } from "../helpers/sync-helpers"
import type { RemoteCommit, TestRepositoryBuilder } from "../helpers/test-repository"

const STACK = "user-name/stack/air"
const ME = "Test User <test@example.com>"

/** The commits of the user that left the stack, as they are on its remote branch */
const SIGN: RemoteCommit = { subject: "Sign the files", author: ME, timestamp: 1704200000, files: { "sign.txt": "sign\n" } }
const PUBLISH: RemoteCommit = { subject: "Publish the client", author: ME, timestamp: 1704200100, files: { "publish.txt": "publish\n" } }

/** The island of the air stack */
function island(page: Page): Locator {
  return page.locator('[data-testid="stack-island"][data-stack-root="air"]')
}

/**
 * The air stack whose remote stack branch has `remote` beyond the stack, `here` of them on HEAD as commits of the branch
 * `signing` beside the stack
 */
async function stackBehindItsRemote(
  page: Page,
  setupRepo: (template: string, options?: SetupRepoOptions) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<void>,
  remote: readonly RemoteCommit[],
  here: readonly RemoteCommit[] = [],
): Promise<TestRepositoryBuilder> {
  const repo = await setupRepo("stack_island", { patronus: availableRobots() })
  await syncAndWaitForBranches()
  await repo.pushInTerminal(STACK)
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
})
