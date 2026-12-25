// @spec openspec/specs/branch/landing-plan/spec.md
import type { Page } from "@playwright/test"
import { expect, test } from "../fixtures/test-fixtures"
import { findBranchRow, getRowWait } from "../helpers/branch-helpers"
import { NOT_EVALUATED, availableRobots, expectPatronusStarts, startRequest } from "../helpers/patronus-helpers"
import { availablePullRequests } from "../helpers/pull-request-helpers"
import { landingRow, leaveLandingOverview, openLandingOverview } from "../helpers/review-status-helpers"
import { openSafePushWithKey, popoverStart, safePushPopover } from "../helpers/safe-push-helpers"
import { clickContextMenuItem, openContextMenu } from "../helpers/selection-helpers"
import { runAndWaitForAnswer, runAndWaitForSync } from "../helpers/sync-helpers"
import type { TestRepositoryBuilder } from "../helpers/test-repository"

function step(page: Page, branchName: string) {
  return findBranchRow(page, branchName).getByTestId("next-step-slot")
}

/** gauge uses Meter, which meter adds, and meter is built on gauge: the Safe Push of meter lands both */
async function commitCycle(repo: TestRepositoryBuilder): Promise<void> {
  await repo.commit("(gauge/meter) Add the meter", { "meter/src/Meter.kt": "package meter\n\nclass Meter\n" }, 1704124800)
  await repo.commit("(gauge) Gauge the lane", { "gauge/src/Gauge.kt": "package gauge\n\nimport meter.Meter\n\nfun gauge(meter: Meter) = 1\n" }, 1704126600)
}

/**
 * The Landing overview lists a unit of each of `units`, by the branch of its row, and no other: the rows come with the
 * facts of the landing after the popover opened under load, so each is waited for, never read once as it opens
 */
async function expectOverviewUnits(page: Page, units: readonly string[]): Promise<void> {
  const popover = await openLandingOverview(page)
  for (const unit of units) {
    await expect(landingRow(popover, unit)).toBeVisible()
  }
  await expect(popover.getByTestId("landing-row")).toHaveCount(units.length)
  await leaveLandingOverview(page)
}

test.describe("Land Together", () => {
  test(
    "should land a branch with the branch it needs in one robot from the Safe Push popover, one unit in the Landing overview, and undo it",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      // landing_needs: lane-run (with ui-perf-nightly on it) uses Stills of stills-codec, which nothing lands
      await setupRepo("landing_needs", { patronus: availableRobots() })
      await syncAndWaitForBranches()
      await expect(step(page, "lane-run").getByTestId("next-step")).toHaveText("Needs stills-codec")
      await expectOverviewUnits(page, ["lane-run", "stills-codec"])

      const popover = await openSafePushWithKey(page, "lane-run")
      const needs = popover.getByTestId("safe-push-landing-needs")
      const together = needs.getByRole("button", { name: "Land Together" })
      await expect(together).toBeFocused()
      // its price, as the plan of Landing words it: nobody lands two pieces in one robot blind
      await expect(needs.getByTestId("safe-push-together-price")).toHaveText("Land Together: 1 robot instead of 2 · checks unknown · a failure holds both")
      await runAndWaitForSync(page, () => together.click())
      const toast = page.locator("[data-slot=toast]", { hasText: "Stacked lane-run on stills-codec" })
      await expect(toast).toBeVisible()
      // one unit: the stack of stills-codec lands all three in one robot, and nothing is needed any more
      await expect.poll(() => findBranchRow(page, "lane-run").getAttribute("data-depth")).toBe("1")
      await expect(safePushPopover(page).getByTestId("safe-push-landing-needs")).toHaveCount(0)
      await page.keyboard.press("Escape")
      await expectOverviewUnits(page, ["stills-codec"])
      const overview = await openLandingOverview(page)
      await expect(landingRow(overview, "stills-codec")).toContainText("3 branches")
      await leaveLandingOverview(page)

      // one undo puts the two units back, the need with them
      await runAndWaitForSync(page, () => toast.getByRole("button", { name: "Undo" }).click())
      await expect(step(page, "lane-run").getByTestId("next-step")).toHaveText("Needs stills-codec")
      await expectOverviewUnits(page, ["lane-run", "stills-codec"])
    },
  )

  test("should group the unassigned commit a branch needs from the Safe Push popover", { tag: "@webkit" }, async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRepo("landing_needs", { patronus: availableRobots() })
    // lane-encode uses Encoder, which a commit of no branch adds
    await repo.commit("Add the encoder", { "bundle/src/Encoder.kt": "package bundle\n\nclass Encoder\n" }, 1704124800)
    await repo.commit("(lane-encode) Encode each scenario", { "encode/src/Encode.kt": "package encode\n\nimport bundle.Encoder\n\nfun encode(encoder: Encoder) = 1\n" }, 1704126600)
    await syncAndWaitForBranches()
    await expect(step(page, "lane-encode").getByTestId("next-step")).toHaveText(/^Group \w{8} into lane-encode$/)

    const popover = await openSafePushWithKey(page, "lane-encode")
    const group = popover.getByTestId("safe-push-landing-needs").getByRole("button", { name: /^Group \w{8} into lane-encode$/ })
    await expect(group).toBeFocused()
    await runAndWaitForSync(page, () => group.click())
    // the commit is the branch's now: nothing is needed
    await expect(page.locator("[data-slot=toast]", { hasText: "Moved 1 commit to lane-encode" })).toBeVisible()
    await expect(step(page, "lane-encode")).not.toHaveAttribute("data-step", "needsBranch")
  })

  test(
    "should go from the Safe Push popover of a cycle to the row of the branch built on both, whose Safe Push lands both",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupRepo("landing_needs", { patronus: availableRobots() })
      await commitCycle(repo)
      await syncAndWaitForBranches()
      await expect(getRowWait(findBranchRow(page, "gauge"))).toHaveText("Lands with meter")

      const popover = await openSafePushWithKey(page, "gauge")
      const show = popover.getByTestId("safe-push-landing-needs").getByRole("button", { name: "Show meter" })
      await expect(show).toBeFocused()
      await show.click()
      // the row of meter starts it: nothing started on the way there
      await expect(safePushPopover(page)).toHaveCount(0)
      await expect(findBranchRow(page, "meter")).toBeFocused()
      expect((await repo.getPatronusLog()).starts).toEqual([])
      await page.keyboard.press("s")
      await expect(safePushPopover(page)).toHaveAttribute("aria-label", "Safe Push of meter")
      await runAndWaitForAnswer(page, "execute", () => popoverStart(page).click())
      await expectPatronusStarts(repo, [startRequest("meter")])
    },
  )

  test("should say that a branch lands with the branch built on both, whose pull request comes first, and go to its row from the status and from ⋯", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRepo("landing_needs", { patronus: availableRobots(), pullRequests: availablePullRequests() })
    await repo.setReviewAnswers({ answers: { meter: NOT_EVALUATED } })
    await commitCycle(repo)
    await syncAndWaitForBranches()
    // meter waits for the approvals of its code owners: no Safe Push of it starts now, so gauge offers none either
    await expect(step(page, "meter").getByTestId("next-step")).toHaveText("Create Pull Request…")
    const gauge = findBranchRow(page, "gauge")
    await expect(step(page, "gauge")).toHaveAttribute("data-step", "landsWith")
    await expect(getRowWait(gauge)).toHaveText("Lands with meter")
    await expect(step(page, "gauge").getByRole("button")).toHaveCount(0)
    await getRowWait(gauge).click()
    await expect(findBranchRow(page, "meter")).toBeFocused()

    await gauge.focus()
    await openContextMenu(page, gauge)
    await clickContextMenuItem(page, "Show meter")
    await expect(findBranchRow(page, "meter")).toBeFocused()
  })
})
