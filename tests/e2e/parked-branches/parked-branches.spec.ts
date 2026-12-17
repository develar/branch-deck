// @spec openspec/specs/branch/parked-branches/spec.md
import type { Locator, Page } from "@playwright/test"
import { test, expect } from "../fixtures/test-fixtures"
import { expandBranch, findBranchRow, getBranchCommitRows, getMoreButton, verifyBranchState } from "../helpers/branch-helpers"
import { getOpenedUrls } from "../helpers/pull-request-helpers"
import { addRecentProject, switchRepository } from "../helpers/repository-switch-helpers"
import { dropAt, dropOn, startDrag } from "../helpers/selection-helpers"
import { runAndWaitForSync } from "../helpers/sync-helpers"
import { recordRewrites, expectClosed, openTooltip } from "../helpers/wait-helpers"

// the `branch_filter` template: the stack core → api → web with cli forked off core, and seven branches on their own;
// neither Patronus nor GitHub, so every branch the remote lacks is the user's move, its push
const BRANCH_COUNT = 11

function parkedCard(page: Page): Locator {
  return page.getByTestId("parked-branches-card")
}

/** The bar of the targets of a drag, over the bottom of the window while a drag goes on */
function dragBar(page: Page): Locator {
  return page.getByTestId("drag-target-bar")
}

/** The header of the Parked card, its toggle */
function parkedHeader(page: Page): Locator {
  return parkedCard(page)
    .getByRole("button", { name: /Parked/ })
    .first()
}

function toast(page: Page, title: string | RegExp): Locator {
  return page.locator("[data-slot=toast]").filter({ hasText: title })
}

/** The branch rows of the Parked card, in its order */
async function parkedRows(page: Page): Promise<string[]> {
  return parkedCard(page)
    .getByTestId("branch-row")
    .evaluateAll(rows => rows.map(row => row.getAttribute("data-branch-name") ?? ""))
}

/** Parks `name` with `note` through the form of Park Branch…, opened by `open`; resolves once the sync showed it */
async function parkWithForm(page: Page, open: () => Promise<void>, note: string): Promise<void> {
  await open()
  await page.getByRole("menuitem", { name: "Park Branch…" }).click()
  const input = page.getByTestId("inline-park-input").getByRole("textbox")
  await expect(input).toBeFocused()
  if (note !== "") {
    await page.keyboard.type(note)
  }
  await runAndWaitForSync(page, () => page.keyboard.press("Enter"))
}

/** The address of a note, which its link opens */
const REVIEW_URL = "https://example.com/review/1"
/** A note longer than the row is wide, its address at the start, in brackets */
const LONG_NOTE = `later (${REVIEW_URL}): the fix of the build wrappers waits for the better one of the build team, which drops the variables of the shell before the build starts`

/** A click on `link` opens the review in the browser, once more than before */
async function expectOpensReview(page: Page, link: Locator): Promise<void> {
  const before = (await getOpenedUrls(page)).filter(url => url === REVIEW_URL).length
  await link.click()
  await expect.poll(async () => (await getOpenedUrls(page)).filter(url => url === REVIEW_URL).length).toBe(before + 1)
}

/** Parks lint from its menu, with no note: the Parked card shows, lint its one row */
async function parkLint(page: Page): Promise<void> {
  await parkWithForm(page, () => findBranchRow(page, "lint").click({ button: "right" }), "")
  await expect.poll(() => parkedRows(page)).toEqual(["lint"])
}

test.describe("Parked branches", () => {
  test.beforeEach(async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("branch_filter")
    await syncAndWaitForBranches()
    await expect(page.getByTestId("branch-row")).toHaveCount(BRANCH_COUNT)
  })

  test("should park a branch from its menu with a note, leave it out of every move, and take the park back with Undo", async ({ page }) => {
    const yourMove = page.getByRole("group", { name: "Branch state" }).locator("[data-chip=yourMove]")
    const moves = page.getByTestId("landing-indicator").getByTestId("landing-moves")
    await expect(yourMove).toHaveText(`Your Move${BRANCH_COUNT}`)
    const movesBefore = Number(await moves.textContent())
    await expect(parkedCard(page)).toHaveCount(0)

    await parkWithForm(page, () => findBranchRow(page, "docs").click({ button: "right" }), "waits for the fix of IJPL-1")

    // the row moves into the Parked card, says why, and is no move of the user
    await expect.poll(() => parkedRows(page)).toEqual(["docs"])
    await expect(parkedCard(page)).toContainText("1 branch")
    const row = findBranchRow(page, "docs")
    await expect(row.getByTestId("parked-status")).toHaveText("Parked")
    await expect(row.getByTestId("branch-summary")).toHaveText("waits for the fix of IJPL-1")
    await expect(row.getByTestId("lane-node")).toHaveAttribute("data-kind", "parked")
    await expect(yourMove).toHaveText(`Your Move${BRANCH_COUNT - 1}`)
    await expect(moves).toHaveText(String(movesBefore - 1))

    // F2 steps through the moves and never stops at it
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur())
    const focused: string[] = []
    for (let i = 0; i < BRANCH_COUNT - 1; i++) {
      await page.keyboard.press("F2")
      // the focused row, read once it has the focus
      focused.push((await page.locator("tr[data-testid=branch-row]:focus").getAttribute("data-branch-name")) ?? "")
    }
    expect(new Set(focused).size).toBe(BRANCH_COUNT - 1)
    expect(focused).not.toContain("docs")

    // Undo of the toast unparks it
    await runAndWaitForSync(page, () => toast(page, "Parked docs").getByRole("button", { name: "Undo" }).click())
    await expect(parkedCard(page)).toHaveCount(0)
    await expect(page.getByTestId("branch-row")).toHaveCount(BRANCH_COUNT)
    await expect(yourMove).toHaveText(`Your Move${BRANCH_COUNT}`)
    await expect(findBranchRow(page, "docs").getByTestId("lane-node")).not.toHaveAttribute("data-kind", "parked")
  })

  // the pushes of a parked branch apart from its park and its moves: one test of both took 30 s under load
  test("should offer no push of a parked branch, nor of a part of it, each saying why", async ({ page }) => {
    await parkWithForm(page, () => findBranchRow(page, "docs").click({ button: "right" }), "waits for the fix of IJPL-1")
    const row = findBranchRow(page, "docs")
    await expect(row.getByTestId("parked-status")).toHaveText("Parked")

    // no push of it: the menu says why
    await row.click({ button: "right" })
    const push = page.getByRole("menuitem", { name: /^Push/ }).first()
    await expect(push).toHaveAttribute("aria-disabled", "true")
    await push.hover()
    await expect(openTooltip(page)).toHaveText("Parked: Unpark it to push")
    await page.keyboard.press("Escape")
    await expectClosed(page.getByRole("menu"))
    // nor of a part of it: the push arrow of its commit and the commit's menu say the same
    await expandBranch(page, row)
    const commit = getBranchCommitRows(page, "docs").first()
    await commit.getByTestId("commit-push-mark").click()
    await expect(page.getByTestId("push-up-to-reason")).toHaveText("Parked: Unpark it to push")
    await expect(page.getByTestId("push-up-to-button")).toHaveCount(0)
    await page.keyboard.press("Escape")
    await expectClosed(page.getByTestId("push-up-to"))
    await commit.click({ button: "right" })
    const pushUpTo = page.getByRole("menuitem", { name: "Push Up to Here" })
    await expect(pushUpTo).toHaveAttribute("aria-disabled", "true")
    await pushUpTo.hover()
    await expect(openTooltip(page)).toHaveText("Parked: Unpark it to push")
  })

  test("should park a stack root with the branches built on it, edit its note and unpark it from the menus", async ({ page }) => {
    await parkWithForm(page, () => getMoreButton(findBranchRow(page, "core")).click(), "")

    // the branches built on core carry its commits: they are parked with it, as a stack of their own
    expect((await parkedRows(page)).toSorted()).toEqual(["api", "cli", "core", "web"])
    await expect(parkedCard(page)).toContainText("4 branches")
    await expect(findBranchRow(page, "core").getByTestId("parked-status")).toHaveText("Parked")
    await expect(findBranchRow(page, "web").getByTestId("parked-status")).toHaveText("Parked with core")
    await expect(page.getByTestId("branch-row")).toHaveCount(BRANCH_COUNT)

    // a branch parked with its parent unparks the parent
    await findBranchRow(page, "web").click({ button: "right" })
    await expect(page.getByRole("menuitem", { name: /^Unpark core/ })).toBeVisible()
    await page.keyboard.press("Escape")
    // and pushes no part of itself: the arrow of its commit says why and shows the parent
    await expandBranch(page, findBranchRow(page, "web"))
    await getBranchCommitRows(page, "web").first().getByTestId("commit-push-mark").click()
    await expect(page.getByTestId("push-up-to-reason")).toHaveText("Built on parked core: Unpark core to push")
    await page.getByTestId("push-up-to").getByRole("button", { name: "Show core" }).click()
    await expectClosed(page.getByTestId("push-up-to"))
    await verifyBranchState(findBranchRow(page, "core"), "open")

    // the note of the parked root
    await findBranchRow(page, "core").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Edit Park Note…" }).click()
    const input = page.getByTestId("inline-park-input").getByRole("textbox")
    await expect(input).toBeFocused()
    await page.keyboard.type(LONG_NOTE)
    await runAndWaitForSync(page, () => page.keyboard.press("Enter"))
    // its name cell shows the note, the address a link without the bracket after it, cut to the row: its hover tells it whole
    const summary = findBranchRow(page, "core").getByTestId("branch-summary")
    await expect(summary).toHaveText(LONG_NOTE)
    await summary.hover()
    await expect(openTooltip(page)).toHaveText(LONG_NOTE)
    await expectOpensReview(page, summary.getByRole("link", { name: REVIEW_URL, exact: true }))
    // the click opened the link, not the row: core stays open, as "Show core" left it
    await verifyBranchState(findBranchRow(page, "core"), "open")
    // a branch parked with it keeps its own summary; the hover of its status tells the note, whose link is there to follow
    const status = findBranchRow(page, "api").getByTestId("parked-status")
    await expect(status).toHaveText("Parked with core")
    await verifyBranchState(findBranchRow(page, "api"), "closed")
    await status.hover()
    const note = page.getByTestId("parked-note")
    await expect(note).toHaveText(`Parked with core, kept local: ${LONG_NOTE}`)
    await expectOpensReview(page, note.getByRole("link", { name: REVIEW_URL, exact: true }))
    await verifyBranchState(findBranchRow(page, "api"), "closed")
    await page.keyboard.press("Escape")
    await expectClosed(note)

    // Unpark Branch puts the stack back into the table
    await findBranchRow(page, "core").click({ button: "right" })
    await runAndWaitForSync(page, () => page.getByRole("menuitem", { name: /^Unpark Branch/ }).click())
    await expect(parkedCard(page)).toHaveCount(0)
    await expect(toast(page, "Unparked core")).toBeVisible()
    await expect(findBranchRow(page, "web").getByTestId("parked-status")).toHaveCount(0)
  })

  test("should collapse the Parked card and keep its rows out of the table", async ({ page }) => {
    await parkWithForm(page, () => findBranchRow(page, "lint").click({ button: "right" }), "")
    await expect(findBranchRow(page, "lint")).toBeVisible()
    await parkedCard(page)
      .getByRole("button", { name: /Parked/ })
      .first()
      .click()
    await expect(parkedCard(page)).toHaveAttribute("data-state", "closed")
    await expect(findBranchRow(page, "lint")).toHaveCount(0)
    await expect(page.getByTestId("branch-row")).toHaveCount(BRANCH_COUNT - 1)
  })

  test("should take the park back in its repository with the Undo of its toast clicked after a switch of the repository", async ({
    page,
    syncAndWaitForBranches,
    otherRepository,
  }) => {
    await addRecentProject(page, otherRepository)
    await syncAndWaitForBranches()
    await expect(page.getByTestId("branch-row")).toHaveCount(BRANCH_COUNT)
    const parks = await recordRewrites(page, "park")
    const undos = await recordRewrites(page, "undo")
    await parkWithForm(page, () => findBranchRow(page, "docs").click({ button: "right" }), "")
    await expect.poll(() => parkedRows(page)).toEqual(["docs"])
    const repositoryPath = parks[0]!.repositoryPath

    // another repository opens; the Undo of the toast is still the park of the first one: its token, in its repository
    await switchRepository(page, otherRepository)
    await toast(page, "Parked docs").getByRole("button", { name: "Undo" }).click()
    // never the repository the window shows now
    await expect.poll(() => undos.map(undo => undo.repositoryPath)).toEqual([repositoryPath])
    // it undid: the toast closed, without an error
    await expectClosed(toast(page, "Parked docs"))
    await expect(toast(page, /^Cannot undo/)).toHaveCount(0)

    // back in it, docs is a branch to land again
    await switchRepository(page, repositoryPath)
    await expect(page.getByTestId("branch-row")).toHaveCount(BRANCH_COUNT)
    await expect(parkedCard(page)).toHaveCount(0)
  })

  test("should park a branch dragged onto the park zone of the drag bar, unpark it dragged onto the unpark zone, take both back with Undo, and drag the commits of a parked row onto a branch", async ({
    page,
  }) => {
    await expect(parkedCard(page)).toHaveCount(0)
    await expect(dragBar(page)).toHaveCount(0)
    await startDrag(page, findBranchRow(page, "docs"))
    const parkZone = dragBar(page).getByTestId("park-drop-zone")
    await expect(parkZone).toHaveAttribute("data-drop-target", "ready")
    await expect(parkZone).toHaveText("Park docs")
    // a branch that lands is no unpark
    await expect(dragBar(page).getByTestId("new-branch-drop-zone")).toHaveText("Move to New Branch")
    await expect(dragBar(page).getByTestId("unpark-drop-zone")).toHaveCount(0)
    await runAndWaitForSync(page, () => dropAt(page, parkZone))

    await expect.poll(() => parkedRows(page)).toEqual(["docs"])
    await expect(findBranchRow(page, "docs").getByTestId("parked-status")).toHaveText("Parked")
    await expect(toast(page, "Parked docs")).toBeVisible()
    await expect(dragBar(page)).toHaveCount(0)

    // out of the Parked card: no park zone for it, the unpark zone instead
    await startDrag(page, findBranchRow(page, "docs"))
    const unparkZone = dragBar(page).getByTestId("unpark-drop-zone")
    await expect(unparkZone).toHaveAttribute("data-drop-target", "ready")
    await expect(unparkZone).toHaveText("Unpark docs")
    await expect(dragBar(page).getByTestId("park-drop-zone")).toHaveCount(0)
    await runAndWaitForSync(page, () => dropAt(page, unparkZone))
    await expect(parkedCard(page)).toHaveCount(0)
    await expect(findBranchRow(page, "docs").getByTestId("parked-status")).toHaveCount(0)

    // Undo of the unpark parks it again
    await runAndWaitForSync(page, () => toast(page, "Unparked docs").getByRole("button", { name: "Undo" }).click())
    await expect.poll(() => parkedRows(page)).toEqual(["docs"])

    // a row of the Parked card drags its commits onto a branch of the table as any row
    await startDrag(page, findBranchRow(page, "docs"))
    await runAndWaitForSync(page, () => dropOn(page, findBranchRow(page, "lint")))
    await expect(toast(page, "Moved 1 commit to lint")).toBeVisible()
    await expect(parkedCard(page)).toHaveCount(0)
  })

  test("should park the selected branches dropped on a row of the Parked card at once with one Undo", async ({ page }) => {
    await parkLint(page)

    // two branches dropped on a row of the card: the card takes them, not the row; one park, one toast, one Undo
    await findBranchRow(page, "core").click({ modifiers: ["ControlOrMeta"] })
    await findBranchRow(page, "docs").click({ modifiers: ["ControlOrMeta"] })
    await startDrag(page, findBranchRow(page, "docs"))
    await expect(parkedCard(page)).toHaveAttribute("data-drop-target", "ready")
    await expect(findBranchRow(page, "lint")).not.toHaveAttribute("data-drop-target")
    await expect(findBranchRow(page, "core")).toHaveAttribute("data-dragging", "true")
    await runAndWaitForSync(page, () => dropOn(page, findBranchRow(page, "lint")))
    expect((await parkedRows(page)).toSorted()).toEqual(["api", "cli", "core", "docs", "lint", "web"])
    const parkedBoth = toast(page, "Parked ").filter({ hasText: "core" }).filter({ hasText: "docs" })
    await runAndWaitForSync(page, () => parkedBoth.getByRole("button", { name: "Undo" }).click())
    await expect.poll(() => parkedRows(page)).toEqual(["lint"])
  })

  // the header of the card and the unpark apart from the park of a selection: one test of both took 30 s under load
  test("should park a branch dragged onto the header of the Parked card, and unpark a stack by its root, never by a branch parked with it", async ({ page }) => {
    await parkLint(page)

    // a plain click selects no branch: the drag carries core alone, onto the header of the card
    await findBranchRow(page, "core").click()
    await startDrag(page, findBranchRow(page, "core"))
    await runAndWaitForSync(page, () => dropOn(page, parkedHeader(page)))
    expect((await parkedRows(page)).toSorted()).toEqual(["api", "cli", "core", "lint", "web"])

    // web carries the commits of core: alone it is refused, and says why
    await startDrag(page, findBranchRow(page, "web"))
    const unparkZone = dragBar(page).getByTestId("unpark-drop-zone")
    await expect(unparkZone).toHaveAttribute("data-drop-target", "refused")
    await expect(unparkZone).toHaveText("Cannot unpark web: It carries the commits of parked core, drag core here")
    await dropAt(page, unparkZone)
    await expect(findBranchRow(page, "web").getByTestId("parked-status")).toHaveText("Parked with core")

    // the root unparks its stack
    await startDrag(page, findBranchRow(page, "core"))
    await expect(unparkZone).toHaveAttribute("data-drop-target", "ready")
    await runAndWaitForSync(page, () => dropAt(page, unparkZone))
    await expect.poll(() => parkedRows(page)).toEqual(["lint"])
    await expect(findBranchRow(page, "web").getByTestId("parked-status")).toHaveCount(0)
    await expect(toast(page, "Unparked core")).toBeVisible()
  })

  test("should park an unselected branch dropped on the collapsed Parked card and keep the selection, and park and unpark the selection with its buttons, of both kinds by the part each takes", async ({
    page,
  }) => {
    await parkWithForm(page, () => findBranchRow(page, "lint").click({ button: "right" }), "")
    await parkedHeader(page).click()
    await expect(parkedCard(page)).toHaveAttribute("data-state", "closed")

    // an unselected row goes alone: docs stays selected
    await findBranchRow(page, "docs").click({ modifiers: ["ControlOrMeta"] })
    await startDrag(page, findBranchRow(page, "cli"))
    await expect(parkedCard(page)).toHaveAttribute("data-drop-target", "ready")
    await runAndWaitForSync(page, () => dropOn(page, parkedHeader(page)))
    await expect(toast(page, "Parked cli")).toBeVisible()
    await expect(parkedCard(page)).toContainText("2 branches")
    await expect(findBranchRow(page, "docs")).toHaveAttribute("data-selected", "true")

    // Park of the selection bar
    const actions = page.getByTestId("branch-selection-actions")
    await expect(actions).toContainText("1 branch selected")
    await expect(actions.getByRole("button", { name: "Unpark" })).toHaveCount(0)
    await runAndWaitForSync(page, () => actions.getByRole("button", { name: "Park", exact: true }).click())
    await expect(toast(page, "Parked docs")).toBeVisible()
    await expect(actions).toHaveCount(0)

    // a selection of a parked and a landing branch: Park takes core, Unpark takes docs
    await parkedHeader(page).click()
    await findBranchRow(page, "docs").click({ modifiers: ["ControlOrMeta"] })
    await findBranchRow(page, "core").click({ modifiers: ["ControlOrMeta"] })
    await expect(actions).toContainText("2 branches selected")
    await runAndWaitForSync(page, () => actions.getByRole("button", { name: "Park", exact: true }).click())
    await expect(toast(page, "Parked core")).toBeVisible()
    await findBranchRow(page, "docs").click({ modifiers: ["ControlOrMeta"] })
    await runAndWaitForSync(page, () => actions.getByRole("button", { name: "Unpark" }).click())
    await expect(toast(page, "Unparked docs")).toBeVisible()
    await expect(findBranchRow(page, "docs").getByTestId("parked-status")).toHaveCount(0)
    await expect(findBranchRow(page, "core").getByTestId("parked-status")).toHaveText("Parked")
  })

  test("should keep the rows in place when a drag starts, show the drag bar in view at the bottom of a long list, and take no drop on the bar from a drag that started under it", async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1100, height: 320 })
    const rows = page.getByTestId("branch-row")
    const last = rows.last()
    await last.scrollIntoViewIfNeeded()
    const lastName = (await last.getAttribute("data-branch-name"))!
    // where the row is in the content of the list: a drag that rests near the bottom of the list scrolls it, as the
    // browser does, into the room the bar gives at its end, which moves no row in the content
    const contentTop = () => last.evaluate(row => row.getBoundingClientRect().top + row.closest("[data-testid=branches-view]")!.scrollTop)
    const before = await contentTop()

    // nothing shows in the flow: the row stays under the pointer, the bar is over the bottom of the window
    await startDrag(page, last)
    const parkZone = dragBar(page).getByTestId("park-drop-zone")
    await expect(parkZone).toBeInViewport()
    await expect(dragBar(page).getByTestId("new-branch-drop-zone")).toBeInViewport()
    expect(await contentTop()).toBeCloseTo(before, 0)
    const bar = (await dragBar(page).boundingBox())!
    await runAndWaitForSync(page, () => dropAt(page, parkZone))
    await expect(toast(page, `Parked ${lastName}`)).toBeVisible()
    await runAndWaitForSync(page, () => toast(page, `Parked ${lastName}`).getByRole("button", { name: "Undo" }).click())
    await expect(parkedCard(page)).toHaveCount(0)

    // a row where the bar shows: the window ends so that its middle is the middle of the bar
    await page.getByTestId("branches-view").evaluate(main => main.scrollTo(0, 0))
    const row = rows.nth(2)
    const rowName = (await row.getAttribute("data-branch-name"))!
    const rowBox = (await row.boundingBox())!
    const barBottomGap = 320 - (bar.y + bar.height)
    await page.setViewportSize({ width: 1100, height: Math.round(rowBox.y + rowBox.height / 2 + bar.height / 2 + barBottomGap) })
    await expect(row).toBeInViewport()
    // pressed where the middle of the bar will be
    const pressAt = { x: bar.x + bar.width / 2, y: rowBox.y + rowBox.height / 2 }
    const startDragUnderBar = async () => {
      await page.mouse.move(pressAt.x, pressAt.y)
      await page.mouse.down()
      await page.mouse.move(pressAt.x + 10, pressAt.y + 4, { steps: 4 })
    }
    await startDragUnderBar()
    await expect(dragBar(page)).toHaveAttribute("data-armed", "false")
    // released at once: the bar takes nothing, the drag ends
    await page.mouse.up()
    await expect(dragBar(page)).toHaveCount(0)
    await expect(findBranchRow(page, rowName).getByTestId("parked-status")).toHaveCount(0)
    await expect(parkedCard(page)).toHaveCount(0)

    // once the pointer left the bar, it takes the drop
    await startDragUnderBar()
    await expect(dragBar(page)).toHaveAttribute("data-armed", "false")
    // onto the first row, in the window, not the title bar above it
    const first = (await rows.first().boundingBox())!
    await page.mouse.move(pressAt.x, first.y + first.height / 2, { steps: 4 })
    await expect(dragBar(page)).toHaveAttribute("data-armed", "true")
    await runAndWaitForSync(page, () => dropAt(page, dragBar(page).getByTestId("park-drop-zone")))
    await expect(toast(page, `Parked ${rowName}`)).toBeVisible()
  })

  test("should show only active branches on the stack chip of a mixed stack, link parked descendants without collapsing or clearing a filter", async ({ page }) => {
    // park cli (one fork off core): core → api → web stay active (3 branches), cli moves to Parked
    await parkWithForm(page, () => findBranchRow(page, "cli").click({ button: "right" }), "")
    await expect.poll(() => parkedRows(page)).toEqual(["cli"])

    const coreRow = findBranchRow(page, "core")
    const chip = coreRow.getByTestId("stack-chip")
    const parkedLink = coreRow.getByTestId("stack-chip-parked")
    await expect(chip).toHaveAttribute("data-stack", "expanded")
    await expect(chip).toHaveAttribute("aria-expanded", "true")
    await expect(chip).toHaveText("3 branches")
    await expect(parkedLink).toHaveText("· 1 parked")

    // collapsing hides only active descendants and summarizes only hidden active states (excluding parked)
    await chip.click()
    await expect(chip).toHaveAttribute("data-stack", "collapsed")
    await expect(chip).toHaveAttribute("aria-expanded", "false")
    await expect(findBranchRow(page, "api")).toHaveCount(0)
    await expect(findBranchRow(page, "web")).toHaveCount(0)
    await expect(chip.getByTestId("stack-chip-attention")).toHaveText("· 2 your step")
    await parkedHeader(page).hover()
    await chip.hover()
    const collapsedTooltip = openTooltip(page)
    await expect(collapsedTooltip).toContainText("2 your step")
    await expect(collapsedTooltip).not.toContainText("parked")

    // clicking · 1 parked opens the collapsed Parked card and reveals cli without expanding the stack
    await parkedHeader(page).click()
    await expect(parkedCard(page)).toHaveAttribute("data-state", "closed")
    await parkedLink.click()
    await expect(parkedCard(page)).toHaveAttribute("data-state", "open")
    await expect(findBranchRow(page, "cli")).toHaveAttribute("data-state", "open")
    await expect(chip).toHaveAttribute("data-stack", "collapsed")

    // under a filter the chip counts active branches, and revealing Parked keeps the filter active
    const filterInput = page.getByRole("textbox", { name: "Filter branches" })
    await filterInput.fill("api")
    await expect(chip).toHaveAttribute("data-stack", "filtered")
    await expect(chip).toHaveText("2 of 3 branches")
    await expect(parkedLink).toHaveText("· 1 parked")

    await parkedHeader(page).click()
    await expect(parkedCard(page)).toHaveAttribute("data-state", "closed")
    await parkedLink.click()
    await expect(parkedCard(page)).toHaveAttribute("data-state", "open")
    await expect(filterInput).toHaveValue("api")
    await expect(chip).toHaveText("2 of 3 branches")
  })

  test("should show a parked link without a collapse chevron when all descendants are parked, and omit the stack chip inside Parked", async ({ page }) => {
    // park cli and api (which parks web with it): all 3 descendants of core are parked
    await parkWithForm(page, () => findBranchRow(page, "cli").click({ button: "right" }), "")
    await parkWithForm(page, () => findBranchRow(page, "api").click({ button: "right" }), "")
    await expect.poll(async () => (await parkedRows(page)).toSorted()).toEqual(["api", "cli", "web"])

    const coreRow = findBranchRow(page, "core")
    const chip = coreRow.getByTestId("stack-chip")
    await expect(chip).toHaveAttribute("data-stack", "parked")
    await expect(chip).not.toHaveAttribute("aria-expanded")
    await expect(chip).toHaveText("3 parked")
    await expect(coreRow.getByTestId("stack-chip-parked")).toHaveCount(0)

    await chip.hover()
    const tooltip = openTooltip(page)
    await expect(tooltip).toContainText("Stack of core · 4 branches ·")
    await expect(tooltip).toContainText("3 parked · Show in Parked")
    await expect(tooltip).not.toContainText("Collapse Stack")

    // inside Parked, a parked stack root (api → web) has no stack-chip
    await expect(findBranchRow(page, "api").getByTestId("stack-chip")).toHaveCount(0)

    // clicking 3 parked opens the collapsed Parked card and reveals the first parked descendant without expanding core
    await parkedHeader(page).click()
    await expect(parkedCard(page)).toHaveAttribute("data-state", "closed")
    await expect(parkedCard(page).getByTestId("branch-row")).toHaveCount(0)
    await chip.click()
    await expect(parkedCard(page)).toHaveAttribute("data-state", "open")
    await expect(coreRow).toHaveAttribute("data-state", "closed")
    await expect(findBranchRow(page, "cli")).toHaveAttribute("data-state", "open")
    await expect(parkedCard(page).getByTestId("branch-row").and(page.locator("[data-state=open]"))).toHaveCount(1)

    // under a filter, clicking 3 parked keeps the filter and still opens Parked
    const filterInput = page.getByRole("textbox", { name: "Filter branches" })
    await filterInput.fill("core")
    await expect(chip).toHaveAttribute("data-stack", "parked")
    await expect(chip).toHaveText("3 parked")
    await parkedHeader(page).click()
    await expect(parkedCard(page)).toHaveAttribute("data-state", "closed")
    await chip.click()
    await expect(parkedCard(page)).toHaveAttribute("data-state", "open")
    await expect(filterInput).toHaveValue("core")
  })
})
