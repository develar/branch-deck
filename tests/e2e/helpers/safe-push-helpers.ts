import type { Locator, Page } from "@playwright/test"
import type { PatronusStartOptions } from "../../../src/lib/bindings"
import { expect } from "../fixtures/test-fixtures"
import { findBranchRow } from "./branch-helpers"
import { openBranchPreview } from "./review-status-helpers"
import { closeMenus, openSubmenu } from "./selection-helpers"
import { runAndWaitForAnswer } from "./sync-helpers"
import { closeToast } from "./toast-helpers"
import { animationsEnded, expectClosed, recordCommand, waitForStepFacts, openTooltip } from "./wait-helpers"

/** The merge profiles of master without any: a start runs the default checks */
export const DEFAULT_CHECKS_ONLY: PatronusStartOptions = { targetBranch: "master", supported: true, profiles: [], emergencyProfiles: [] }

/** The popover of a start (`SafePushPopover`): it opens at the slot of the row, or of the island header */
export function safePushPopover(page: Page): Locator {
  return page.getByTestId("safe-push-popover")
}

/** The start button of the popover ("Safe Push", "Dry Run", "Safe Push Without Review") */
export function popoverStart(page: Page): Locator {
  return safePushPopover(page).getByTestId("safe-push-start")
}

/** The Safe Push button of the row's slot ("Safe Push", "Safe Push · 3"; "Checking…", "45%" (named "Pushing 45%"), "Starting…" while it starts) */
export function slotSafePush(page: Page, branchName: string): Locator {
  return findBranchRow(page, branchName).getByTestId("safe-push-button")
}

/**
 * S on the row: the popover of its Safe Push, never a start by itself. Pressed once the facts of its step are in, so the
 * popover it returns says what the start does as it stays, and Enter starts the robot at once; before them the popover
 * waits for them (`expectSafePushWaitingOnS`)
 */
export async function openSafePushWithKey(page: Page, branchName: string): Promise<Locator> {
  const row = findBranchRow(page, branchName)
  await waitForStepFacts(row.getByTestId("next-step-slot"))
  await expect(row.getByTestId("next-step-slot")).not.toHaveAttribute("data-step", "pending")
  await row.focus()
  await page.keyboard.press("s")
  const popover = safePushPopover(page)
  await expect(popover).toBeVisible()
  return popover
}

/**
 * S on the row while its step waits for a fact ("Checking…"): the popover of its Safe Push opens at once, saying what the
 * start waits for (`what`) on a line of its own above its buttons, its start disabled, its Dry Run as `dryRun` (held
 * back only by a fact a Dry Run needs too), nothing started; Escape closes it
 */
export async function expectSafePushWaitingOnS(page: Page, branchName: string, what: string, dryRun: "enabled" | "disabled"): Promise<void> {
  await findBranchRow(page, branchName).focus()
  await page.keyboard.press("s")
  const status = safePushPopover(page).getByTestId("safe-push-status")
  await expect(status).toHaveText(what)
  await expect(status).toHaveAttribute("data-kind", "wait")
  await expect(popoverStart(page)).toBeDisabled()
  await expect(popoverDryRun(page)).toBeEnabled({ enabled: dryRun === "enabled" })
  await expectStatusAboveOneRowOfButtons(page)
  await page.keyboard.press("Escape")
  await expectClosed(safePushPopover(page))
}

/** Dry Run of the popover of a Safe Push */
export function popoverDryRun(page: Page): Locator {
  return safePushPopover(page).getByTestId("safe-push-dry-run")
}

/**
 * The status of the popover (a wait, a refusal) is a line of its own above its buttons, which stand in one row: Dry Run,
 * Cancel and the start at one height
 */
export async function expectStatusAboveOneRowOfButtons(page: Page): Promise<void> {
  const status = await safePushPopover(page).getByTestId("safe-push-status").boundingBox()
  const buttons = await Promise.all([popoverDryRun(page), safePushPopover(page).getByRole("button", { name: "Cancel" }), popoverStart(page)].map(button => button.boundingBox()))
  const [dryRun, cancel, start] = buttons.map(box => box!)
  expect(status!.y + status!.height).toBeLessThanOrEqual(start!.y)
  expect({ dryRun: dryRun!.y, cancel: cancel!.y }).toEqual({ dryRun: start!.y, cancel: start!.y })
}

/** "Safe Push With Profile…" of the branch menu: the popover, its profile to choose; once the facts of its step are in */
export async function openSafePushWithProfile(page: Page, branchName: string): Promise<Locator> {
  await waitForStepFacts(findBranchRow(page, branchName).getByTestId("next-step-slot"))
  await expect(findBranchRow(page, branchName).getByTestId("next-step-slot")).not.toHaveAttribute("data-step", "pending")
  await findBranchRow(page, branchName).click({ button: "right" })
  await openSubmenu(page, "Patronus")
  await page.getByRole("menuitem", { name: "Safe Push With Profile…" }).click()
  const popover = safePushPopover(page)
  await expect(popover).toBeVisible()
  return popover
}

/** Chooses a merge profile in the popover's Select */
export async function chooseProfile(page: Page, name: string): Promise<void> {
  await safePushPopover(page).getByTestId("safe-push-profile").click()
  await page.getByRole("option", { name, exact: true }).click()
}

/** Closes the sticky error toast of a start Patronus refused: it covers no menu of the next surface */
export async function closeRefusal(page: Page): Promise<void> {
  await closeToast(page.locator("[data-slot=toast]", { hasText: "Cannot start the Safe Push" }))
}

/** The rows the path to the root is drawn through (`stack-path-lanes`) */
export async function pathRows(page: Page): Promise<string[]> {
  return page
    .getByTestId("branch-row")
    .evaluateAll(rows => rows.filter(row => row.querySelector("[data-testid=stack-path-lanes]") !== null).map(row => row.getAttribute("data-branch-name") ?? ""))
}

/**
 * The popover settles at `slot`, above or below it: the slide of its opening moves it (a canceled one ends it too), and
 * so does a line that arrives later (the trial build alone): above the slot it grows upwards a frame after it grew
 */
export async function expectPopoverAtSlot(popover: Locator, slot: Locator): Promise<void> {
  await expect
    .poll(async () => {
      await animationsEnded(popover)
      // both at once: under load each read of the page is a round trip of 100-250 ms
      const [popoverBox, slotBox] = await Promise.all([popover.boundingBox(), slot.boundingBox()])
      const box = popoverBox!
      const anchor = slotBox!
      return Math.min(Math.abs(box.y - (anchor.y + anchor.height)), Math.abs(box.y + box.height - anchor.y))
    })
    .toBeLessThan(24)
}

/**
 * The popover of a Safe Push without review, opened from the pull request dialog: no profile chosen for the user, the
 * approvals of `groups` it goes without named
 */
export async function expectPopoverWithoutReview(page: Page, groups: string): Promise<Locator> {
  const popover = safePushPopover(page)
  await expect(popover).toHaveAttribute("data-decision", "choose")
  await expect(popover.getByTestId("safe-push-status")).toHaveText("Choose the profile that skips the code-owner review")
  await expect(popover.getByTestId("safe-push-review")).toHaveText(`Starts without the approvals of ${groups}: the profile you choose has to skip the code-owner review.`)
  return popover
}

/**
 * A branch a merged Safe Push landed (`reason`: "Landed in master with oauth"): its menu disables Safe Push, Dry Run and
 * Push, each saying why (the push that nothing of it is left to push), and S on the row says it and opens nothing
 */
export async function expectLandedActions(page: Page, branchName: string, reason: string): Promise<void> {
  const row = findBranchRow(page, branchName)
  await row.click({ button: "right" })
  await expectDisabledItems(page, [
    // "Safe Push · 2" while a branch it is built on has commits after the landed ones
    [/^Safe Push( · \d+)? S/, reason],
    [/^Push Branch P$/, `${reason}: nothing of it is left to push`],
  ])
  await openSubmenu(page, "Patronus")
  await expectDisabledItems(page, [[/^Dry Run/, reason]])
  await closeMenus(page)
  await row.focus()
  await page.keyboard.press("s")
  await expect(page.locator("[data-slot=toast]", { hasText: `Safe Push of ${branchName}` }).locator("[data-slot=toast-description]")).toHaveText(reason)
  await expectClosed(safePushPopover(page))
}

/**
 * Each item of the open menu, by its name (a string is the exact name), is disabled and says why on hover: the reason
 * in its tooltip
 */
export async function expectDisabledItems(page: Page, items: readonly (readonly [string | RegExp, string])[]): Promise<void> {
  for (const [name, expected] of items) {
    const item = page.getByRole("menuitem", typeof name === "string" ? { name, exact: true } : { name })
    await expect(item).toHaveAttribute("aria-disabled", "true")
    await item.hover()
    // the description of the item before may still be fading out
    await expect(openTooltip(page).filter({ hasText: expected }).last()).toHaveText(expected)
  }
}

/**
 * Presses the start `label` ("Push to master", "Merge #7") in the footer of the preview of `branchName`: the start is
 * the row's, so the preview closes for its popover at the slot of the row
 */
export async function startFromPreviewFooter(page: Page, branchName: string, label: string): Promise<void> {
  const preview = await openBranchPreview(page, branchName)
  await preview.getByRole("button", { name: `S ${label}` }).click()
  await expectClosed(preview)
}

/**
 * Start Anyway of the open Safe Push popover of `branchName`: the start runs with the overrides of what refused it,
 * `allow` among those its intent carries, and says it started
 */
export async function startAnyway(page: Page, branchName: string, allow: Record<string, boolean>): Promise<void> {
  const starts = await recordCommand(page, "execute")
  await expect(popoverStart(page)).toHaveText("Start Anyway")
  await runAndWaitForAnswer(page, "execute", () => popoverStart(page).click())
  await expect(page.locator("[data-slot=toast]", { hasText: "Safe Push started" })).toBeVisible()
  expect(starts).toEqual([expect.objectContaining({ intent: expect.objectContaining({ subject: { kind: "branch", name: branchName }, allow: expect.objectContaining(allow) }) })])
}

/**
 * Start Anyway of the "⋯" of the open popover of a start that waits for the landing of what it needs (`subject`, "flow",
 * "the whole lane-run stack"), once the plan of the start loaded: its start, past the wait, and the toast that it started
 */
export async function startAnywayFromMore(page: Page, popover: Locator, subject: string): Promise<void> {
  await popover.getByRole("button", { name: `More actions for the Safe Push of ${subject}` }).click()
  const startAnyway = page.getByRole("menuitem", { name: "Start Anyway" })
  await expect(startAnyway).toBeEnabled()
  await runAndWaitForAnswer(page, "execute", () => startAnyway.click())
  await expect(page.locator("[data-slot=toast]", { hasText: "Safe Push started" })).toBeVisible()
}
