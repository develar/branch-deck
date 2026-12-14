import type { Locator, Page } from "@playwright/test"
// @spec openspec/specs/branch/branch-row/spec.md
import { hoverSubmenuTrigger } from "../fixtures/base-test"
import { test, expect } from "../fixtures/test-fixtures"
import { captureBranchTableSnapshot, captureContextMenuSnapshot } from "../helpers/aria-snapshot-helpers"
import {
  findBranchRow,
  getBranchCells,
  expandBranch,
  collapseBranch,
  verifyBranchState,
  verifyBranchStatus,
  bringUnderStillPointer,
  getMoreButton,
  getPushButton,
  getBranchCommitRow,
  verifyCommitCount,
  expectNothingToPush,
} from "../helpers/branch-helpers"
import { pressCopyKey, testContextMenuCopy, readClipboard } from "../helpers/clipboard-helpers"
import { boxOf } from "../helpers/header-helpers"
import { openBranchPreview } from "../helpers/review-status-helpers"
import { pressAndExpectReviewOpened } from "../helpers/review-window-helpers"
import { closeMenus, openContextMenu, openSubmenu } from "../helpers/selection-helpers"
import { reloadInLook } from "../helpers/settings-helpers"
import { emitTauriEvent, pushedRemote, runAndWaitForSync, syncFromMenu, waitForBranchSyncComplete, waitForTauriListener } from "../helpers/sync-helpers"
import type { TestRepositoryBuilder } from "../helpers/test-repository"
import { expectClosed, openTooltip } from "../helpers/wait-helpers"

test.describe("Branch Row Layout and Copy Functionality", () => {
  let repo: TestRepositoryBuilder

  test.beforeEach(async ({ setupRepo, syncAndWaitForBranches }) => {
    // Setup test repository with simple template
    repo = await setupRepo("simple")

    // Sync branches and wait for them to load
    await syncAndWaitForBranches()
  })

  test("should display correct branch row structure", async ({ page }) => {
    // Find the branch row
    const branchRow = findBranchRow(page, "test-branch")

    // Wait for the branch to finish syncing
    await waitForBranchSyncComplete(page, "test-branch")

    // Verify all columns are present
    const { branchName, status, actions } = getBranchCells(branchRow)

    await expect(branchName).toContainText("test-branch")
    await verifyCommitCount(branchRow, 1)
    await expect(status).toBeVisible()
    await verifyBranchStatus(branchRow, "not pushed")
    await expect(actions).toBeVisible()

    // no copy button holds a place in the actions: ⌘C and the menu copy the name
    await expect(getMoreButton(branchRow)).toBeVisible()
    await expect(actions.getByRole("button", { name: /^Copy/ })).toHaveCount(0)

    // Verify expand button is present
    const expandButton = branchName.locator("button").first()
    await expect(expandButton).toBeVisible()

    // The branch should be collapsed after sync (auto-expand is disabled)
    await verifyBranchState(branchRow, "closed")

    // Capture ARIA snapshot of standard (collapsed) branch row
    await captureBranchTableSnapshot(page, branchRow, "branch-row-standard")
  })

  test("should show expanded branch row with commits", async ({ page }) => {
    const branchRow = findBranchRow(page, "test-branch")

    await waitForBranchSyncComplete(page, "test-branch")

    // Manually expand the branch
    await expandBranch(page, branchRow)

    // Verify commits are visible in the expanded state
    const expandedRow = page.locator("tr").filter({ hasText: "foo" }).and(page.locator("tr:not([data-testid])"))
    await expect(expandedRow.first()).toBeVisible()

    // Capture ARIA snapshot of expanded branch row
    await captureBranchTableSnapshot(page, branchRow, "branch-row-expanded")

    // Test collapse/expand behavior
    await collapseBranch(page, branchRow)

    // Wait for content to be hidden
    await expect(expandedRow.first()).not.toBeVisible()

    // Expand again
    await expandBranch(page, branchRow)

    // Wait for content to be visible again
    await expect(expandedRow.first()).toBeVisible()
  })

  test("should display context menu with copy options", async ({ page }) => {
    const branchRow = findBranchRow(page, "test-branch")

    await waitForBranchSyncComplete(page, "test-branch")

    // Right-click to open context menu
    await openContextMenu(page, branchRow)

    // the menu by how often its actions are wanted: Safe Push first (no Patronus here: the push), the copies last
    await expect(page.getByRole("menuitem").first()).toHaveText(/^Push/)
    await captureContextMenuSnapshot(page, "branch-row-context-menu")

    // both copies in Copy ›
    await openSubmenu(page, "Copy")
    await expect(page.getByRole("menuitem", { name: "Copy Branch Name" })).toBeVisible()
    await expect(page.getByRole("menuitem", { name: "Copy Full Branch Name" })).toBeVisible()
  })

  test("should zoom the branch menu out as it closes, fade the commits of an expanded row in and show the tooltip as a chip in the classic look, none of it under reduced motion", async ({
    page,
  }) => {
    const branchRow = findBranchRow(page, "test-branch")
    await waitForBranchSyncComplete(page, "test-branch")
    await showEnterAnimations(page)
    // the animation of each menu as it starts to close
    await page.evaluate(() => {
      const target = window as unknown as { __closingAnimations: string[] }
      target.__closingAnimations = []
      new MutationObserver(records => {
        for (const record of records) {
          if (record.target instanceof Element && record.target.matches("[data-slot=context-menu-content][data-closed]")) {
            target.__closingAnimations.push(getComputedStyle(record.target).animationName)
          }
        }
      }).observe(document.body, { subtree: true, attributes: true, attributeFilter: ["data-closed"] })
    })
    const openAndClose = async () => {
      await openContextMenu(page, branchRow)
      await expect(page.getByRole("menu")).toBeVisible()
      await page.keyboard.press("Escape")
      await expectClosed(page.getByRole("menu"))
      return page.evaluate(() => (window as unknown as { __closingAnimations: string[] }).__closingAnimations)
    }

    // the menu zooms out as it closes
    expect(await openAndClose()).toEqual(["exit"])
    // the tooltip of the classic look: a chip in the foreground colour with its arrow, no border, zoomed in
    await expectTooltip(page, getMoreButton(branchRow), { anim: "enter", borderWidth: "0px", arrows: 1 })
    // the commits of an expanded row fade in
    await branchRow.click()
    const rail = page.locator(".bd-lane-rail").first()
    await expect(rail).toBeVisible()
    expect(await rail.evaluate(el => getComputedStyle(el).animationName)).toBe("enter")
    await branchRow.click()
    await expect(rail).toHaveCount(0)

    // the OS asks for reduced motion: the menu goes without its zoom, the commits come without their fade
    await page.emulateMedia({ reducedMotion: "reduce" })
    expect(await openAndClose()).toEqual(["exit", "none"])
    await branchRow.click()
    await expect(rail).toBeVisible()
    expect(await rail.evaluate(el => getComputedStyle(el).animationName)).toBe("none")
  })

  test("should open and close menus, tooltips, and expanded rows without animation in the IDE look", async ({ page, testStore }) => {
    await reloadInLook(page, testStore, "ide")
    const branchRow = findBranchRow(page, "test-branch")
    await waitForBranchSyncComplete(page, "test-branch")
    await showEnterAnimations(page)

    const expectInstantMenu = async (slot: string) => {
      const menu = page.locator(`[data-slot=${slot}]`)
      await expect(menu).toBeVisible()
      expect(await menu.evaluate(el => getComputedStyle(el).animationName)).toBe("none")
      await page.keyboard.press("Escape")
      await expect(menu).toHaveCount(0)
    }

    // the context menu and the more-actions dropdown menu open without their zoom and close at once
    await openContextMenu(page, branchRow)
    await expectInstantMenu("context-menu-content")
    const moreButton = getMoreButton(branchRow)
    await moreButton.click()
    await expectInstantMenu("dropdown-menu-content")

    // the commits of an expanded row come without a fade
    await branchRow.click()
    const rail = page.locator(".bd-lane-rail").first()
    await expect(rail).toBeVisible()
    expect(await rail.evaluate(el => getComputedStyle(el).animationName)).toBe("none")

    // under reduced motion the remaining CSS transitions drop to 0s
    await page.emulateMedia({ reducedMotion: "reduce" })
    expect(await moreButton.evaluate(el => getComputedStyle(el).transitionDuration)).toBe("0s")
  })

  test("should open the commits by the folder button in the classic look and by the branch icon that turns into a chevron in the IDE look", async ({ page, testStore }) => {
    const branchRow = findBranchRow(page, "test-branch")
    await waitForBranchSyncComplete(page, "test-branch")
    const commits = page.locator(".bd-lane-rail")
    const toggle = getBranchCells(branchRow).branchName.getByRole("button", { name: "Expand test-branch" })

    // the folder, closed until it opens the commits
    await expect(toggle.locator("svg.lucide-folder-closed")).toBeVisible()
    await toggle.click()
    await expect(commits).toBeVisible()
    await expect(getBranchCells(branchRow).branchName.getByRole("button", { name: "Collapse test-branch" }).locator("svg.lucide-folder-open")).toBeVisible()
    await collapseBranch(page, branchRow)
    await expect(commits).toHaveCount(0)

    // the branch icon of an IntelliJ tree row, a chevron under the pointer
    await reloadInLook(page, testStore, "ide")
    await waitForBranchSyncComplete(page, "test-branch")
    await expect(toggle.locator("svg.platform-icon-vcs")).toBeAttached()
    await expect(toggle.locator("svg.lucide-folder-closed")).toHaveCount(0)
    await toggle.click()
    await expect(commits).toBeVisible()
    await expect(getBranchCells(branchRow).branchName.getByRole("button", { name: "Collapse test-branch" }).locator("svg.lucide-chevron-right")).toBeVisible()
  })

  test("should show the icon of every item of the branch menu in the classic look and only those of the landmark actions in the IDE look", async ({ page, testStore }) => {
    const branchRow = findBranchRow(page, "test-branch")
    await waitForBranchSyncComplete(page, "test-branch")
    const item = (name: string) => page.getByRole("menuitem", { name, exact: true })

    await openContextMenu(page, branchRow)
    await expect(item("Rename…").locator("svg")).toHaveCount(1)
    await expect(item("Copy").locator("svg")).toHaveCount(2)
    await closeMenus(page)

    await reloadInLook(page, testStore, "ide")
    await waitForBranchSyncComplete(page, "test-branch")
    await openContextMenu(page, branchRow)
    // Push Branch is a landmark action; Rename… and the submenu Copy › show no icon
    await expect(page.getByRole("menuitem").first().locator("svg")).toHaveCount(1)
    await expect(item("Rename…").locator("svg")).toHaveCount(0)
    await expect(item("Copy").locator("svg")).toHaveCount(1)
  })

  test("should style tooltips as the native popover of IntelliJ in the IDE look", async ({ page, testStore }) => {
    await reloadInLook(page, testStore, "ide")
    const branchRow = findBranchRow(page, "test-branch")
    await waitForBranchSyncComplete(page, "test-branch")
    // the popover surface, a border, no arrow, and no enter/exit animation
    await expectTooltip(page, getMoreButton(branchRow), { anim: "none", borderWidth: "1px", arrows: 0 })
  })

  test("should copy branch name via context menu", async ({ page }) => {
    const branchRow = findBranchRow(page, "test-branch")

    await waitForBranchSyncComplete(page, "test-branch")

    // Test Copy Branch Name
    await openContextMenu(page, branchRow)
    await openSubmenu(page, "Copy")
    await testContextMenuCopy(page, "Copy Branch Name", "test-branch")

    // Test Copy Full Branch Name
    await openContextMenu(page, branchRow)
    await openSubmenu(page, "Copy")
    await testContextMenuCopy(page, "Copy Full Branch Name", /^[\w-]+\/virtual\/test-branch$/)
  })

  test("should copy the full branch name with ⌘C on the focused row, the key hint of Copy Full Branch Name", async ({ page }) => {
    const branchRow = findBranchRow(page, "test-branch")
    await waitForBranchSyncComplete(page, "test-branch")

    await openContextMenu(page, branchRow)
    await openSubmenu(page, "Copy")
    await expect(page.getByRole("menuitem", { name: "Copy Full Branch Name" }).locator("kbd")).not.toHaveCount(0)
    await closeMenus(page)

    await branchRow.focus()
    await pressCopyKey(page)
    await expect.poll(() => readClipboard(page)).toMatch(/^[\w-]+\/virtual\/test-branch$/)
  })

  test("should open the branch menu from the more actions button without toggling the row", async ({ page }) => {
    const branchRow = findBranchRow(page, "test-branch")
    await waitForBranchSyncComplete(page, "test-branch")

    await branchRow.getByRole("button", { name: "More actions for test-branch" }).click()
    // the menu of the right-click
    await expect(page.getByRole("menuitem", { name: "Rename…" })).toBeVisible()
    await openSubmenu(page, "Copy")
    await testContextMenuCopy(page, "Copy Branch Name", "test-branch")
    await expectClosed(page.getByRole("menu"))
    await verifyBranchState(branchRow, "closed")
  })

  test("should keep the focus in the menu of a right-click on the row that opened as the menu of its ⋯ closed", { tag: "@webkit" }, async ({ page }) => {
    const branchRow = findBranchRow(page, "test-branch")
    await waitForBranchSyncComplete(page, "test-branch")
    const row = (await branchRow.boundingBox())!
    const moreMenu = page.locator("[data-slot=dropdown-menu-content]")
    const rowMenu = page.locator("[data-slot=context-menu-content]")
    // the exit of the menu of "⋯" lasts until the test ends it: Base UI unmounts a popup once its finite animations
    // finished, so every right-click lands in the exit, as a quick one does by hand. A right-click left to the timing of
    // a 100 ms exit landed after its end under load (2026-10-30, gesture 2 of a full run), and that gesture plays no race
    await page.addStyleTag({
      content: "@keyframes bd-hold-exit { from { opacity: 1; } to { opacity: 0; } } [data-slot=dropdown-menu-content][data-closed] { animation: bd-hold-exit 600s !important; }",
    })
    const endExit = () => moreMenu.evaluate(menu => menu.getAnimations().forEach(animation => animation.finish()))
    const hasFocus = (menu: Locator) => menu.evaluate(element => element.contains(document.activeElement))
    // the menu of "⋯" gave the focus back to "⋯" from any menu at the end of its exit: the old code fails each gesture
    for (let gesture = 0; gesture < 2; gesture++) {
      await getMoreButton(branchRow).click()
      // a menu takes the focus a frame after it opened: one closed before that has none to give back, and plays no race
      await expect.poll(() => hasFocus(moreMenu), `gesture ${gesture + 1}`).toBe(true)
      await page.keyboard.press("Escape")
      await expect(moreMenu, `gesture ${gesture + 1}`).toHaveAttribute("data-closed")
      // the right-click within the exit of that menu: the menu of the row opens and takes the focus a frame after
      await page.mouse.click(row.x + 40, row.y + row.height / 2, { button: "right" })
      await expect(rowMenu).toBeVisible()
      await expect(moreMenu, `gesture ${gesture + 1}`).toHaveCount(1)
      await expect.poll(() => hasFocus(rowMenu), `gesture ${gesture + 1}`).toBe(true)
      // the menu of "⋯" ends its exit, giving the focus back to "⋯" only from itself: the keys stay the open menu's
      await endExit()
      await expect(moreMenu).toHaveCount(0)
      await page.keyboard.press("ArrowDown")
      await expect(rowMenu.getByRole("menuitem").first(), `gesture ${gesture + 1}`).toBeFocused()
      await page.keyboard.press("Escape")
      await expectClosed(rowMenu)
    }
  })

  test("should open the popups of a row from its first hover or focus, and the branch menu only from the row", async ({ page }) => {
    const branchRow = findBranchRow(page, "test-branch")
    await waitForBranchSyncComplete(page, "test-branch")
    // its first push shows once the facts of its landing came, and moves the status from under a pointer that came first
    await expect(getPushButton(branchRow)).toBeVisible()

    // the status text mounts its tooltip under the pointer: one hover opens it
    await branchRow.getByTestId("branch-status").hover()
    await expect(openTooltip(page)).toContainText("the push creates it")

    // "⋯" mounts its menu with the focus and keeps the focus: Enter opens the menu
    await getMoreButton(branchRow).focus()
    await expect(getMoreButton(branchRow)).toBeFocused()
    await page.keyboard.press("Enter")
    await expect(page.getByRole("menuitem", { name: "Rename…" })).toBeVisible()
    await closeMenus(page)

    // a commit under the row opens its own menu, not the branch's
    await expandBranch(page, branchRow)
    await openContextMenu(page, getBranchCommitRow(page, "test-branch", "foo"))
    await expect(page.getByRole("menu")).toBeVisible()
    await expect(page.getByRole("menuitem", { name: "Rename…" })).toHaveCount(0)
    await closeMenus(page)

    // the row opens the branch menu
    await openContextMenu(page, branchRow)
    await expect(page.getByRole("menuitem", { name: "Rename…" })).toBeVisible()
  })

  test("should keep the actions of the branch menu during a sync, the rewrites enabled", async ({ page }) => {
    const branchRow = findBranchRow(page, "test-branch")
    await waitForBranchSyncComplete(page, "test-branch")
    // a sync of the session that runs while the menu is open
    await repo.holdRemoteAnswers({ hold: ["sync"] })
    const syncButton = page.getByTestId("sync-button")
    await syncButton.click()
    await expect(syncButton).toHaveAttribute("aria-busy", "true")

    await openContextMenu(page, branchRow)
    // a rewrite goes to the session at once, named on the table the row shows
    await expect(page.getByRole("menuitem", { name: "Rename…" })).toBeEnabled()
    await expect(page.getByRole("menuitem", { name: "Move to…" })).toBeEnabled()
    // a review rewrites nothing: it opens during the sync
    await pressAndExpectReviewOpened(page, () => page.getByRole("menuitem", { name: "Review Changes" }).click(), 1)
    await repo.holdRemoteAnswers({ release: ["sync"] })
    await expect(syncButton).not.toHaveAttribute("aria-busy", "true")
  })

  test("should offer the menu of the row in the branch preview, and close the preview for a form of the row", async ({ page }) => {
    await waitForBranchSyncComplete(page, "test-branch")
    const preview = await openBranchPreview(page, "test-branch")
    await preview.getByRole("button", { name: "More actions for test-branch" }).click()
    // the items of the row's menu; M is no key of the preview: no hint
    const move = page.getByRole("menuitem", { name: "Move to…" })
    await expect(move).toBeVisible()
    await expect(move.locator("kbd")).toHaveCount(0)
    await page.getByRole("menuitem", { name: "Rename…" }).click()
    await expectClosed(preview)
    await expect(page.getByTestId("inline-rename-input")).toBeVisible()
  })

  test("should handle branch with commits state", async ({ page }) => {
    const branchRow = findBranchRow(page, "test-branch")

    await waitForBranchSyncComplete(page, "test-branch")

    // Check actions column: the push, the review button, and the branch menu ("Safe Push" only on Space)
    const { actions } = getBranchCells(branchRow)
    const buttons = actions.locator("button")
    await expect(buttons).toHaveCount(3)
    await expect(buttons.nth(1)).toHaveAccessibleName("Review Changes of test-branch")
    await expect(buttons.nth(2)).toHaveAccessibleName("More actions for test-branch")

    // Capture HTML snapshot of the branch row with commits state
    await captureBranchTableSnapshot(page, branchRow, "branch-with-commits-state")
  })

  test("should verify final branch state after all tests", async ({ page }) => {
    const branchRow = findBranchRow(page, "test-branch")

    await waitForBranchSyncComplete(page, "test-branch")

    // Verify the branch row is still functional
    await expect(branchRow).toBeVisible()

    // Verify we can still access the context menu
    await openContextMenu(page, branchRow)
    await expect(page.getByRole("menuitem", { name: "Rename…" })).toBeVisible()

    // Close context menu
    await page.keyboard.press("Escape")
  })
})

test.describe("Status of a pushed branch", () => {
  test("should show nothing in the Status cell of a branch up to date with its remote, which needs no action", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("simple", { syncOverrides: pushedRemote("test-branch") })
    await syncAndWaitForBranches()
    const row = findBranchRow(page, "test-branch")
    await verifyCommitCount(row, 1)
    // pushed, the remote as the branch: its preview says it, the cell is empty and the row offers no push
    const preview = await openBranchPreview(page, "test-branch")
    await expect(preview.getByTestId("branch-preview-status")).toHaveText("up to date")
    await page.keyboard.press("Space")
    await expectClosed(preview)
    await expect(getBranchCells(row).status.getByTestId("branch-status")).toHaveCount(0)
    await expect(row.getByTestId("branch-status-dot")).toHaveCount(0)
    await expectNothingToPush(row)
  })
})

test.describe("Hover over rows that move", () => {
  /** `trigger` under a still pointer (`bringUnderStillPointer`), its root mounted: Base UI's trigger, with its id */
  async function bringTriggerUnderStillPointer(page: Page, trigger: Locator): Promise<{ x: number; y: number }> {
    const point = await bringUnderStillPointer(page, trigger, findBranchRow(page, "docs"))
    await expect(trigger).toHaveAttribute("id", /^base-ui-/)
    return point
  }

  test(
    "should open no hover card or tooltip of a trigger that came under a still pointer, and open it at the next move",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      // docs, then auth and session stacked, none pushed: session's push button has its description, auth's status its tooltip
      await setupRepo("stacked_branches")
      await syncAndWaitForBranches()
      const push = getPushButton(findBranchRow(page, "session"))
      const description = page.getByTestId("push-description")
      // the trigger of the tooltip of auth's status: the text with its dot
      const status = findBranchRow(page, "auth").locator("[data-slot=tooltip-trigger]", { has: page.getByTestId("branch-status") })
      const tooltip = openTooltip(page).filter({ hasText: "The branch isn't on the remote yet: the push creates it." })

      // the delay of the hover runs out with the pointer still: the description, whose Enter pushed, stays closed
      const point = await bringTriggerUnderStillPointer(page, push)
      await page.clock.fastForward(1000)
      await expectClosed(description)
      // a move of a pixel over the button opens it after the delay
      await page.mouse.move(point.x + 1, point.y)
      await page.clock.fastForward(1000)
      await expect(description).toContainText("Push session Only")
      await page.mouse.move(640, 700)
      await expectClosed(description)

      // the same for the tooltip of a status
      const at = await bringTriggerUnderStillPointer(page, status)
      await page.clock.fastForward(1000)
      await expectClosed(tooltip)
      await page.mouse.move(at.x + 1, at.y)
      await page.clock.fastForward(1000)
      await expect(tooltip).toBeVisible()
    },
  )

  test(
    "should open no tooltip of a stack chip that slid into the place of a fixup badge under a still pointer, and open it at the next move",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      // a fixup of auth: its badge after the name of the root, before the chip of its stack
      const repo = await setupRepo("stacked_branches")
      const fixup = await repo.commit("fixup! (auth) Add auth module", { "auth-fix.js": "export const fix = 1\n" }, 1704128400)
      await syncAndWaitForBranches()
      const auth = findBranchRow(page, "auth")
      const badge = auth.getByTestId("branch-fixup-count")
      const chip = auth.getByTestId("stack-chip")
      const tooltip = openTooltip(page)
      await expect(badge).toBeVisible()
      // the pointer over the start of the badge, in the cell the chip shares with it
      const box = (await badge.boundingBox())!
      const point = { x: box.x + 4, y: box.y + box.height / 2 }
      const chipIsUnder = () => chip.evaluate((element, at) => element.contains(document.elementFromPoint(at.x, at.y)), point)
      await page.mouse.move(point.x, point.y)
      expect(await chipIsUnder()).toBe(false)

      // the fixup reworded in a terminal: the sync drops the badge, the chip slides into its place under the pointer
      await repo.reword(fixup, "(auth) Fix the auth module")
      await runAndWaitForSync(page, () => emitTauriEvent(page, "sync_branches"))
      await expect(badge).toHaveCount(0)
      await expect.poll(chipIsUnder).toBe(true)
      await page.mouse.move(point.x, point.y)
      // its root mounted at the pointer over it: another control than the badge, its tooltip stays closed
      await expect(chip).toHaveAttribute("id", /^base-ui-/)
      await page.clock.fastForward(1000)
      await expectClosed(tooltip)
      // a move of a pixel over the chip opens it after the delay
      await page.mouse.move(point.x + 1, point.y)
      await page.clock.fastForward(1000)
      await expect(tooltip).toContainText("auth")
    },
  )

  test(
    "should open no submenu of the row menu whose item came under a still pointer, and open it at the next move",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupRepo("stacked_branches")
      await syncAndWaitForBranches()
      const docs = findBranchRow(page, "docs")
      await getMoreButton(docs).click()
      const copy = page.getByRole("menuitem", { name: "Copy" })
      const submenu = page.getByRole("menu").filter({ has: page.getByRole("menuitem", { name: /^Copy Branch Name/ }) })
      await expect(copy).toBeVisible()
      // a branch that begins later comes on top: the rows and the menu under "⋯" of docs move down a row; the pointer
      // goes below Copy, where it will be
      const box = (await copy.boundingBox())!
      const rowHeight = (await docs.boundingBox())!.height
      const point = { x: box.x + box.width / 2, y: box.y + box.height / 2 + rowHeight }
      const copyIsUnder = () => copy.evaluate((element, at) => element.contains(document.elementFromPoint(at.x, at.y)), point)
      await page.mouse.move(point.x, point.y)
      expect(await copyIsUnder()).toBe(false)

      await repo.commit("(fresh) Add a fresh note", { "fresh.md": "fresh\n" }, 1704128400)
      await runAndWaitForSync(page, () => emitTauriEvent(page, "sync_branches"))
      await expect(findBranchRow(page, "fresh")).toBeVisible()
      await expect.poll(copyIsUnder).toBe(true)
      await page.mouse.move(point.x, point.y)
      // the item knows the pointer is over it, and the delay of its submenu runs out: the submenu stays closed
      await expect(copy).toHaveAttribute("data-highlighted", "")
      await page.clock.fastForward(1000)
      await expectClosed(submenu)
      // a move of a pixel over Copy opens it after the delay
      await page.mouse.move(point.x + 1, point.y)
      await page.clock.fastForward(1000)
      await expect(submenu).toBeVisible()
    },
  )
})

test.describe("Hover back over a trigger whose popup closed", () => {
  /**
   * Stands the page's time still, after a jump past the warm phase of the tooltips (an open at once): a closed popup
   * ends its exit at a frame (`requestAnimationFrame`), which a loaded machine paints late, so it stays meanwhile
   */
  async function standStill(page: Page): Promise<void> {
    await page.clock.pauseAt((await page.evaluate(() => Date.now())) + 1000)
  }

  /**
   * The frames run, the delay of the trigger's hover (100 ms of a submenu, 500 of a tooltip or a hover card) still to
   * come: the closed `popup` ends its exit and goes. Then the delay runs out, and the time runs again
   */
  async function goesThenDelayRunsOut(page: Page, popup: Locator): Promise<void> {
    await page.clock.runFor(50)
    await expectClosed(popup)
    await page.clock.runFor(1000)
    await page.clock.resume()
  }

  test(
    "should open the tooltip and the hover card whose trigger the pointer came back to while the popup the hidden view closed still went",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      // auth and session stacked, neither pushed: auth's status has its tooltip, session's push its description
      await setupRepo("stacked_branches")
      await syncAndWaitForBranches()
      const status = findBranchRow(page, "auth").getByTestId("branch-status")
      const tooltip = page.getByRole("tooltip").filter({ hasText: "The branch isn't on the remote yet: the push creates it." })
      const push = getPushButton(findBranchRow(page, "session"))
      const description = page.getByTestId("push-description")
      const landing = page.getByTestId("landing-view")
      const open = page.locator("[data-open]")
      const closed = page.locator("[data-closed]")
      // ⌘3 with the popup open, the pointer to the canvas, ⌘1: the view closed the popup as it hid
      // (`useCloseWhenViewHides`), and the trigger heard no pointer leave it; the closed popup stays until the view shows
      const hideAndShow = async () => {
        await emitTauriEvent(page, "show_landing")
        await expect(landing).toBeVisible()
        await page.mouse.move(640, 700)
        await standStill(page)
        await emitTauriEvent(page, "show_branches")
        await expect(landing).toBeHidden()
      }
      await waitForTauriListener(page, "show_landing")
      // the first pushes come with their rows: the session answers what git tells of a repository on no service with
      // them (late-facts.spec.ts), so no track that comes after moves the Status column from under the pointer
      await expect(push).toBeVisible()

      // the pointer back over the status before the closed tooltip went: the tooltip opens after the delay of its hover
      // (Base UI 1.9 cleared the delay as the closed tooltip went, and only the next move opened it: the patch of
      // `pnpm-workspace.yaml`)
      await status.hover()
      await expect(tooltip.and(open)).toBeVisible()
      await hideAndShow()
      await status.hover()
      await goesThenDelayRunsOut(page, tooltip.and(closed))
      await expect(tooltip.and(open)).toBeVisible()
      await page.mouse.move(640, 700)
      await expectClosed(tooltip)

      // the same for the description of the push, a hover card
      await push.hover()
      await expect(description.and(open)).toContainText("Push session Only")
      await hideAndShow()
      await push.hover()
      await goesThenDelayRunsOut(page, description.and(closed))
      await expect(description.and(open)).toContainText("Push session Only")
    },
  )

  test(
    "should open the submenu of the row menu whose item the pointer came back to while the submenu a press closed still went",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await setupRepo("stacked_branches")
      await syncAndWaitForBranches()
      const docs = findBranchRow(page, "docs")
      // the IDE look closes menus without animation, the classic look with its zoom: a synthetic exit animation of the
      // submenu keeps the test of Base UI's delayed-unmount reopen patch the same in both
      await page.addStyleTag({
        content:
          "@keyframes bd-hold-exit { from { opacity: 1; } to { opacity: 0; } } [data-slot=context-menu-sub-content][data-closed] { animation: bd-hold-exit 100ms !important; }",
      })
      const submenu = page.getByRole("menu").filter({ has: page.getByRole("menuitem", { name: /^Copy Branch Name/ }) })
      const closed = submenu.and(page.locator("[data-closed]"))
      await openContextMenu(page, docs)
      await openSubmenu(page, "Copy")
      // Copy Branch Name closes both menus (its copy: "should copy branch name via context menu"); the row menu again, the
      // pointer back over Copy before the closed submenu went: the submenu opens after the delay of its hover
      await standStill(page)
      await page.getByRole("menuitem", { name: /^Copy Branch Name/ }).click()
      await expect(closed).toBeAttached()
      await openContextMenu(page, docs)
      // onto Copy without the open its delay holds: the time stands still
      await hoverSubmenuTrigger(page.getByRole("menuitem", { name: "Copy", exact: true }))
      await goesThenDelayRunsOut(page, closed)
      await expect(submenu.and(page.locator("[data-open]"))).toBeVisible()
    },
  )
})

test.describe("The room of the branch view", () => {
  test(
    "should say with children after the count of Push with Children while the branch view is at least 56rem wide, and only the count below",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      // auth on the remote, the branches stacked on it not: its push is Push with Children
      await setupRepo("stacked_branches", { syncOverrides: pushedRemote("auth") })
      await syncAndWaitForBranches()
      const push = getPushButton(findBranchRow(page, "auth"))
      await expect(push).toHaveAccessibleName("Push with Children (3 branches)")
      const view = page.getByTestId("branch-view")
      // the width of the window whose branch view is 56rem (896px) wide: the page around the view keeps its margins
      const { height, width } = page.viewportSize()!
      const fits = 56 * 16 + width - (await boxOf(view)).width
      await page.setViewportSize({ width: fits, height })
      await expect.poll(async () => (await boxOf(view)).width).toBe(56 * 16)
      await expect(push).toHaveText(/^\s*3\s*with children\s*$/, { useInnerText: true })

      // a pixel narrower, the words go and the count stays; the name says the same
      await page.setViewportSize({ width: fits - 1, height })
      await expect(push).toHaveText(/^\s*3\s*$/, { useInnerText: true })
      await expect(push).toHaveAccessibleName("Push with Children (3 branches)")

      // as wide again, they are back
      await page.setViewportSize({ width: fits, height })
      await expect(push).toHaveText(/^\s*3\s*with children\s*$/, { useInnerText: true })
    },
  )
})

test.describe("A branch menu that changes while it shows", () => {
  /** The menu of JIRA-456 (`issue_links`: three commits, none pushed) with "Copy ›" open, the pointer on Copy; no conflict yet */
  async function openCopy(page: Page) {
    await openContextMenu(page, findBranchRow(page, "JIRA-456"))
    await openSubmenu(page, "Copy")
    const copy = page.getByRole("menuitem", { name: "Copy", exact: true })
    const fix = page.getByRole("menuitem", { name: "Fix Conflict…" })
    await expect(fix).toHaveCount(0)
    return { copy, copyName: page.getByRole("menuitem", { name: "Copy Branch Name" }), fix, menu: page.getByRole("menu").filter({ has: copy }) }
  }

  test("should keep the items of an open menu in their places as a sync finds a conflict, and lead with Fix Conflict… at the next open", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRepo("issue_links")
    await syncAndWaitForBranches()
    const { copy, copyName, fix, menu } = await openCopy(page)
    // the pointer on the items of Copy, as on its way to a click
    await copyName.hover()
    await expect(copyName).toHaveAttribute("data-highlighted")
    const items = await menu.getByRole("menuitem").allTextContents()
    const copyAt = items.indexOf("Copy")

    // behind the app's back, a commit of JIRA-456 that needs a commit of another branch, then the sync: the branch
    // conflicts, the row says it, and the open menu shows what it showed, Copy open under the pointer
    await repo.commit("(pool) Add the pool config", { "pool.cfg": "size=10\n" }, 1704182400)
    await repo.commit("(JIRA-456) Raise the pool size", { "pool.cfg": "size=50\n" }, 1704182460)
    await syncFromMenu(page)
    await expect(findBranchRow(page, "JIRA-456").getByTestId("branch-status")).toHaveText("merge conflict")
    // each item in its place, as it is now (the push of a branch that conflicts has no count): Copy where it was
    const now = await menu.getByRole("menuitem").allTextContents()
    expect([now.length, now.indexOf("Copy")]).toEqual([items.length, copyAt])
    await expect(fix).toHaveCount(0)
    await expect(copy).toHaveAttribute("aria-expanded", "true")
    await testContextMenuCopy(page, "Copy Branch Name", "JIRA-456")

    // the next open leads with the fix
    await openContextMenu(page, findBranchRow(page, "JIRA-456"))
    await expect(page.getByRole("menu").getByRole("menuitem").first()).toHaveText(/^Fix Conflict…/)
  })

  /**
   * "Copy ›" open with the pointer resting on Copy at the end of a menu that scrolls (a low window), then a scroll of
   * the menu by the wheel of a little more than half an item: Copy goes down from under the still pointer, which rests
   * on the item above it now. The browser tells Copy that the pointer left and that item that it came, at the same
   * position; the submenu stays open. Returns where the pointer rests
   */
  async function moveCopyFromUnderThePointer(page: Page) {
    await page.setViewportSize({ width: page.viewportSize()!.width, height: 360 })
    await openContextMenu(page, findBranchRow(page, "JIRA-456"))
    const menu = page.getByRole("menu")
    const end = await menu.evaluate(element => {
      element.scrollTo(0, element.scrollHeight)
      return element.scrollTop
    })
    expect(end).toBeGreaterThan(0)
    await openSubmenu(page, "Copy")
    const copy = page.getByRole("menuitem", { name: "Copy", exact: true })
    const box = await boxOf(copy)
    const point = { x: box.x + box.width / 2, y: box.y + box.height / 2 }
    await page.mouse.move(point.x, point.y)
    await page.mouse.wheel(0, -Math.ceil(box.height * 0.6))
    await expect.poll(() => menu.first().evaluate(element => element.scrollTop)).toBeLessThan(end)
    await expect.poll(() => copy.evaluate(element => element.matches(":hover"))).toBe(false)
    await expect(copy).toHaveAttribute("aria-expanded", "true")
    return { copy, copyName: page.getByRole("menuitem", { name: "Copy Branch Name" }), point }
  }

  test(
    "should keep its open submenu when a scroll moves its item from under a still pointer, until the pointer moves away",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await setupRepo("issue_links")
      await syncAndWaitForBranches()
      const { copy, point } = await moveCopyFromUnderThePointer(page)
      // a move away from the submenu, over the item now under the pointer: the pointer left Copy, the submenu closes
      await page.mouse.move(point.x - 20, point.y)
      await expect(copy).toHaveAttribute("aria-expanded", "false")
    },
  )

  test(
    "should keep its open submenu when a scroll moves its item from under a still pointer, and a move into it",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await setupRepo("issue_links")
      await syncAndWaitForBranches()
      const { copy, copyName } = await moveCopyFromUnderThePointer(page)
      // the move into the submenu keeps it, and its item takes the pointer
      await copyName.hover()
      await expect(copyName).toHaveAttribute("data-highlighted")
      await expect(copy).toHaveAttribute("aria-expanded", "true")
    },
  )
})

/** The tooltip of `trigger` on hover: no enter/exit animation, the popover surface or the chip, its border and its arrows */
/**
 * The harness keeps every zoom and fade in off (`tests/e2e/fixtures/base-test.ts`), so a popup is in place from its first
 * frame: a test of the motion of a look turns them back on in its page
 */
async function showEnterAnimations(page: Page): Promise<void> {
  await page.evaluate(() => {
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter(sheet => ![...sheet.cssRules].some(rule => rule.cssText.includes("animate-in")))
  })
}

async function expectTooltip(page: Page, trigger: Locator, look: { anim: string; borderWidth: string; arrows: number }): Promise<void> {
  await page.mouse.move(0, 0)
  await trigger.hover()
  const tooltip = page.locator("[data-slot=tooltip-content][data-open]")
  await expect(tooltip).toBeVisible()
  expect(
    await tooltip.evaluate(el => {
      const style = getComputedStyle(el)
      return {
        anim: style.animationName,
        borderWidth: style.borderTopWidth,
        // the arrow of the classic chip is in the popup of every look, hidden in the IDE look
        arrows: [...el.querySelectorAll("[data-side]")].filter(arrow => getComputedStyle(arrow).display !== "none").length,
      }
    }),
  ).toEqual(look)
  await page.mouse.move(0, 0)
  // closed, its exit (the zoom out of the classic chip) still running or not
  await expectClosed(page.locator("[data-slot=tooltip-content]"))
}

test.describe("Issue family", () => {
  test("should line the name of an issue row up with the branch names, its members one step in, in the classic look", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("issue_family", { initialStoreValues: { appSettings: { look: "classic" } } })
    await syncAndWaitForBranches()
    await expectFamilyNamesInLine(page, "classic")
  })

  test("should line the name of an issue row up with the branch names, its members one step in, in the ide look", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("issue_family", { initialStoreValues: { appSettings: { look: "ide" } } })
    await syncAndWaitForBranches()
    await expectFamilyNamesInLine(page, "ide")
  })
})

/**
 * ABC-7 has no branch of its own: an issue row heads parser and lexer; cli-docs is under the issue branch ABC-8. The name
 * of the issue row stands at the name of ABC-8, a member one `--bd-family-step` further in
 */
async function expectFamilyNamesInLine(page: Page, look: "classic" | "ide"): Promise<void> {
  await expect(page.locator("html")).toHaveAttribute("data-look", look)
  const nameX = async (row: Locator, name: string) => (await boxOf(row.getByText(name, { exact: true }))).x
  const issueName = await nameX(page.getByTestId("issue-family-row"), "ABC-7")
  const issueBranch = await nameX(findBranchRow(page, "ABC-8"), "ABC-8")
  const step = await page.evaluate(() => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--bd-family-step")) * 16)
  expect(Math.abs(issueName - issueBranch)).toBeLessThanOrEqual(0.5)
  for (const [member, under] of [
    ["parser", issueName],
    ["lexer", issueName],
    ["cli-docs", issueBranch],
  ] as const) {
    expect(Math.abs((await nameX(findBranchRow(page, member), member)) - (under + step)), member).toBeLessThanOrEqual(0.5)
  }
}
