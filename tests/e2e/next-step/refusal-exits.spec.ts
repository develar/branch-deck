// @spec openspec/specs/branch/refusals/spec.md
import type { Page } from "@playwright/test"
import { expect, test } from "../fixtures/test-fixtures"
import { findBranchRow } from "../helpers/branch-helpers"
import { availableRobots } from "../helpers/patronus-helpers"
import { expectDisabledItems, openSafePushWithKey, popoverStart } from "../helpers/safe-push-helpers"
import { runAndWaitForAnswer, runAndWaitForSync } from "../helpers/sync-helpers"

/** Opens the "⋯" of the header of the air stack */
async function openStackMenu(page: Page): Promise<void> {
  await page.locator('[data-testid="stack-island"][data-stack-root="air"]').getByRole("button", { name: "More actions for the air stack" }).click()
}

test.describe("The way out of a refusal", () => {
  test("should offer in the menu the row of the parent that blocks a branch, once for all it holds back", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stacked_conflict", { patronus: availableRobots() })
    await syncAndWaitForBranches()
    await findBranchRow(page, "login").click({ button: "right" })
    await expectDisabledItems(page, [[/^Push Branch P$/, "Blocked by auth: fix it first, then sync"]])
    const show = page.getByRole("menuitem", { name: "Show auth" })
    await expect(show).toHaveCount(1)
    await show.click()
    const auth = findBranchRow(page, "auth")
    await expect(auth).toHaveAttribute("data-state", "open")
    await expect(auth).toBeFocused()
  })

  test("should unpark from the menu of the whole stack the branch that keeps it from landing at once", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stack_island", { patronus: availableRobots() })
    await syncAndWaitForBranches()
    await findBranchRow(page, "side-test").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Park Branch…" }).click()
    await expect(page.getByTestId("inline-park-input").getByRole("textbox")).toBeFocused()
    await runAndWaitForSync(page, () => page.keyboard.press("Enter"))

    await openStackMenu(page)
    await expectDisabledItems(page, [["Safe Push Whole Stack", "Holds parked side-test: land the stack in pieces"]])
    await runAndWaitForSync(page, () => page.getByRole("menuitem", { name: "Unpark side-test" }).click())
    await expect(findBranchRow(page, "side-test").getByTestId("parked-status")).toHaveCount(0)
    await openStackMenu(page)
    await expect(page.getByRole("menuitem", { name: "Safe Push Whole Stack" })).toBeEnabled()
    await expect(page.getByRole("menuitem", { name: "Unpark side-test" })).toHaveCount(0)
  })

  test("should read the profiles again from the popover of a start whose read of them failed, and start then", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRepo("simple", { patronus: availableRobots(), remoteAnswers: { fail: ["profiles"] } })
    await syncAndWaitForBranches()
    const popover = await openSafePushWithKey(page, "test-branch")
    await expect(popover.getByTestId("safe-push-status")).toHaveAttribute("data-kind", "refuse")
    await expect(popover.getByTestId("safe-push-status")).toContainText("the fixture fails this read")
    await expect(popoverStart(page)).toBeDisabled()

    await repo.holdRemoteAnswers({ release: ["profiles"] })
    await runAndWaitForAnswer(page, "refresh_facts", () => popover.getByRole("button", { name: "Retry" }).click())
    await expect(popover.getByTestId("safe-push-status")).toHaveCount(0)
    await expect(popoverStart(page)).toBeEnabled()
  })
})
