// @spec openspec/specs/branch/unapply/spec.md
import type { Locator, Page } from "@playwright/test"
import { test as base, expect } from "../fixtures/test-fixtures"
import { findBranchRow, getMoreButton, verifyCommitCount } from "../helpers/branch-helpers"
import { inlineDeleteConfirmation, submitInlineForm } from "../helpers/inline-form-helpers"
import { branchOf, expectPushedToRemote, remotePushes } from "../helpers/push-helpers"
import { pressAndExpectReviewOpened } from "../helpers/review-window-helpers"
import { openLinkedSubWindow } from "../helpers/sub-window-helpers"
import { finishedSyncCount, runAndWaitForAnswer, runAndWaitForSync } from "../helpers/sync-helpers"
import type { TestRepositoryBuilder } from "../helpers/test-repository"
import { closeToast } from "../helpers/toast-helpers"
import { recordCommand, recordRewrites, routeCommandError, expectClosed, openTooltip } from "../helpers/wait-helpers"

// the `branch_filter` template: the stack core → api → web with cli forked off core, and seven branches on their own,
// each with a file of its own
const BRANCH_COUNT = 11

/**
 * Every test starts on the synced `branch_filter` repository, `repo`; a test of what is done with the unapplied branch
 * docs starts on `branch_filter_unapplied` (`unapplied`), the same repository after `brd sync` and `brd unapply docs` in
 * a terminal, so its first sync shows docs kept: the Unapply of the page and its sync are the subject of their own tests
 */
const test = base.extend<{ unapplied: boolean; repo: TestRepositoryBuilder }>({
  unapplied: [false, { option: true }],
  repo: [
    async ({ page, setupRepo, syncAndWaitForBranches, unapplied }, use) => {
      const repo = await setupRepo(unapplied ? "branch_filter_unapplied" : "branch_filter")
      await syncAndWaitForBranches()
      await expect(page.getByTestId("branch-row")).toHaveCount(unapplied ? BRANCH_COUNT - 1 : BRANCH_COUNT)
      if (unapplied) {
        await expect(unappliedRow(page, "docs")).toBeVisible()
      }
      await use(repo)
    },
    { auto: true },
  ],
})

function toast(page: Page, title: string): Locator {
  return page.locator("[data-slot=toast]").filter({ hasText: title })
}

/** Opens Unapply… from the menu that `open` opens and waits for its confirmation, its button focused */
async function openUnapply(page: Page, open: () => Promise<void>): Promise<Locator> {
  await open()
  await page.getByRole("menuitem", { name: "Unapply…" }).click()
  const confirm = page.getByRole("button", { name: "Unapply Branch" })
  await expect(confirm).toBeFocused()
  return confirm
}

function unappliedCard(page: Page): Locator {
  return page.getByTestId("unapplied-branches-card")
}

function unappliedRow(page: Page, name: string): Locator {
  return unappliedCard(page).locator(`tr[data-branch-name="user-name/unapplied/${name}"]`)
}

/**
 * Unapplies `name` from its right-click menu, confirmed with Enter; resolves once the sync showed it and its toast is
 * closed, which would cover the menus of the unapplied rows at the bottom
 */
async function unapplyFromMenu(page: Page, name: string): Promise<void> {
  await openUnapply(page, () => findBranchRow(page, name).click({ button: "right" }))
  await runAndWaitForSync(page, () => page.keyboard.press("Enter"))
  await expect(unappliedRow(page, name)).toBeVisible()
  await closeToast(toast(page, `Unapplied ${name}`))
}

test.describe("Unapplied branches", () => {
  test("should unapply a branch from its menus: its commits and their files leave HEAD, the branch is kept", async ({ page }) => {
    // the right-click menu, confirmed with Enter
    await openUnapply(page, () => findBranchRow(page, "docs").click({ button: "right" }))
    await expect(page.getByText("This removes 1 commit and their changes from HEAD")).toBeVisible()
    await runAndWaitForSync(page, () => page.keyboard.press("Enter"))
    await expect(toast(page, "Unapplied docs")).toContainText("kept in user-name/unapplied/docs")
    await expect(findBranchRow(page, "docs")).toHaveCount(0)
    await expect(page.getByTestId("branch-row")).toHaveCount(BRANCH_COUNT - 1)
    // the files followed: nothing is left as an uncommitted change
    await expect(page.getByTestId("uncommitted-changes-card")).toHaveCount(0)
    // read: closed, its Undo would cover the menu of the row below
    await closeToast(toast(page, "Unapplied docs"))

    // the "⋯" menu, confirmed with the button
    const ci = findBranchRow(page, "ci")
    await ci.hover()
    const confirm = await openUnapply(page, () => getMoreButton(ci).click())
    await runAndWaitForSync(page, () => confirm.click())
    await expect(toast(page, "Unapplied ci")).toContainText("kept in user-name/unapplied/ci")
    await expect(page.getByTestId("branch-row")).toHaveCount(BRANCH_COUNT - 2)
    await expect(page.getByTestId("uncommitted-changes-card")).toHaveCount(0)
  })

  test("should take the unapply back with the Undo of its toast: the commits, their files and the branch return", async ({ page }) => {
    await openUnapply(page, () => findBranchRow(page, "docs").click({ button: "right" }))
    await runAndWaitForSync(page, () => page.keyboard.press("Enter"))
    const unapplied = toast(page, "Unapplied docs")
    await expect(findBranchRow(page, "docs")).toHaveCount(0)

    await runAndWaitForSync(page, () => unapplied.getByRole("button", { name: "Undo" }).click())
    await expect(findBranchRow(page, "docs")).toHaveCount(1)
    await expect(page.getByTestId("branch-row")).toHaveCount(BRANCH_COUNT)
    await expect(page.getByTestId("uncommitted-changes-card")).toHaveCount(0)
    await verifyCommitCount(findBranchRow(page, "docs"), 1)
  })

  test("should keep the branch and say why when the unapply fails, and close the confirmation with Escape", async ({ page }) => {
    await openUnapply(page, () => findBranchRow(page, "docs").click({ button: "right" }))
    await page.keyboard.press("Escape")
    await expect(page.getByRole("button", { name: "Unapply Branch" })).toHaveCount(0)

    // the unapply is the next rewrite of the engine the page runs
    await routeCommandError(
      page,
      "execute",
      {
        code: "uncommitted_overlap",
        message: "Uncommitted, staged or untracked files sit on paths the unapply writes: docs.md",
        details: { type: "paths", paths: ["docs.md"] },
      },
      { times: 1 },
    )
    await openUnapply(page, () => findBranchRow(page, "docs").click({ button: "right" }))
    await page.keyboard.press("Enter")
    await expect(toast(page, "Cannot unapply docs")).toContainText("docs.md")
    await expect(findBranchRow(page, "docs")).toHaveCount(1)
  })

  test("should list an unapplied branch in its own card with its commits, out of the branch table", async ({ page }) => {
    await expect(unappliedCard(page)).toHaveCount(0)
    await unapplyFromMenu(page, "docs")
    await expect(unappliedCard(page)).toContainText("1 branch")
    const row = unappliedRow(page, "docs")
    await expect(row).toContainText("Document the API")
    await expect(row.getByTestId("unapplied-branch-remote")).toHaveText("not pushed")
    await expect(findBranchRow(page, "docs")).toHaveCount(0)
    // the rows of the branch table: in the classic look the column heads show (the IDE look keeps them for screen readers)
    // (a box of one pixel there, which Playwright counts visible: the height says it)
    const heads = unappliedCard(page)
      .getByRole("rowgroup")
      .filter({ has: page.getByRole("columnheader", { name: "Remote" }) })
    expect((await heads.boundingBox())?.height).toBeGreaterThan(16)

    // the row expands to its commits
    await row.click()
    await expect(unappliedCard(page).getByText("Document the API").nth(1)).toBeVisible()

    await unappliedCard(page).getByTestId("unapplied-branches-help-icon").click()
    await expect(page.locator("[data-slot=popover-title]")).toHaveText("Unapplied")
  })

  test("should say that the commits of an unapplied branch cancel each other out when together they change no file, and show the first", async ({
    page,
    repo,
    syncAndWaitForBranches,
  }) => {
    // a commit and the fixup that takes it back: each changes the readme, the two together nothing
    await repo.commit("(notes) Retitle the readme", { "README.md": "# The filter\n" }, 1704139200)
    await repo.commit("(notes) Take back the title", { "README.md": "# Filter\n" }, 1704141000)
    await syncAndWaitForBranches()
    await expect(findBranchRow(page, "notes")).toHaveCount(1)
    await unapplyFromMenu(page, "notes")
    await unappliedRow(page, "notes").click({ button: "right" })
    const window = await openLinkedSubWindow(page, await pressAndExpectReviewOpened(page, () => page.getByRole("menuitem", { name: "Review Changes" }).click(), 1))

    // All Changes: its commits are listed, the range changes no file
    const empty = window.getByTestId("review-range-empty")
    await expect(empty).toContainText("The 2 commits cancel each other out: together they change no file")
    await expect(window.getByTestId("range-review-commit")).toHaveText([/^All Changes/, /Take back the title/, /Retitle the readme/])
    await expect(window.getByTestId("review-file-header")).toHaveCount(0)

    // Show First Commit: the oldest commit alone, with the file it changes
    await empty.getByRole("button", { name: "Show First Commit" }).click()
    await expect(window.getByRole("option", { name: /Retitle the readme/, selected: true })).toBeVisible()
    await expect(window.getByTestId("review-file-header")).toHaveCount(1)
    await expect(window.getByTestId("review-file-header")).toContainText("README.md")
    await expect(empty).toHaveCount(0)
  })

  test.describe("an unapplied branch", () => {
    test.use({ unapplied: true })

    test("should push an unapplied branch under its own name from both menus, its status shown with no sync, and refuse its Safe Push with why", async ({ page, repo }) => {
      const row = unappliedRow(page, "docs")
      await expect(row.getByTestId("unapplied-branch-remote")).toHaveText("not pushed")
      const syncs = await recordCommand(page, "sync")
      const synced = await finishedSyncCount(page)

      // the right-click menu
      await row.click({ button: "right" })
      const safePush = page.getByRole("menuitem", { name: "Safe Push" })
      await expect(safePush).toHaveAttribute("aria-disabled", "true")
      await safePush.hover()
      await expect(openTooltip(page)).toHaveText("Not in master: Reapply it to land it")
      await runAndWaitForAnswer(page, "execute", () => page.getByRole("menuitem", { name: "Push Branch", exact: true }).click())
      // the click closed the menu: its items stay in the page until its exit ended, beside those of the next menu
      await expectClosed(page.getByRole("menu"))
      await expect(toast(page, "Pushed branch docs")).toContainText("The remote keeps it as user-name/unapplied/docs")
      await expectPushedToRemote(repo, ["unapplied:docs"])
      expect(await remotePushes(repo)).toEqual([["unapplied:docs"]])
      // the session shows the status the push left: no sync runs for it
      await expect(row.getByTestId("unapplied-branch-remote")).toHaveText("up to date")
      expect(syncs).toEqual([])
      await expect(page.getByTestId("sync-button")).toHaveAttribute("data-sync-count", String(synced))

      // the "⋯" menu: the remote has it as it is, so its Push is disabled until a sync finds otherwise
      await row.hover()
      await row.getByRole("button", { name: "More actions for docs" }).click()
      await expect(page.getByRole("menuitem", { name: "Push Branch", exact: true })).toHaveAttribute("aria-disabled", "true")
      await page.keyboard.press("Escape")
      await expectClosed(page.getByRole("menu"))
      // its remote branch set back to master in a terminal: the next sync finds its commit to push
      await repo.pushInTerminal(branchOf("unapplied:docs"), { revision: "origin/master" })
      await runAndWaitForSync(page, () => page.getByTestId("sync-button").click())
      await expect(row.getByTestId("unapplied-branch-remote")).toHaveText("1 commit to push")
      await row.hover()
      await row.getByRole("button", { name: "More actions for docs" }).click()
      await runAndWaitForAnswer(page, "execute", () => page.getByRole("menuitem", { name: "Push Branch", exact: true }).click())
      expect(await remotePushes(repo)).toEqual([["unapplied:docs"], ["unapplied:docs"]])
      await expectPushedToRemote(repo, ["unapplied:docs"])
    })

    test("should delete an unapplied branch after its name is typed, with no sync after it", async ({ page }) => {
      const deletes = await recordRewrites(page, "deleteUnapplied")
      const syncs = await recordCommand(page, "sync")
      const synced = await finishedSyncCount(page)
      await unappliedRow(page, "docs").click({ button: "right" })
      await page.getByRole("menuitem", { name: "Delete Unapplied Branch…" }).click()
      await inlineDeleteConfirmation.waitForVisible(page)
      await expect(inlineDeleteConfirmation.getPortal(page)).toContainText("only a copy on the remote keeps them")
      await submitInlineForm(inlineDeleteConfirmation.getInput(page), "docs")
      await expect(toast(page, "Deleted the unapplied branch docs")).toBeVisible()
      // the patch of the session removes the card's only row
      await expect(unappliedCard(page)).toHaveCount(0)
      expect(deletes.map(call => call.rewrite.branchName)).toEqual(["user-name/unapplied/docs"])
      expect(syncs).toEqual([])
      await expect(page.getByTestId("sync-button")).toHaveAttribute("data-sync-count", String(synced))
    })

    test("should reapply an unapplied branch from its right-click menu, the branch back in the table, and take it back with Undo", async ({ page }) => {
      await unappliedRow(page, "docs").click({ button: "right" })
      await runAndWaitForSync(page, () => page.getByRole("menuitem", { name: "Reapply" }).click())
      const reapplied = toast(page, "Reapplied docs")
      await expect(reapplied).toContainText("1 commit back on top of HEAD")
      await expect(findBranchRow(page, "docs")).toHaveCount(1)
      await expect(unappliedCard(page)).toHaveCount(0)
      await expect(page.getByTestId("uncommitted-changes-card")).toHaveCount(0)

      // its Undo takes it out again, and the unapplied branch is back
      await runAndWaitForSync(page, () => reapplied.getByRole("button", { name: "Undo" }).click())
      await expect(unappliedRow(page, "docs")).toBeVisible()
      await expect(findBranchRow(page, "docs")).toHaveCount(0)
    })

    test("should reapply an unapplied branch from the ⋯ of its row, the branch back in the table", async ({ page }) => {
      const row = unappliedRow(page, "docs")
      await row.hover()
      await row.getByRole("button", { name: "More actions for docs" }).click()
      await runAndWaitForSync(page, () => page.getByRole("menuitem", { name: "Reapply" }).click())
      await expect(findBranchRow(page, "docs")).toHaveCount(1)
      await expect(unappliedCard(page)).toHaveCount(0)
    })

    test("should open the review of an unapplied branch from its menu, from D on its row and from D on a commit of it", async ({ page }) => {
      const kept = { kind: "unapplied", name: "user-name/unapplied/docs" }

      // Review Changes, the first item of its menu
      await unappliedRow(page, "docs").click({ button: "right" })
      const fromMenu = await pressAndExpectReviewOpened(page, () => page.getByRole("menuitem", { name: "Review Changes" }).click(), 1)
      expect(fromMenu.title).toBe("Review docs")
      expect(fromMenu.data).toMatchObject({ chain: ["docs"], kept, focus: { commitId: null } })

      // D on its focused row
      await unappliedRow(page, "docs").focus()
      expect((await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 2)).data).toMatchObject({ kept, focus: { commitId: null } })

      // D on a commit of its expanded row: the review of the branch at the commit
      await unappliedRow(page, "docs").click()
      // a commit row, not the row of the branch, which names its tip too
      const commit = unappliedCard(page).locator("tr[data-row-id]:not([data-branch-name])").filter({ hasText: "Document the API" })
      await commit.hover()
      const atCommit = await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 3)
      expect(atCommit.title).toMatch(/^Review docs · [0-9a-f]{8}$/)
      expect(atCommit.data).toMatchObject({ kept, focus: { commitId: expect.stringMatching(/^[0-9a-f]{40}$/) } })
    })

    test("should review an unapplied branch on its own base with its actions: Reapply and its push in its title bar, the rest of its menu in its ⋯", async ({ page }) => {
      await unappliedRow(page, "docs").click({ button: "right" })
      const fromMenu = await pressAndExpectReviewOpened(page, () => page.getByRole("menuitem", { name: "Review Changes" }).click(), 1)

      // the window: its own commits on the commit it left from; its title bar Reapply and its push, its "⋯" the rest of
      // its menu, the actions of its own session
      const window = await openLinkedSubWindow(page, fromMenu)
      await expect(window.getByTestId("branch-review-stack")).toContainText(/^Unapplied on [0-9a-f]{8}/)
      await expect(window.getByTestId("branch-review-segment")).toHaveText(["docs1"])
      await expect(window.getByTestId("review-file-header").first()).toBeVisible()
      const actions = window.getByTestId("branch-review-actions")
      await expect(actions.getByRole("button", { name: "Reapply" })).toBeEnabled()
      await expect(actions.getByRole("button", { name: /^Push/ })).toBeVisible()
      await actions.getByRole("button", { name: "More actions for docs" }).click()
      await expect(window.getByRole("menuitem", { name: "Delete Unapplied Branch…" })).toBeVisible()
    })

    test("should go on as the review of the branch it is again after a Reapply from the title bar of the review of the unapplied branch", async ({ page }) => {
      // D on its focused row: the review of the unapplied branch
      await unappliedRow(page, "docs").focus()
      const window = await openLinkedSubWindow(page, await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1))
      await expect(window.getByTestId("branch-review-stack")).toContainText(/^Unapplied on [0-9a-f]{8}/)

      // Reapply runs in the window, in its repository; the review goes on as the review of the branch it is again, which
      // the window opens itself
      const reapply = window.getByTestId("branch-review-actions").getByRole("button", { name: "Reapply" })
      const reviewOfBranch = await pressAndExpectReviewOpened(window, () => runAndWaitForSync(page, () => reapply.click()), 1)
      await expect(findBranchRow(page, "docs")).toHaveCount(1)
      await expect(unappliedCard(page)).toHaveCount(0)
      expect(reviewOfBranch.title).toBe("Review docs")
      expect(reviewOfBranch.data.kept).toBeUndefined()
    })

    test("should preview an unapplied branch with Space, its own commits with their messages, and review it from the preview", async ({ page }) => {
      await unappliedRow(page, "docs").focus()
      await page.keyboard.press(" ")
      const preview = page.getByTestId("kept-preview")
      await expect(preview.getByRole("heading", { name: "docs" })).toBeVisible()
      await expect(preview.getByTestId("kept-preview-meta")).toHaveText("Unapplied·1 commit")
      await expect(preview.getByTestId("kept-preview-commit")).toHaveCount(1)
      await expect(preview.getByTestId("kept-preview-commit")).toContainText("Document the API")
      // D: the review of the kept branch, the preview closes once the window opened
      expect((await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1)).data).toMatchObject({
        kind: "branch",
        chain: ["docs"],
        kept: { kind: "unapplied", name: "user-name/unapplied/docs" },
      })
      await expectClosed(preview)
      // the review button of a commit: the review at that commit
      await unappliedRow(page, "docs").focus()
      await page.keyboard.press(" ")
      expect((await pressAndExpectReviewOpened(page, () => preview.getByTestId("kept-preview-commit-review").click(), 2)).data.focus.commitId).toMatch(/^[0-9a-f]{40}$/)
    })

    test("should keep an unapplied branch whose reapply conflicts and say why", async ({ page }) => {
      // the reapply is the next rewrite of the engine the page runs
      await routeCommandError(
        page,
        "execute",
        {
          code: "reapply_conflict",
          message: "Document the API (1a2b3c4d) of user-name/unapplied/docs conflicts with HEAD in docs.md: nothing was changed",
          details: { type: "conflict", commits: ["1a2b3c4d".padEnd(40, "0")], paths: ["docs.md"] },
        },
        { times: 1 },
      )
      await unappliedRow(page, "docs").click({ button: "right" })
      await page.getByRole("menuitem", { name: "Reapply" }).click()
      await expect(toast(page, "Cannot reapply docs")).toContainText("conflicts with HEAD in docs.md")
      await expect(unappliedRow(page, "docs")).toBeVisible()
    })
  })
})
