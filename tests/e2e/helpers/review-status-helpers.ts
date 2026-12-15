import type { Locator, Page } from "@playwright/test"
import { expect } from "../fixtures/test-fixtures"
import { findBranchRow, pushFromRowMenu } from "./branch-helpers"
import { expectPushedToast } from "./push-helpers"
import { runAndWaitForAnswer } from "./sync-helpers"
import { expectClosed } from "./wait-helpers"

/** The commit the review took (a robot's source, a pull request's head) that the local branch no longer is at */
export const EARLIER_COMMIT = "0123456789abcdef0123456789abcdef01234567"

/**
 * Pushes the branch to the remote of the repository with the push of its row's menu and waits for its answer
 * (`execute`). The menu, not the push button: the first push of a branch whose landing pushes it has no button on the
 * row (`PushSlot`, `domain_policy::push_slot`).
 */
export async function pushBranchFromRow(page: Page, branchName: string): Promise<void> {
  await runAndWaitForAnswer(page, "execute", () => pushFromRowMenu(page, branchName))
  await expectPushedToast(page, branchName)
  // a branch with a push button on the row shows the progress, then the result, in its description until Escape or a
  // click elsewhere; left open, it competes with the next hover of a review chip
  await page.keyboard.press("Escape")
  await expectClosed(page.getByTestId("push-description"))
  await page.mouse.move(0, 0)
}

/**
 * Hovers a status chip (pull request, Patronus robot) and returns its details popover. The row hover gives the text of
 * a finished robot in the Safe Push slot to "Safe Push…": its shield, the chip now, moves from under the pointer, so it
 * is hovered once more.
 */
export async function hoverStatusChip(page: Page, chip: Locator, popoverTestId: string): Promise<Locator> {
  await chip.hover()
  await chip.hover()
  const popover = page.getByTestId(popoverTestId)
  await expect(popover).toBeVisible()
  return popover
}

/**
 * Clicks a status chip that opens its item a second after its hover opened (`hoverStatusChip`), later than the 500 ms
 * within which Base UI would pin the details: they stay open, as the pointer does (`HoverDescription`)
 */
export async function clickStatusChipAfterHover(page: Page, chip: Locator, popoverTestId: string): Promise<void> {
  const popover = await hoverStatusChip(page, chip, popoverTestId)
  await page.clock.fastForward(1000)
  await chip.click()
  await expect(popover).toHaveAttribute("data-open", "")
}

/** Clicks the landing indicator of the header and returns the overview in Landing → Now */
export async function openLandingOverview(page: Page): Promise<Locator> {
  await page.getByTestId("landing-indicator").click()
  const overview = page.getByTestId("landing-overview")
  await expect(overview).toBeVisible()
  await expect(page.getByTestId("landing-view")).toHaveAttribute("data-section", "now")
  return overview
}

/** Leaves Landing for the branches by Branches of the switcher */
export async function leaveLandingOverview(page: Page): Promise<void> {
  await page.getByTestId("main-view-branches").click()
  await expect(page.getByTestId("landing-view")).toBeHidden()
}

/** The row of `name` in the landing overview: a branch, the root of a stack */
export function landingRow(overview: Locator, name: string): Locator {
  return overview.locator(`[data-testid="landing-row"][data-branch-name="${name}"]`)
}

/**
 * Opens the preview of a branch with Space; its keys work once its body has the focus. A menu whose item opened a
 * dialog closes as it does, and its keys stay its own until its exit ended: it is closed first
 */
export async function openBranchPreview(page: Page, branchName: string): Promise<Locator> {
  await expectClosed(page.getByRole("menu"))
  await findBranchRow(page, branchName).hover()
  await page.keyboard.press("Space")
  const preview = page.getByTestId("branch-preview")
  await expect(preview.getByTestId("branch-preview-body")).toBeFocused()
  return preview
}

/** Closes the preview with Space and opens the one of another branch */
export async function switchBranchPreview(page: Page, preview: Locator, branchName: string): Promise<void> {
  await page.keyboard.press("Space")
  await expectClosed(preview)
  await findBranchRow(page, branchName).hover()
  await page.keyboard.press("Space")
  await expect(preview.getByRole("heading")).toHaveText(branchName)
}
