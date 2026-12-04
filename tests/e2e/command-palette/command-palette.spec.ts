// @spec openspec/specs/repository/command-palette/spec.md
import type { Page } from "@playwright/test"
import { expect, test, testWithIssueLinks } from "../fixtures/test-fixtures"
import { activityPanel, pressAndExpectActivityOpened } from "../helpers/activity-helpers"
import { branchTree, collapseBranch, findBranchRow, getPushButton, getStackChip, verifyBranchState } from "../helpers/branch-helpers"
import { openPalette, palette, runByKeyboard, search } from "../helpers/command-palette-helpers"
import { header } from "../helpers/header-helpers"
import { getOpenedUrls } from "../helpers/pull-request-helpers"
import { pressAndExpectReviewOpened } from "../helpers/review-window-helpers"
import { openContextMenu, openSubmenu } from "../helpers/selection-helpers"
import { pressAndExpectSettingsOpened } from "../helpers/settings-helpers"
import { getOpenedSubWindows } from "../helpers/sub-window-helpers"
import { runAndWaitForSync, runAndWaitForUpdate, syncFromMenu } from "../helpers/sync-helpers"
import { openMainMenuView, TITLE_BARS, useTitleBar, windowCalls } from "../helpers/title-bar-helpers"
import { recordCommand, expectClosed } from "../helpers/wait-helpers"

// `issue_links`: 7 branches, ABC-123 and JIRA-456 among them; `behind_upstream`: master is behind origin/master

testWithIssueLinks.describe("Command palette", () => {
  testWithIssueLinks("should open from ⌘K of the native menu, list every source and give the focus back on Escape", async ({ page }) => {
    const row = findBranchRow(page, "ABC-123")
    await row.focus()
    await expect(row).toBeFocused()
    await openPalette(page)
    // the window comes to the front: ⌘K of a sub-window opens the palette of the main window
    await expect.poll(() => windowCalls(page)).toContain("set_focus")
    // the actions of the focused branch, named by it, between the commands of the app and the branches
    await expect(palette(page).getByRole("listbox").getByRole("group")).toHaveText([/^Views/, /^Activity/, /^Commands/, /^ABC-123/, /^Branches/])
    // the key of a command of the window, none for the others
    await expect(
      palette(page)
        .getByRole("option", { name: /Sync Branches/ })
        .locator("[data-slot=kbd]"),
    ).toHaveText(["Ctrl", "R"])
    await expect(palette(page).getByRole("option", { name: "Go to ABC-123" }).locator("[data-slot=kbd]")).toHaveCount(0)
    await expect(palette(page).getByRole("option", { name: "Go to ABC-123" })).toBeVisible()

    await page.keyboard.press("Escape")
    await expectClosed(palette(page))
    await expect(row).toBeFocused()
  })

  testWithIssueLinks("should go to a branch: the row expanded, selected and focused", async ({ page }) => {
    const row = findBranchRow(page, "JIRA-456")
    await collapseBranch(page, row)
    await openPalette(page)
    await runByKeyboard(page, "jira-4", "Go to JIRA-456")
    await verifyBranchState(row, "open")
    await expect(row).toHaveAttribute("data-selected", "true")
    await expect(row).toBeFocused()
  })

  testWithIssueLinks("should show the branches view", async ({ page }) => {
    await openPalette(page)
    await runByKeyboard(page, "branches", "Branches")
    await expect(findBranchRow(page, "ABC-123")).toBeVisible()
  })

  testWithIssueLinks("should open the Activity panel with the focus in it from the keyboard, and the Activity window by a click", async ({ page }) => {
    await openPalette(page)
    await runByKeyboard(page, "activity panel", "Activity Panel")
    await expect(activityPanel(page).getByTestId("activity-list")).toBeFocused()

    await openPalette(page)
    const count = (await getOpenedSubWindows(page)).length
    // the palette runs the command it was given once its exit ended
    const opened = await pressAndExpectActivityOpened(page, () => palette(page).getByRole("option", { name: "Activity Window" }).click(), count)
    await expectClosed(palette(page))
    expect(opened.data.kind).toBeNull()
    // the log shows in one place
    await expect(activityPanel(page)).toHaveCount(0)
  })

  testWithIssueLinks("should offer the actions of the focused branch as its menu does and run one: Review Changes opens its review", async ({ page }) => {
    const row = findBranchRow(page, "JIRA-456")
    await row.focus()
    await expect(row).toBeFocused()
    await openPalette(page)
    const actions = palette(page)
      .getByRole("group")
      .filter({ hasText: /^JIRA-456/ })
    // the items of its menu, a submenu's item named with it; a rewrite during no sync acts
    await expect(actions.getByRole("option", { name: /^Review Changes/ })).toBeVisible()
    await expect(actions.getByRole("option", { name: /^Copy › Copy Branch Name/ })).toBeVisible()
    await expect(actions.getByRole("option", { name: /^Move to…/ })).not.toHaveAttribute("aria-disabled", "true")
    const count = (await getOpenedSubWindows(page)).length
    await pressAndExpectReviewOpened(page, () => runByKeyboard(page, "review changes", "Review Changes"), count + 1)
  })

  testWithIssueLinks("should show the views, Activity and every command of the app without a scroll in the window of the start", async ({ page }) => {
    // the size the main window opens at (`inner_size` in src-tauri/src/lib.rs)
    await page.setViewportSize({ width: 1024, height: 900 })
    await openPalette(page)
    const shown = [
      "Branches",
      "Reviews",
      "Landing",
      "Activity Panel",
      "Activity Window",
      "Add Pull Request by Link…",
      "Show Disk Usage…",
      "Open Repository…",
      "Sync Branches",
      "Update Project",
      "Settings…",
      "Install Agent CLI…",
      "Getting Started",
      "GitHub Repository",
      "Turn On Unattended Mode",
    ]
    const commands = palette(page)
      .getByRole("group")
      .filter({ hasText: /^Commands/ })
      .getByRole("option")
    await expect(commands).toHaveText(shown.slice(5).map(label => new RegExp(`^${label}`)))
    for (const label of shown) {
      await expect(
        palette(page)
          .getByRole("option", { name: new RegExp(`^${label}`) })
          .first(),
        label,
      ).toBeInViewport({ ratio: 1 })
    }
    // the key of each command of the window
    await expect(
      palette(page)
        .getByRole("option", { name: /^Update Project/ })
        .locator("[data-slot=kbd]"),
    ).toHaveText(["Ctrl", "T"])
    await expect(
      palette(page)
        .getByRole("option", { name: /^Settings…/ })
        .locator("[data-slot=kbd]"),
    ).toHaveText(["Ctrl", ","])
  })

  testWithIssueLinks("should open a repository and the help of the app as the header and the Help menu do", async ({ page, issueLinksRepo }) => {
    // the folder dialog picks a folder that is no repository: the selector shows it, with why
    await issueLinksRepo.setDialogPick("/Users/ann/projects/scratch/demo")
    await openPalette(page)
    await runByKeyboard(page, "open repo", "Open Repository…")
    await expect(header(page).getByTestId("repository-path")).toHaveText(/\/demo$/)
    await expect(page.getByTestId("error-alert")).toBeVisible()

    await openPalette(page)
    await runByKeyboard(page, "getting", "Getting Started")
    await openPalette(page)
    await palette(page).getByRole("option", { name: "GitHub Repository" }).click()
    await expectClosed(palette(page))
    await expect.poll(() => getOpenedUrls(page)).toEqual(["https://github.com/develar/branch-deck#getting-started", "https://github.com/develar/branch-deck"])
  })

  testWithIssueLinks("should run the commands of the app: Sync Branches, Settings… and Install Agent CLI…", async ({ page }) => {
    await openPalette(page)
    await runAndWaitForSync(page, () => runByKeyboard(page, "sync", "Sync Branches"))

    await openPalette(page)
    await pressAndExpectSettingsOpened(page, () => runByKeyboard(page, "settings", "Settings…"), {})

    await openPalette(page)
    await palette(page).getByRole("option", { name: "Install Agent CLI…" }).click()
    await expectClosed(palette(page))
    await expect(page.locator("[data-slot=toast]", { hasText: "Agent CLI installed" })).toBeVisible()
  })
})

test.describe("Command palette of a stack", () => {
  test(
    "should go to the branch a search names before an action that names it, and focus its row in a collapsed stack",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      // auth and session stacked, neither pushed: the menu of session has Push session Only, the one of docs Stack On › session
      await setupRepo("stacked_branches")
      await syncAndWaitForBranches()
      const executes = await recordCommand(page, "execute")
      const session = findBranchRow(page, "session")
      const first = palette(page).getByRole("option").first()

      // session is the branch at hand: the focus on its push button (a Tab or a click put it there)
      await getPushButton(session).focus()
      await openPalette(page)
      await search(page).fill("session")
      // its name goes to it; its action that names it comes after, Enter would have pushed session alone
      await expect(first).toHaveText(/^Go to session$/)
      await expect(first).toHaveAttribute("data-highlighted", "")
      await expect(palette(page).getByRole("option", { name: "Push session Only" })).toBeVisible()
      await page.keyboard.press("Enter")
      await expectClosed(palette(page))
      await expect(session).toBeFocused()
      await expect(session).toHaveAttribute("data-selected", "true")

      // the words of an action find it first
      await openPalette(page)
      await search(page).fill("push")
      await expect(first).toHaveText(/^Push Stack/)
      await page.keyboard.press("Escape")
      // the focus goes back as the palette unmounts, after its exit
      await expectClosed(palette(page))
      await expect(session).toBeFocused()

      // in a collapsed stack: the reveal expands it, then the row takes the focus; docs at hand names session in Stack On
      await getStackChip(findBranchRow(page, "auth")).click()
      await expect(session).toHaveCount(0)
      const docs = findBranchRow(page, "docs")
      await docs.focus()
      await openPalette(page)
      await search(page).fill("session")
      await expect(first).toHaveText(/^Go to session$/)
      await expect(palette(page).getByRole("option", { name: "Stack On › session" })).toBeVisible()
      await page.keyboard.press("Enter")
      await expectClosed(palette(page))
      await expect(session).toBeFocused()
      await expect(session).toHaveAttribute("data-selected", "true")
      expect(executes).toEqual([])
    },
  )

  test("should keep the window when the row the palette listed last opens its menu and a sync runs", { tag: "@webkit" }, async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stacked_branches")
    await syncAndWaitForBranches()
    // the palette lists the menu of oauth, the row at hand, and closes
    const oauth = findBranchRow(page, "oauth")
    await oauth.focus()
    await openPalette(page)
    await expect(
      palette(page)
        .getByRole("group")
        .filter({ hasText: /^oauth/ })
        .getByRole("option", { name: /^Unstack from login/ }),
    ).toBeVisible()
    await page.keyboard.press("Escape")
    await expectClosed(palette(page))

    // the menu of the same row, open while a sync from the app's menu changes the stores it reads: it follows the sync
    // with its items, and the window keeps its rows (the palette read that menu again with every change, beside it)
    await openContextMenu(page, oauth)
    await openSubmenu(page, "Stack")
    const unstack = page.getByRole("menuitem", { name: "Unstack from login" })
    await expect(unstack).toBeVisible()
    await syncFromMenu(page)
    await expect(unstack).toBeVisible()
    await expect.poll(() => branchTree(page)).toEqual(["docs@0", "auth@0", "session@1", "login@1", "oauth@2"])
  })
})

test.describe("Command palette beside a native menu", () => {
  /** Check for Updates… of the palette, which the native menu has too */
  async function checkForUpdates(page: Page): Promise<void> {
    await openPalette(page)
    await runByKeyboard(page, "updates", "Check for Updates…")
    await expect(page.locator("[data-slot=toast]", { hasText: "is up to date" })).toBeVisible()
  }

  test("should check for updates where the build updates itself beside the traffic lights, as the app menu does", async ({ page, setupRepo }) => {
    await useTitleBar(page, { ...TITLE_BARS.macos, checkForUpdates: true })
    await setupRepo("behind_upstream")
    await checkForUpdates(page)
  })

  test("should check for updates where the build updates itself under the system title bar, as its Help menu does", async ({ page, setupRepo }) => {
    await useTitleBar(page, { kind: "native", reason: "setting", checkForUpdates: true })
    await setupRepo("behind_upstream")
    await checkForUpdates(page)
  })
})

test.describe("Command palette of a custom title bar", () => {
  test("should open from Ctrl+K and from View → Command Palette… of ☰, and run Update Project and Check for Updates…", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await useTitleBar(page, { ...TITLE_BARS.gnome, checkForUpdates: true })
    await setupRepo("behind_upstream")
    await syncAndWaitForBranches()

    await page.keyboard.press("Control+KeyK")
    await expect(search(page)).toBeFocused()
    await runAndWaitForUpdate(page, () => runByKeyboard(page, "update", "Update Project"))
    await expect(page.getByText("Updated master: rebased 1 commit onto origin/master")).toBeVisible()

    await openMainMenuView(page)
    await page.getByRole("menuitem", { name: /Command Palette…/ }).click()
    await expect(search(page)).toBeFocused()
    await runByKeyboard(page, "updates", "Check for Updates…")
    await expect(page.locator("[data-slot=toast]", { hasText: "is up to date" })).toBeVisible()
  })
})

test.describe("Command palette at its first open", () => {
  test(
    "should load its dialog at the first Ctrl+K, not at the start, and open with the focus in the search, giving it back on Escape",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      // the dialog is a chunk of its own, which the first open loads: held here until the key came
      let release = () => {}
      const released = new Promise<void>(resolve => (release = resolve))
      let requests = 0
      await page.route(/\/assets\/CommandPaletteDialog-[\w-]+\.js$/, async route => {
        requests++
        await released
        await route.continue()
      })
      await useTitleBar(page, TITLE_BARS.gnome)
      await setupRepo("issue_links")
      await syncAndWaitForBranches()
      const row = findBranchRow(page, "ABC-123")
      await row.focus()
      await expect(row).toBeFocused()
      // the start with its first sync asked for no code of the dialog
      expect(requests).toBe(0)

      await page.keyboard.press("Control+KeyK")
      // the window asked for the chunk, which has not come: no palette yet, the focus where it was
      await expect.poll(() => requests).toBe(1)
      await expect(palette(page)).toHaveCount(0)
      await expect(row).toBeFocused()
      release()
      await expect(search(page)).toBeFocused()
      // the actions of the branch whose row had the focus at the key
      await expect(palette(page).getByRole("listbox").getByRole("group")).toHaveText([/^Views/, /^Activity/, /^Commands/, /^ABC-123/, /^Branches/])

      await page.keyboard.press("Escape")
      await expectClosed(palette(page))
      await expect(row).toBeFocused()
    },
  )
})
