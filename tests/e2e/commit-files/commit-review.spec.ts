// @spec openspec/specs/commit/commit-review/spec.md
import type { Locator, Page } from "@playwright/test"
import type { SettingsChange } from "../../../src/lib/bindings"
import type { BranchReviewWindowData, CommitsReviewWindowData } from "../../../src/types/sub-window"
import { test as simpleTest, testWithIssueLinks, testWithUnassigned, expect } from "../fixtures/test-fixtures"
import { activityButton, activityPanel } from "../helpers/activity-helpers"
import { findBranchRow, expandBranch, expectNothingToPush, getBranchCommitRow, getPushButton, getUnassignedCommitRow } from "../helpers/branch-helpers"
import { changedParts, deletedParts, diffRows, findMarks, joinedText } from "../helpers/diff-helpers"
import { mapPointOf } from "../helpers/file-map-helpers"
import { errorLogs } from "../helpers/ipc-helpers"
import { openMarksReview } from "../helpers/marks-helpers"
import { chooseWhitespace, getCommitPreview, openCommitFilesSection, openCommitPreview } from "../helpers/preview-helpers"
import { pressAndExpectReviewOpened } from "../helpers/review-window-helpers"
import { multiSelectCommit, selectCommit } from "../helpers/selection-helpers"
import { SPLIT_DIFFS } from "../helpers/setup-options"
import {
  getEmittedEvents,
  getOpenedSubWindows,
  getSubWindowReadyOpen,
  getWindowShell,
  openLinkedSubWindow,
  openSubWindowPage,
  reopenLinkedSubWindow,
} from "../helpers/sub-window-helpers"
import type { OpenedSubWindow } from "../helpers/sub-window-helpers"
import { emitTauriEvent, runAndWaitForAnswer, waitForTauriListener } from "../helpers/sync-helpers"
import type { TestRepositoryBuilder } from "../helpers/test-repository"
import { holdCommand, waitForStorePersistence, expectClosed, openTooltip } from "../helpers/wait-helpers"
import type { RenderingUpdates } from "../setup/rendering-updates"

// the `commit_tree` template: one commit of the `session` branch, five files in nested directories
const SUBJECT = "a prompt that waits for its turn keeps the session row running"

async function openTreePreview(page: Page): Promise<Locator> {
  await expandBranch(page, findBranchRow(page, "session"))
  return await openCommitPreview(page, getBranchCommitRow(page, "session", SUBJECT))
}

/**
 * The pixels from the top of the diffs to the header of the file `name`, and whether a row of the diffs shows in the
 * gap above it (the point 5 px below the top of the diffs, in the middle)
 */
async function headerPlace(review: Locator, name: string): Promise<{ header: number; rowInGap: boolean }> {
  return review.getByTestId("diff-view").evaluate((view, fileName) => {
    const box = view.getBoundingClientRect()
    const section = view.querySelector(`[data-testid=diff-view-file][data-path$="/${fileName}"]`)!
    const header = section.querySelector("[data-testid=review-file-header]")!.getBoundingClientRect()
    const inGap = document.elementFromPoint(box.left + box.width / 2, box.top + 5)
    return { header: Math.round(header.top - box.top), rowInGap: inGap?.closest("[data-testid=diff-row]") != null }
  }, name)
}

/** The left edge of the name in each header of the diffs, in their order */
async function headerNameLefts(code: Locator): Promise<number[]> {
  const lefts: number[] = []
  for (const header of await code.getByTestId("review-file-header").all()) {
    const path = (await header.getAttribute("data-path"))!
    const box = await header.getByText(path.slice(path.lastIndexOf("/") + 1), { exact: true }).boundingBox()
    lefts.push(Math.round(box!.x))
  }
  return lefts
}

/**
 * A copy of the selection from the start of the first to the end of the last of the code cells `cells` in `scope`
 * (a part of the diffs): the text the view puts on the clipboard, and the text of each of those cells
 */
async function copyOfCells(scope: Locator, cells: string, count: number): Promise<{ text: string; lines: string[] }> {
  // the cells of a file come with its painter, after the cells of another file the test waited for: the selection
  // needs the last `count` of them
  await expect(scope.locator(cells).nth(count - 1)).toBeAttached()
  return scope.evaluate(
    (element, [selector, last]) => {
      const cells = [...element.querySelectorAll(selector)].slice(-last)
      const range = document.createRange()
      range.setStart(cells[0]!, 0)
      range.setEnd(cells.at(-1)!, cells.at(-1)!.childNodes.length)
      document.getSelection()!.removeAllRanges()
      document.getSelection()!.addRange(range)
      const data = new DataTransfer()
      element.closest("[data-testid=diff-view]")!.dispatchEvent(new ClipboardEvent("copy", { clipboardData: data, bubbles: true, cancelable: true }))
      return { text: data.getData("text/plain"), lines: cells.map(cell => cell.textContent ?? "") }
    },
    [cells, count] as const,
  )
}

/** ⌘F in the diffs of a review window, once they show `shown` (a text of the tree commit unless given): the field of the find and its count */
async function openFind(page: Page, window: Locator, shown = "SessionRowMapper"): Promise<{ code: Locator; field: Locator; count: Locator }> {
  const code = window.getByTestId("commit-review-code")
  await expect(code).toContainText(shown)
  await code.locator("[aria-label='Changes of the commit']").focus()
  await page.keyboard.press("ControlOrMeta+f")
  const field = window.getByRole("textbox", { name: "Find in the review" })
  await expect(field).toBeFocused()
  return { code, field, count: window.getByTestId("diff-find-count") }
}

function selectedFile(review: Locator): Locator {
  return review.getByRole("tree", { name: "Changed files" }).locator("[role=treeitem][aria-selected=true]")
}

/** RowMapperTest.kt, the second file of the tree commit, shown as J shows it: the footer and the tree follow, its header at the top below the gap */
async function expectSecondFileShown(review: Locator): Promise<void> {
  await expect(review.getByTestId("review-position")).toHaveText("File 2 / 5")
  await expect(selectedFile(review)).toHaveAttribute("aria-label", "RowMapperTest.kt")
  // the card at the top keeps the gap above it that the first card has
  await expect.poll(() => headerPlace(review, "RowMapperTest.kt")).toEqual({ header: 10, rowInGap: false })
}

/** Shows the review window of a branch in the page, as the app opens it */
async function showReviewWindow(page: Page, opened: OpenedSubWindow<BranchReviewWindowData>): Promise<Locator> {
  await openSubWindowPage(page, opened)
  const window = page.getByTestId("review-window")
  await expect(window).toBeVisible()
  return window
}

/** The commit a review of a branch opens at: the copy of the commit in the virtual branch */
function focusedCommit(opened: OpenedSubWindow<BranchReviewWindowData>): string {
  const commitId = opened.data.focus.commitId
  expect(commitId).toMatch(/^[0-9a-f]{40}$/)
  return commitId!
}

/**
 * D in the preview of "perf db: increase pool size to 50" of JIRA-456: the `issue_links` template has three commits
 * there, each changing one file under db/, and this is the second
 */
async function reviewPoolSizeCommit(page: Page): Promise<OpenedSubWindow<BranchReviewWindowData>> {
  await expandBranch(page, findBranchRow(page, "JIRA-456"))
  await openCommitPreview(page, getBranchCommitRow(page, "JIRA-456", "perf db: increase pool size to 50"))
  return await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1)
}

/** D on the preview of the tree commit: its review window, shown in the page */
async function openTreeReview(page: Page): Promise<Locator> {
  await openTreePreview(page)
  return showReviewWindow(page, await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1))
}

/**
 * D on the preview of the tree commit, the reads `commands` of its review window held: the window shown in the page,
 * and the release of each command in their order
 */
async function openTreeReviewHolding(page: Page, commands: readonly string[]): Promise<{ window: Locator; release: (() => void)[] }> {
  await openTreePreview(page)
  const opened = await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1)
  const release: (() => void)[] = []
  for (const command of commands) {
    release.push(await holdCommand(page, command))
  }
  return { window: await showReviewWindow(page, opened), release }
}

/** The headers of the files on the canvas of a review whose diffs are still read */
function pendingFileHeaders(window: Locator): Locator {
  return window.getByTestId("review-pending-files").getByTestId("review-file-header")
}

function findField(window: Locator): Locator {
  return window.getByRole("textbox", { name: "Find in the review" })
}

/** The find bar of the review is open, its field focused, and finds in the diffs */
async function expectFindOpened(window: Locator): Promise<void> {
  const field = findField(window)
  await expect(field).toBeFocused()
  await field.fill("val")
  await expect(window.getByTestId("diff-find-count")).toHaveText(/^\d+ results?$/)
}

/** The review window of the tree commit in a window low enough for the second file to reach the top */
async function openLowTreeReview(page: Page): Promise<Locator> {
  const viewport = page.viewportSize()!
  await page.setViewportSize({ width: viewport.width, height: 420 })
  return openTreeReview(page)
}

/**
 * Opens the review of the pool size commit in a linked window, once its page listens to the writer of the settings
 * (`settings_changed`): what the main window changes from now on reaches it as a change
 */
async function openSettledReviewWindow(page: Page): Promise<Page> {
  const window = await openLinkedSubWindow(page, await reviewPoolSizeCommit(page))
  await waitForTauriListener(window, "settings_changed")
  await expect(window.getByTestId("review-sidebar-toggle")).toHaveAttribute("aria-pressed", "true")
  return window
}

/** The next patch of `appSettings` the window sends the writer (the request of its `set_setting`) */
async function nextAppSettingsPatch(window: Page): Promise<unknown> {
  const isAppSettings = (body: { patch?: { key?: string } } | null) => body?.patch?.key === "appSettings"
  const request = await window.waitForRequest(request => request.url().endsWith("/invoke/set_setting") && isAppSettings(request.postDataJSON()))
  return (request.postDataJSON() as { patch: unknown }).patch
}

/**
 * The last change of `appSettings` the backend sent for a change of the window `page` (`settings_changed`), once its
 * value has `fields`: the window shows its own change before the writer answers it
 */
async function appSettingsChange(page: Page, fields: Record<string, unknown>): Promise<SettingsChange> {
  const last = async () => (await getEmittedEvents<SettingsChange>(page, "settings_changed")).findLast(it => it.key === "appSettings")
  await expect.poll(async () => (await last())?.value).toMatchObject(fields)
  return (await last())!
}

/** Hides the sidebar of the review window, whose patch of `appSettings` names that field alone */
async function hideSidebarSendingOnlyIt(window: Page): Promise<void> {
  const toggle = window.getByTestId("review-sidebar-toggle")
  const patch = nextAppSettingsPatch(window)
  await toggle.click()
  await expect(toggle).toHaveAttribute("aria-pressed", "false")
  expect(await patch).toEqual({ kind: "fields", key: "appSettings", fields: { reviewSidebar: false } })
}

/** The zoom the page gave its webview, 1 if none */
function webviewZoom(page: Page): Promise<number> {
  return page.evaluate(() => (window as unknown as { __e2eWebviewZoom?: number }).__e2eWebviewZoom ?? 1)
}

/** The colour a `--syntax-*` token of the theme resolves to, as `getComputedStyle` gives a colour */
async function tokenColor(review: Locator, token: string): Promise<string> {
  return review.evaluate((element, name) => {
    const probe = document.createElement("span")
    probe.style.color = `var(${name})`
    element.append(probe)
    const color = getComputedStyle(probe).color
    probe.remove()
    return color
  }, token)
}

simpleTest.describe("Commit review", () => {
  simpleTest.beforeEach(async ({ setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("commit_tree")
    await syncAndWaitForBranches()
  })

  simpleTest("should colour Kotlin as IntelliJ does: a property as a field, a declaration, an annotation, a keyword", async ({ page }) => {
    const window = await openTreeReview(page)
    const code = window.getByTestId("commit-review-code")
    // the highlighting of the backend: what IntelliJ resolves and the syntax shows, `field1` a property
    await expect(code.getByText("field1", { exact: true }).first()).toHaveCSS("color", await tokenColor(window, "--syntax-field"))
    await expect(code.getByText("map", { exact: true }).first()).toHaveCSS("color", await tokenColor(window, "--syntax-function-declaration"))
    await expect(code.getByText("@Test", { exact: true })).toHaveCSS("color", await tokenColor(window, "--syntax-annotation"))
    await expect(code.getByText("fun", { exact: true }).first()).toHaveCSS("color", await tokenColor(window, "--syntax-keyword"))
  })

  simpleTest("should show the tree beside the diffs of all files and follow J, K, N, P and the tree", async ({ page }) => {
    const preview = await openTreePreview(page)
    // D in the preview: the review in its window, at the first file; the preview closes
    const opened = await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1)
    await expectClosed(preview)
    expect(opened.title).toMatch(/^Review session · [0-9a-f]{8}$/)
    expect(opened.data).toMatchObject({ chain: ["session"], focus: { range: "own", path: null } })
    focusedCommit(opened)

    const window = await showReviewWindow(page, opened)
    // the branch of the commit in the title bar, with its actions
    await expect(window.getByTestId("branch-review-segment")).toHaveAttribute("data-name", "session")
    const position = window.getByTestId("review-position")
    const code = window.getByTestId("commit-review-code")
    // the files in the order of the tree, the first one selected
    await expect(position).toHaveText("File 1 / 5")
    await expect(selectedFile(window)).toHaveAttribute("aria-label", "RowMapper.kt")
    await expect(code).toContainText("SessionRowMapper")
    // five files are read in one look: no search of them
    await expect(window.getByRole("textbox", { name: "Filter files" })).toHaveCount(0)
    // the header of a file names itself, then its directory, as every list of changed files does
    await expect(code.getByTestId("review-file-header").first()).toContainText("RowMapper.ktplugins/editor/backend/session/catalog/src")
    // the name of each file at one x: nothing in a header stands before it but the chevron and the letter
    await expect(code.getByTestId("review-file-header")).toHaveCount(5)
    await expect.poll(async () => new Set(await headerNameLefts(code)).size).toBe(1)
    // Expand All of the header shows every unchanged line of its file
    await expect(code).not.toContainText("val field10 = 10")
    const expandAll = code.getByRole("button", { name: "Expand all unchanged lines of RowMapper.kt" })
    // its tooltip only says its name: open, it adds no description that says it again
    await expandAll.hover()
    await expect(openTooltip(page, { name: "Expand All", exact: true })).toBeVisible()
    await expect(expandAll).not.toHaveAttribute("aria-describedby")
    await expandAll.click()
    await expect(code).toContainText("val field10 = 10")
    await expect(code.getByRole("button", { name: "Expand all unchanged lines of RowMapper.kt" })).toHaveCount(0)

    // a window low enough for the second file to reach the top
    const viewport = page.viewportSize()!
    await page.setViewportSize({ width: viewport.width, height: 420 })
    await code.locator("[aria-label='Changes of the commit']").focus()
    await page.keyboard.press("j")
    await expectSecondFileShown(window)
    // its header in its place casts no shadow
    const testHeader = code.locator('[data-testid=review-file-header][data-path$="/RowMapperTest.kt"]')
    await expect(testHeader).toHaveCSS("box-shadow", "none")
    // its header stuck while its rows scroll under it: the same gap, never the rows above it, and a shadow under it
    await window.getByTestId("diff-view").evaluate(view => view.scrollBy(0, 120))
    await expect.poll(() => headerPlace(window, "RowMapperTest.kt")).toEqual({ header: 10, rowInGap: false })
    await expect(testHeader).not.toHaveCSS("box-shadow", "none")
    await page.setViewportSize(viewport)
    await page.keyboard.press("k")
    await expect(position).toHaveText("File 1 / 5")

    // the blocks of changed lines: two in RowMapper.kt, then the next file
    await page.keyboard.press("n")
    await page.keyboard.press("n")
    await expect(position).toHaveText("File 1 / 5")
    await page.keyboard.press("n")
    await expect(position).toHaveText("File 2 / 5")
    await page.keyboard.press("p")
    await expect(position).toHaveText("File 1 / 5")

    // a file of the tree scrolls the diffs to it, also the last one
    await window.getByRole("treeitem", { name: "README.md" }).click()
    await expect(position).toHaveText("File 5 / 5")
    await expect(code).toContainText("one row each")

    // the view of the diffs is in the title bar of the window
    await window.getByRole("button", { name: "Unified" }).click()
    await expect(window.getByRole("button", { name: "Unified" })).toHaveAttribute("aria-pressed", "true")
  })

  simpleTest("should end a long card with a line naming the next file, which a click shows as J does, and the last card with the end of the review", async ({ page }) => {
    const window = await openLowTreeReview(page)
    const code = window.getByTestId("commit-review-code")
    const position = window.getByTestId("review-position")
    const mapper = code.locator('[data-testid=diff-view-file][data-path$="/RowMapper.kt"]')
    await expect(position).toHaveText("File 1 / 5")
    // its two changes, the 30 lines between them folded: a short card, whose end the header is near, has no line
    await expect(mapper.getByTestId("review-file-header")).toBeVisible()
    await expect(mapper.getByTestId("review-card-end")).toHaveCount(0)

    // all its lines shown, it is a long card: its end names the next file as its header does, its name and its
    // directory, and the key that shows it
    await code.getByRole("button", { name: "Expand all unchanged lines of RowMapper.kt" }).click()
    const next = mapper.getByRole("button", { name: "Next: RowMapperTest.kt plugins/editor/backend/session/catalog/testSrc", exact: true })
    await expect(next).toHaveText("Next:RowMapperTest.ktplugins/editor/backend/session/catalog/testSrcJ")
    // never in a copy of the code
    await expect(mapper.getByTestId("diff-view-footer")).toHaveCSS("user-select", "none")
    // a click shows the next file as J does: its header at the top, the tree and the footer follow, the focus in the
    // diffs, so J goes on from there
    await next.click()
    await expectSecondFileShown(window)
    await expect(code.locator("[aria-label='Changes of the commit']")).toBeFocused()
    await page.keyboard.press("j")
    await expect(position).toHaveText("File 3 / 5")

    // the last card ends the review
    await window.getByRole("treeitem", { name: "README.md" }).click()
    await expect(position).toHaveText("File 5 / 5")
    await expect(code.locator("[data-testid=diff-view-file][data-path='README.md']").getByTestId("review-card-end")).toHaveText("End of the review")
  })

  simpleTest("should observe the size of the map of the files once as the review opens, however often its diffs lay out", async ({ page }) => {
    // the observers the review window makes of the track of the map, each once however often it observes it anew (an
    // observer of the page lets go an element a change touched in its report, and observes it again, observeSize)
    await page.addInitScript(() => {
      const counts = globalThis as unknown as { mapObservations?: number }
      const counted = new WeakSet<ResizeObserver>()
      globalThis.ResizeObserver = class extends globalThis.ResizeObserver {
        override observe(target: Element, options?: ResizeObserverOptions): void {
          if (target instanceof HTMLElement && target.dataset.testid === "review-file-map-track" && !counted.has(this)) {
            counted.add(this)
            counts.mapObservations = (counts.mapObservations ?? 0) + 1
          }
          super.observe(target, options)
        }
      }
    })
    const window = await openLowTreeReview(page)
    const code = window.getByTestId("commit-review-code")
    // the diffs lay out as they open, then again for every line of a file
    await code.getByRole("button", { name: "Expand all unchanged lines of RowMapper.kt" }).click()
    const map = code.getByTestId("review-file-map")
    await expect(map).toHaveAttribute("data-sections", "5")
    await expect(map).toHaveAttribute("data-current", /\/RowMapper\.kt$/)
    expect(await map.evaluate(() => (globalThis as unknown as { mapObservations?: number }).mapObservations)).toBe(1)
    // it observed the scroller as it mounted: a map that mounts before it logs so and observes a frame later
    expect((await errorLogs(page)).map(entry => entry.line)).not.toContain("The map of the files mounted before the scroller of its view")
  })

  simpleTest(
    "should scroll the diffs with a map of the files in place of their scrollbar: a click shows the file under it, the hover names it, the thumb drags and follows",
    async ({ page }) => {
      const window = await openLowTreeReview(page)
      const code = window.getByTestId("commit-review-code")
      const view = code.getByTestId("diff-view")
      const map = code.getByTestId("review-file-map")
      const thumb = map.getByTestId("review-file-map-thumb")
      const position = window.getByTestId("review-position")
      const section = (name: string) => code.locator(`[data-testid=diff-view-file][data-path$="/${name}"]`)
      const scrollTop = () => view.evaluate(element => element.scrollTop)
      await code.getByRole("button", { name: "Expand all unchanged lines of RowMapper.kt" }).click()
      // the map stands for the scrollbar of the diffs, a section for each file
      await expect(view).toHaveCSS("scrollbar-width", "none")
      await expect(map).toHaveAttribute("data-sections", "5")
      await expect(map).toHaveAttribute("data-current", /\/RowMapper\.kt$/)

      // the hover names the file at the place, its directory after it
      const second = await mapPointOf(section("RowMapperTest.kt"))
      await page.mouse.move(second.x, second.y)
      const tip = map.getByTestId("review-file-map-tip")
      await expect(tip).toContainText("RowMapperTest.kt")
      await expect(tip).toContainText("testSrc")
      // beside the pointer, its middle at the height of it
      await expect
        .poll(async () => {
          const box = (await tip.boundingBox())!
          return Math.abs(box.y + box.height / 2 - second.y)
        })
        .toBeLessThan(1)
      // a click shows it as a row of the tree does: its header at the top, the tree and the footer follow; the diffs take
      // the focus, so J goes on from there
      await page.mouse.click(second.x, second.y)
      await expectSecondFileShown(window)
      await expect(map).toHaveAttribute("data-current", /\/RowMapperTest\.kt$/)
      await expect(code.locator("[aria-label='Changes of the commit']")).toBeFocused()
      await page.keyboard.press("j")
      await expect(position).toHaveText("File 3 / 5")

      // the thumb is the window of the view: it follows the wheel over the diffs, at the scale of the map; a row shows the
      // card of its file, the commit at the top of the document above the view
      await window.getByRole("treeitem", { name: "RowMapper.kt" }).click()
      await expect(position).toHaveText("File 1 / 5")
      await expect.poll(scrollTop).toBeGreaterThan(0)
      const start = await scrollTop()
      const scale = await view.evaluate(element => element.parentElement!.querySelector("[data-testid=review-file-map-track]")!.clientHeight / element.scrollHeight)
      const atTop = (await thumb.boundingBox())!.y
      const box = (await view.boundingBox())!
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
      await page.mouse.wheel(0, 200)
      await expect.poll(scrollTop).toBe(start + 200)
      await expect.poll(async () => (await thumb.boundingBox())!.y - atTop).toBeCloseTo(200 * scale, 0)

      // a drag of the thumb scrolls the diffs by the scale of the map
      const drag = async (by: number) => {
        const handle = (await thumb.boundingBox())!
        await page.mouse.move(handle.x + handle.width / 2, handle.y + 4)
        await page.mouse.down()
        // dragged, it is darker than under the pointer
        await expect(thumb).toHaveAttribute("data-dragging", "")
        await page.mouse.move(handle.x + handle.width / 2, handle.y + 4 + by, { steps: 3 })
        await page.mouse.up()
        await expect(thumb).not.toHaveAttribute("data-dragging")
      }
      await drag(10)
      await expect.poll(scrollTop).toBeCloseTo(start + 200 + 10 / scale, -1)
      // to the end: past the end of the document the last file is at the top, the space below it empty; the tree, the
      // position and the map follow it
      await drag(1000)
      await expect.poll(scrollTop).toBe(await view.evaluate(element => element.scrollHeight - element.clientHeight))
      const fileAtTop = await view.evaluate(element => {
        const at = element.getBoundingClientRect()
        const path = document
          .elementFromPoint(at.left + at.width / 2, at.top + 30)!
          .closest("[data-testid=diff-view-file]")!
          .getAttribute("data-path")!
        return path.slice(path.lastIndexOf("/") + 1)
      })
      expect(fileAtTop).toBe("README.md")
      await expect(selectedFile(window)).toHaveAttribute("aria-label", "README.md")
      await expect(position).toHaveText("File 5 / 5")
      await expect(map).toHaveAttribute("data-current", "README.md")
    },
  )

  simpleTest("should give the sidebar the width of its names, and hide and show it with F and its button, the choice kept", async ({ page }) => {
    await page.setViewportSize({ width: 2000, height: 1000 })
    const window = await openTreeReview(page)
    const sidebar = window.getByTestId("review-sidebar")
    const toggle = window.getByTestId("review-sidebar-toggle")
    // 24rem in a maximized window, not a share of it
    await expect.poll(async () => Math.round((await sidebar.boundingBox())?.width ?? 0)).toBe(384)
    await expect(window.getByTestId("review-window-footer")).toContainText("FSidebar")
    await expect(toggle).toHaveAttribute("aria-pressed", "true")

    await window.locator("[aria-label='Changes of the commit']").focus()
    await page.keyboard.press("f")
    await expect(sidebar).toHaveCount(0)
    await expect(toggle).toHaveAttribute("aria-pressed", "false")
    await waitForStorePersistence(page, "appSettings", settings => (settings as { reviewSidebar?: boolean } | undefined)?.reviewSidebar === false)
    // the choice stays for the next review: no window brings the sidebar back by itself
    await page.reload()
    await expect(page.getByTestId("review-window").getByTestId("review-sidebar-toggle")).toHaveAttribute("aria-pressed", "false")
    await expect(page.getByTestId("review-sidebar")).toHaveCount(0)
    await page.getByTestId("review-sidebar-toggle").click()
    await expect(page.getByTestId("review-sidebar")).toBeVisible()
  })

  simpleTest("should copy the lines of a selection of the diffs from the model in Inline, without the deleted parts and the line numbers", async ({ page }) => {
    const window = await openTreeReview(page)
    const code = window.getByTestId("commit-review-code")
    const mapper = code.locator('[data-testid=diff-view-file][data-path$="/RowMapper.kt"]')
    // the last three rows of RowMapper.kt: `val field30`, the row of the similar pair of `map`, `}`
    const pair = diffRows(mapper, "inline")
    await expect.poll(() => joinedText(deletedParts(pair))).toBe("Row = Row")
    const copied = await copyOfCells(mapper, "[data-testid=diff-code][data-side]", 3)
    // the row shows the deleted `Row = Row` struck through; the copy is the new line
    expect(copied.text).toBe("  val field30 = 30\n  fun map(state: String): SessionRow = SessionRow(state)\n}")
  })

  simpleTest("should find a text in the diffs from the model, also in the folded lines, with ⌘F, Enter and Escape", async ({ page }) => {
    const window = await openTreeReview(page)
    const { code, field, count } = await openFind(page, window)
    // line 11 of RowMapper.kt lies in a fold: only the find in the folded lines sees it
    await field.fill("field10")
    await expect(count).toHaveText("No results")
    await window.getByText("In folded lines").click()
    await expect(count).toHaveText("1 result")
    // Enter goes to the hit: its fold opens, the hit is marked
    await field.press("Enter")
    await expect(count).toHaveText("1 of 1")
    await expect(findMarks(code, "current")).toHaveText("field10")
    await expect(code).toContainText("val field10 = 10")

    // Escape closes the find, the diffs keep the focus
    await field.press("Escape")
    await expect(window.getByTestId("diff-find-bar")).toHaveCount(0)
    await expect(code.locator("[aria-label='Changes of the commit']")).toBeFocused()
    await expect(findMarks(code)).toHaveCount(0)
  })

  simpleTest("should find a text in the deleted parts of an Inline row, struck through, and in the deleted rows of Unified", async ({ page }) => {
    const window = await openTreeReview(page)
    const { code, field, count } = await openFind(page, window)
    const mapper = code.locator('[data-testid=diff-view-file][data-path$="/RowMapper.kt"]')

    // Inline, the default. `: Row = Row(` stood in the old line of `map` alone: the row shows `: ` and `(` from the new
    // line and strikes `Row = Row` through between them, and the hit marks all three
    await field.fill(": Row = Row(")
    await expect(count).toHaveText("1 result")
    const pair = diffRows(mapper, "inline")
    await field.press("Enter")
    await expect(count).toHaveText("1 of 1")
    await expect.poll(() => joinedText(pair.locator("[data-inline-deleted][data-hit=current]"))).toBe("Row = Row")
    await expect.poll(() => joinedText(findMarks(pair, "current"))).toBe(": Row = Row(")
    // the text the two lines share is found once, in the new line; the deleted part and the inserted one each on its own
    await field.fill("fun map(state")
    await expect(count).toHaveText("1 result")
    await field.fill("Row(state)")
    await expect(count).toHaveText("2 results")
    // the deleted `Row` before the inserted `SessionRow`, as the row reads
    await field.press("Enter")
    await expect.poll(() => joinedText(findMarks(pair, "current"))).toBe("Row(state)")
    await expect.poll(() => joinedText(pair.locator("[data-inline-deleted][data-hit=current]"))).toBe("Row")
    await field.press("Enter")
    await expect(count).toHaveText("2 of 2")
    await expect(pair.locator("[data-inline-deleted][data-hit=current]")).toHaveCount(0)

    // Unified: the old line is a deleted row, found there
    await window.getByRole("button", { name: "Unified" }).click()
    await field.fill(": Row = Row(")
    await expect(count).toHaveText("1 result")
    await expect.poll(() => joinedText(mapper.locator("[data-testid=diff-row][data-kind=deleted] [data-hit]"))).toBe(": Row = Row(")
    await expect(mapper.locator("[data-testid=diff-row][data-kind=added] [data-hit]")).toHaveCount(0)
  })

  simpleTest("should open find from the file tree and step results there with ⌘F and ⌘G @webkit", async ({ page }) => {
    const window = await openTreeReview(page)
    const item = window.getByRole("tree", { name: "Changed files" }).getByRole("treeitem").first()
    await item.focus()
    await expect(item).toBeFocused()

    await page.keyboard.press("ControlOrMeta+f")
    const field = window.getByRole("textbox", { name: "Find in the review" })
    await expect(field).toBeFocused()
    const count = window.getByTestId("diff-find-count")
    await field.fill("val")
    await expect(count).toHaveText(/^\d+ results?$/)
    const total = Number((await count.textContent())?.split(" ")[0])
    expect(total).toBeGreaterThan(1)

    await field.press("Enter")
    await expect(count).toHaveText(`1 of ${total}`)
    await item.focus()
    await expect(item).toBeFocused()
    await page.keyboard.press("ControlOrMeta+g")
    await expect(count).toHaveText(`2 of ${total}`)
    await page.keyboard.press("ControlOrMeta+Shift+g")
    await expect(count).toHaveText(`1 of ${total}`)
  })

  simpleTest("should open find by ⌘F pressed in the file tree before the diffs of the review came, once they come @webkit", async ({ page }) => {
    // the diffs of the review wait: its tree shows the files, the canvas their headers alone
    const { window, release } = await openTreeReviewHolding(page, ["get_file_diffs"])
    const item = window.getByRole("tree", { name: "Changed files" }).getByRole("treeitem").first()
    await item.focus()
    await expect(item).toBeFocused()
    await expect(pendingFileHeaders(window)).toHaveCount(5)

    // no diffs, so no find bar to open yet: the key is kept, the focus stays in the tree
    await page.keyboard.press("ControlOrMeta+f")
    await expect(pendingFileHeaders(window)).toHaveCount(5)
    await expect(findField(window)).toHaveCount(0)
    await expect(item).toBeFocused()

    // the diffs come: the find bar opens with them, its field focused, and finds in them
    release[0]!()
    await expectFindOpened(window)
  })

  simpleTest("should open find by ⌘F pressed while the review still reads its files, once its diffs come @webkit", async ({ page }) => {
    // neither the files nor the diffs of the review are read: its frame has the focus, the canvas says that it loads
    const { window, release } = await openTreeReviewHolding(page, ["get_commit_files", "get_file_diffs"])
    await expect(window.getByText("Loading changes…")).toBeVisible()
    await expect(window.getByTestId("commit-review")).toBeFocused()
    await page.keyboard.press("ControlOrMeta+f")

    // the files come: their headers show, still no diffs and no find bar
    release[0]!()
    await expect(pendingFileHeaders(window)).toHaveCount(5)
    await expect(findField(window)).toHaveCount(0)

    // the diffs come: the find bar opens with them
    release[1]!()
    await expectFindOpened(window)
  })

  simpleTest("should open the review at a file with Enter in the tree, and with the footer button", async ({ page }) => {
    const preview = await openTreePreview(page)
    await openCommitFilesSection(preview)
    await preview.getByRole("treeitem", { name: "plugins/editor" }).focus()
    // plugins/editor, backend/session, catalog, src, RowMapper.kt, testSrc, RowMapperTest.kt
    for (let i = 0; i < 6; i++) {
      await page.keyboard.press("ArrowDown")
    }
    await expect(preview.getByRole("treeitem", { name: "RowMapperTest.kt" })).toBeFocused()
    const atFile = await pressAndExpectReviewOpened(page, () => page.keyboard.press("Enter"), 1)
    await expectClosed(preview)
    expect(atFile.data.focus.path).toBe("plugins/editor/backend/session/catalog/testSrc/RowMapperTest.kt")

    // the footer button: the first file
    await openCommitPreview(page, getBranchCommitRow(page, "session", SUBJECT))
    expect((await pressAndExpectReviewOpened(page, () => preview.getByTestId("commit-review-toggle").click(), 2)).data.focus.path).toBeNull()
    await expectClosed(preview)

    const window = await showReviewWindow(page, atFile)
    await expect(window.getByTestId("review-position")).toHaveText("File 2 / 5")
    await expect(selectedFile(window)).toHaveAttribute("aria-label", "RowMapperTest.kt")
  })
})

simpleTest.describe("Commit review in Split", () => {
  simpleTest.beforeEach(async ({ setupRepo, syncAndWaitForBranches }) => {
    // Split stored: the default is Inline, one column
    await setupRepo("commit_tree", SPLIT_DIFFS)
    await syncAndWaitForBranches()
  })

  simpleTest("should drag the divider of the sides of Split, keep its share, and make the sides equal with a double click", async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 900 })
    const window = await openTreeReview(page)
    const code = window.getByTestId("diff-view")
    await expect(diffRows(window, "changed").first()).toBeVisible()
    // the painter paints a row anew when its texts arrive or the layout changes, so a handle of a row can be detached
    // the moment after it was found: every look finds the row and measures it in one step of the page, and twice a
    // rendering update apart (never a `requestAnimationFrame`, a timer of the test clock), so it also tells whether
    // the rows still move
    const firstRow = () =>
      window.evaluate(async review => {
        const measure = () => {
          const row = review.querySelector("[data-testid=diff-row][data-kind=changed]")!
          const [left, right] = [...row.children].map(half => half.getBoundingClientRect())
          return { share: left!.width / row.getBoundingClientRect().width, divider: { x: right!.x, y: right!.y + right!.height / 2 } }
        }
        const before = measure()
        await (globalThis as unknown as RenderingUpdates).__renderingUpdate()
        const after = measure()
        return { ...after, still: before.divider.x === after.divider.x && before.divider.y === after.divider.y }
      })
    const share = async () => (await firstRow()).share
    await expect.poll(share).toBeCloseTo(0.5, 2)
    // the divider is the line between the halves of a row, taken once the rows have stopped moving: the font of the
    // code has loaded, every diff is read, and two frames give one point, else the press misses the 4 px to each side
    // of the line
    const line = async () => {
      await page.evaluate(() => document.fonts.ready.then(() => undefined))
      await expect(code).not.toHaveAttribute("aria-busy", "true")
      let at = { x: 0, y: 0 }
      await expect
        .poll(async () => {
          const row = await firstRow()
          at = row.divider
          return row.still
        })
        .toBe(true)
      return at
    }

    const at = await line()
    await page.mouse.move(at.x, at.y)
    await page.mouse.down()
    // the press took the divider, where a miss would show only as a share that never moved
    await expect(code).toHaveAttribute("data-dragging")
    await page.mouse.move(at.x - 300, at.y, { steps: 5 })
    await page.mouse.up()
    await expect(code).not.toHaveAttribute("data-dragging")
    await expect.poll(share).toBeLessThan(0.35)
    const dragged = await share()
    await waitForStorePersistence(page, "diffView", settings => Math.abs(((settings as { splitRatio?: number } | undefined)?.splitRatio ?? 0.5) - dragged) < 0.01)

    // IntelliJ's DiffSplitter: a double click makes the sides equal
    const moved = await line()
    await page.mouse.dblclick(moved.x, moved.y)
    await expect.poll(share).toBeCloseTo(0.5, 2)
  })

  simpleTest("should copy the lines of a selection of the diffs from the model, one side in Split, without the line numbers", async ({ page }) => {
    const window = await openTreeReview(page)
    const code = window.getByTestId("commit-review-code")
    const newSide = code.locator('[data-testid=diff-side][data-side="1"] [data-testid=diff-code][data-side]')
    await expect(newSide.nth(2)).toBeVisible()
    // a press on the new side keeps the selection there; the copy reads the lines of the rows from the texts: the
    // last three rows of the new side of the first file
    await newSide.nth(0).click()
    const copied = await copyOfCells(code.getByTestId("diff-view-file").first(), '[data-testid=diff-side][data-side="1"] [data-testid=diff-code][data-side]', 3)
    expect(copied.text).toBe(copied.lines.join("\n"))
    expect(copied.text.split("\n")).toHaveLength(3)
  })

  // WebKit clears the selection as the focus leaves the diffs, and the painter puts back the ends it kept as the focus
  // returns; a repaint in between may have taken the nodes of their offsets (here by hand, as no step of a test times it)
  simpleTest("should drop a selection of the diffs whose text changed while the focus was away, as it comes back @webkit", async ({ page }) => {
    const window = await openTreeReview(page)
    const code = window.getByTestId("commit-review-code")
    const tree = window.getByRole("tree", { name: "Changed files" }).getByRole("treeitem").first()
    const diffs = code.locator("[aria-label='Changes of the commit']")
    await expect(code.locator('[data-testid=diff-side][data-side="1"] [data-testid=diff-code][data-side]').nth(1)).toBeVisible()
    // the painter replaces the element of a row as its tokens arrive: the cell is the one the selection holds, kept in
    // the page, and the test goes on only while it is still in the view
    await expect(async () => {
      await diffs.focus()
      const selected = await window.evaluate(async () => {
        const cell = document.querySelectorAll('[data-testid=diff-side][data-side="1"] [data-testid=diff-code][data-side]')[1]!
        const changed = new Promise(resolve => document.addEventListener("selectionchange", resolve, { once: true }))
        document.getSelection()!.selectAllChildren(cell)
        await changed
        ;(window as unknown as { selectedCell: Element }).selectedCell = cell
        return document.getSelection()!.toString().length
      })
      expect(selected).toBeGreaterThan(3)
      await tree.focus()
      // the cell the selection was in is painted again without the text it had (here emptied)
      expect(
        await window.evaluate(() => {
          const cell = (window as unknown as { selectedCell: Element }).selectedCell
          cell.replaceChildren()
          return cell.isConnected
        }),
      ).toBe(true)
    }).toPass()
    // the focus is back: no selection past the end of the text (an uncaught error of the page would fail the test)
    await diffs.focus()
    await expect(diffs).toBeFocused()
    expect(
      await window.evaluate(
        () =>
          (document.getSelection()?.focusOffset ?? 0) <= (document.getSelection()?.focusNode?.childNodes.length ?? 0) ||
          document.getSelection()?.focusNode?.nodeType === Node.TEXT_NODE,
      ),
    ).toBe(true)
  })

  simpleTest("should find a text on both sides of a change in Split", async ({ page }) => {
    const window = await openTreeReview(page)
    const { code, field, count } = await openFind(page, window)
    // `Row = Row(state)` of the old side of RowMapper.kt, `SessionRow = SessionRow(state)` of the new one
    await field.fill("Row(state)")
    await expect(count).toHaveText("2 results")
    const mapper = code.locator('[data-testid=diff-view-file][data-path$="/RowMapper.kt"]')
    await expect.poll(() => joinedText(mapper.locator('[data-testid=diff-side][data-side="0"] [data-hit]'))).toBe("Row(state)")
    await expect.poll(() => joinedText(mapper.locator('[data-testid=diff-side][data-side="1"] [data-hit]'))).toBe("Row(state)")
  })
})

simpleTest("should colour TSX as IntelliJ does: a name by its declaration, a component, a method, the brackets of a tag", async ({ page, setupRepo, syncAndWaitForBranches }) => {
  // the `script_colors` template: one commit of `colors` adds src/Counter.tsx
  await setupRepo("script_colors")
  await syncAndWaitForBranches()
  await expandBranch(page, findBranchRow(page, "colors"))
  await openCommitPreview(page, getBranchCommitRow(page, "colors", "add the counter"))
  const window = await showReviewWindow(page, await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1))
  const code = window.getByTestId("commit-review-code")
  await expect(code).toContainText("useState(start)")
  const colorOf = (text: string) => code.getByText(text, { exact: true }).first()
  // an imported function the file calls, a parameter, a local variable, a component, a method at its call
  await expect(colorOf("useState")).toHaveCSS("color", await tokenColor(window, "--syntax-global-function"))
  await expect(colorOf("setCount")).toHaveCSS("color", await tokenColor(window, "--syntax-local-variable"))
  await expect(colorOf("Button")).toHaveCSS("color", await tokenColor(window, "--syntax-component-tag"))
  await expect(colorOf("toFixed")).toHaveCSS("color", await tokenColor(window, "--syntax-method"))
  // a parameter is underlined in the light scheme of the browser, as `JS.PARAMETER` of IntelliJ Light
  await expect(colorOf("start")).toHaveCSS("text-decoration-line", "underline")
  await expect(colorOf("</")).toHaveCSS("color", await tokenColor(window, "--syntax-tag-bracket"))
})

simpleTest("should colour C# as Rider does: a field, a declaration, an attribute, a keyword, an escape", async ({ page, setupRepo, syncAndWaitForBranches }) => {
  // the `csharp_colors` template: one commit of `colors` adds src/Box.cs
  await setupRepo("csharp_colors")
  await syncAndWaitForBranches()
  await expandBranch(page, findBranchRow(page, "colors"))
  await openCommitPreview(page, getBranchCommitRow(page, "colors", "add the box"))
  const window = await showReviewWindow(page, await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1))
  const code = window.getByTestId("commit-review-code")
  await expect(code).toContainText("public void Add()")
  const colorOf = (text: string) => code.getByText(text, { exact: true }).first()
  // the backend's highlighting from Roslyn's tree: a field and its use, a method's declaration, an attribute
  await expect(colorOf("count")).toHaveCSS("color", await tokenColor(window, "--syntax-field"))
  await expect(colorOf("Add")).toHaveCSS("color", await tokenColor(window, "--syntax-function-declaration"))
  await expect(colorOf("Serializable")).toHaveCSS("color", await tokenColor(window, "--syntax-annotation"))
  await expect(colorOf("sealed")).toHaveCSS("color", await tokenColor(window, "--syntax-keyword"))
  await expect(colorOf("\\t")).toHaveCSS("color", await tokenColor(window, "--syntax-escape"))
})

simpleTest("should strike a deleted file through, never its status letter, in the tree and above its diff", async ({ page, setupRepo, syncAndWaitForBranches }) => {
  // the `commit_deleted` template: one commit of `cleanup` deletes src/LegacyMapper.kt and changes src/Mapper.kt
  await setupRepo("commit_deleted")
  await syncAndWaitForBranches()
  await expandBranch(page, findBranchRow(page, "cleanup"))
  const preview = await openCommitPreview(page, getBranchCommitRow(page, "cleanup", "drop the legacy mapper"))
  await openCommitFilesSection(preview)

  const expectStruckName = async (file: Locator) => {
    await expect(file.getByText("LegacyMapper.kt", { exact: true })).toHaveCSS("text-decoration-line", "line-through")
    await expect(file.getByText("D", { exact: true })).toHaveCSS("text-decoration-line", "none")
  }
  // the tree of the preview, beside a modified file that is not struck through
  await expectStruckName(preview.getByRole("treeitem", { name: "LegacyMapper.kt" }))
  await expect(preview.getByRole("treeitem", { name: "Mapper.kt", exact: true }).getByText("Mapper.kt", { exact: true })).toHaveCSS("text-decoration-line", "none")

  // the header of its diff in the review window
  const window = await showReviewWindow(page, await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1))
  await expectStruckName(window.locator("[data-testid=review-file-header][data-path='src/LegacyMapper.kt']"))
})

testWithIssueLinks("should keep the Activity panel the main window opened when a review window hides its sidebar right after", async ({ page, testStore }) => {
  await page.setViewportSize({ width: 2000, height: 1000 })
  // a push, so that the main window has activity to show
  const pushed = findBranchRow(page, "ABC-123")
  await runAndWaitForAnswer(page, "execute", () => getPushButton(pushed).click())
  await expectNothingToPush(pushed)
  const opened = await reviewPoolSizeCommit(page)

  // the main window opens its panel while the page of the review window still loads: a change after its snapshot
  await activityButton(page).click()
  await expect(activityPanel(page)).toBeVisible()
  const panel = await appSettingsChange(page, { activityPanel: true })
  expect(panel.origin).toBe("main")
  expect(panel.version).toBeGreaterThan(opened.storeVersion ?? 0)
  // the load of the page takes it, and the window shows; then it hides its sidebar right after
  const window = await openLinkedSubWindow(page, opened)
  await expect.poll(() => getSubWindowReadyOpen(window)).toBe(1)
  await expect(window.getByTestId("review-sidebar-toggle")).toHaveAttribute("aria-pressed", "true")
  // the window sends only the field it changed, so the writer keeps the panel of the main window
  await hideSidebarSendingOnlyIt(window)
  const sidebar = await appSettingsChange(window, { reviewSidebar: false, activityPanel: true })
  expect(sidebar.origin).toBe("review")
  expect(sidebar.version).toBeGreaterThan(panel.version)
  await expect.poll(() => testStore.get("appSettings")).toMatchObject({ reviewSidebar: false, activityPanel: true })
  await expect(activityPanel(page)).toBeVisible()
})

testWithIssueLinks("should follow Actual Size of the main window in a review window that changed another field in between", async ({ page }) => {
  const window = await openSettledReviewWindow(page)
  const toggle = window.getByTestId("review-sidebar-toggle")

  // the main window zooms in, and the review window hides its sidebar
  await emitTauriEvent(page, "zoom", "in")
  await expect.poll(() => webviewZoom(page)).toBe(1.1)
  const zoomIn = await appSettingsChange(page, { zoom: 1.1 })
  await hideSidebarSendingOnlyIt(window)
  // the writer's change of the zoom reaches the review window, and its own change keeps the zoom, at a later version
  await expect.poll(() => webviewZoom(window)).toBe(1.1)
  const sidebar = await appSettingsChange(window, { zoom: 1.1, reviewSidebar: false })
  expect(sidebar.origin).toBe("review")
  expect(sidebar.version).toBeGreaterThan(zoomIn.version)

  // Actual Size: the zoom goes back to its default, which reaches the review window too, newer than its own change
  await emitTauriEvent(page, "zoom", "reset")
  await expect.poll(() => webviewZoom(page)).toBe(1)
  await expect.poll(() => webviewZoom(window)).toBe(1)
  expect((await appSettingsChange(page, { zoom: 1 })).version).toBeGreaterThan(sidebar.version)
  await expect(toggle).toHaveAttribute("aria-pressed", "false")
})

testWithIssueLinks("should switch the commit of a review with Alt and the arrows", async ({ page }) => {
  const opened = await reviewPoolSizeCommit(page)
  // the branch, at the commit
  expect(opened.data).toMatchObject({ chain: ["JIRA-456"], focus: { range: "own", path: null } })
  focusedCommit(opened)

  const window = await showReviewWindow(page, opened)
  const position = window.getByTestId("review-position")
  await expect(position).toHaveText("Commit 2 / 3 · File 1 / 1")
  await expect(window.getByTestId("range-review-commit-header")).toContainText("perf db: increase pool size to 50")
  await expect(window.getByTestId("commit-review-code")).toContainText("size: 50")

  await page.keyboard.press("Alt+ArrowDown")
  await expect(window.getByTestId("range-review-commit-header")).toContainText("Fix database connection pool timeout")
  await expect(position).toHaveText("Commit 3 / 3 · File 1 / 1")
  await expect(window.getByTestId("review-window-footer")).toContainText("EscClose")
})

testWithIssueLinks("should show the files while the patch is read, settle with the diffs, and step to a commit read beside it", async ({ page }) => {
  const opened = await reviewPoolSizeCommit(page)
  // the window's own reads of diffs, and the diffs of its commit held
  const diffReads: unknown[] = []
  let release!: () => void
  const review = await openLinkedSubWindow(page, opened, {
    beforeLoad: async window => {
      window.on("request", request => {
        if (request.url().endsWith("/invoke/get_file_diffs")) {
          diffReads.push(request.postDataJSON())
        }
      })
      release = await holdCommand(window, "get_file_diffs")
    },
  })

  // the tree and the header of the file while the engine reads the diffs; the window waits for the diffs to show
  await expect(review.getByRole("tree", { name: "Changed files" })).toBeVisible()
  await expect(review.getByTestId("review-pending-files").getByTestId("review-file-header")).toHaveCount(1)
  // its shell is said with its title row: the backend counts the 300 ms of its content from it, not from the load
  await expect.poll(() => getWindowShell(review)).toMatchObject({ titleRows: 1 })
  expect(await getSubWindowReadyOpen(review)).toBeNull()

  release()
  await expect(review.getByTestId("commit-review-code")).toContainText("size: 50")
  await expect(review.getByTestId("review-pending-files")).toBeHidden()
  await expect.poll(() => getSubWindowReadyOpen(review)).toBe(1)

  // the commits before and after it were read with it: ⌥↓ shows the next one without a read
  await expect.poll(() => diffReads.length).toBe(3)
  await review.keyboard.press("Alt+ArrowDown")
  await expect(review.getByTestId("range-review-commit-header")).toContainText("Fix database connection pool timeout")
  await expect(review.getByTestId("commit-review-code")).toBeVisible()
  expect(diffReads).toHaveLength(3)
})

testWithIssueLinks("should review a commit of a row in its window with D and with the item of its menu", async ({ page }) => {
  await expandBranch(page, findBranchRow(page, "JIRA-456"))
  const row = getBranchCommitRow(page, "JIRA-456", "perf db: increase pool size to 50")
  const preview = getCommitPreview(page)

  // D over the row: its review in the window, no preview; the branch row under it was not reviewed
  await row.hover()
  const byKey = await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1)
  expect(byKey.title).toMatch(/^Review JIRA-456 · [0-9a-f]{8}$/)
  const commitId = focusedCommit(byKey)
  await expectClosed(preview)

  // Review Changes, the only review item of the row's menu, first
  await row.click({ button: "right" })
  await expect(page.getByRole("menuitem").first()).toHaveText("Review ChangesD")
  await expect(page.getByRole("menuitem", { name: "Open in Window" })).toHaveCount(0)
  expect((await pressAndExpectReviewOpened(page, () => page.getByRole("menuitem", { name: "Review Changes" }).click(), 2)).data.focus).toMatchObject({ commitId, path: null })
  await expectClosed(page.getByRole("menu"))

  // an open menu keeps its keys: D reviews nothing; right after Escape, D reviews the row
  await row.click({ button: "right" })
  await expect(page.getByRole("menu")).toBeVisible()
  await page.keyboard.press("d")
  await expect(page.getByRole("menu")).toBeVisible()
  await page.keyboard.press("Escape")
  await row.hover()
  await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 3)
  // the D under the open menu opened none: the third open is the one after Escape
  expect(await getOpenedSubWindows(page)).toHaveLength(3)
  await expectClosed(preview)
})

testWithIssueLinks("should give the focus to the list after the preview, its keys going on from the commit it showed last", async ({ page }) => {
  await expandBranch(page, findBranchRow(page, "JIRA-456"))
  const first = getBranchCommitRow(page, "JIRA-456", "perf db: increase pool size to 50")
  const preview = getCommitPreview(page)
  // a click on a row: its list has the focus; the pointer then leaves the rows, so the keys act on the list
  await first.click()
  await page.mouse.move(1, 1)
  await page.keyboard.press("Space")
  await expect(preview.getByTestId("commit-preview-body")).toBeFocused()
  await page.keyboard.press("ArrowDown")
  await expect(preview.getByRole("heading", { level: 2 })).toHaveText("JIRA-456 Fix database connection pool timeout")

  // D: the window of the commit shown; the list has the focus again
  const shown = focusedCommit(await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1))
  await expectClosed(preview)
  await expect(first.locator("xpath=ancestor::table[1]")).toBeFocused()
  // D and Space act on that commit, not on the clicked one
  expect(focusedCommit(await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 2))).toBe(shown)
  await page.keyboard.press("Space")
  await expect(preview.getByRole("heading", { level: 2 })).toHaveText("JIRA-456 Fix database connection pool timeout")

  // a click of a row is the anchor again
  await page.keyboard.press("Escape")
  await first.click()
  await page.mouse.move(1, 1)
  const clicked = await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 3)
  expect(focusedCommit(clicked)).not.toBe(shown)
  // the review shows the clicked one
  const window = await showReviewWindow(page, clicked)
  await expect(window.getByTestId("range-review-commit-header")).toContainText("perf db: increase pool size to 50")
})

simpleTest("should filter the files of a review by their path, with / from the diffs, Escape and Clear Filter", async ({ page, setupRepo, syncAndWaitForBranches }) => {
  // the `commit_many_files` template: one commit of `tools` with nine files, a source, a test and a README per module
  await setupRepo("commit_many_files")
  await syncAndWaitForBranches()
  await expandBranch(page, findBranchRow(page, "tools"))
  await openCommitPreview(page, getBranchCommitRow(page, "tools", "every tool reads its input as a stream"))
  const window = await showReviewWindow(page, await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1))
  const search = window.getByRole("textbox", { name: "Filter files" })
  const tree = window.getByRole("tree", { name: "Changed files" })
  const files = tree.locator("[role=treeitem]:not([aria-expanded])")
  const code = window.getByTestId("commit-review-code")
  const diffs = code.locator("[aria-label='Changes of the commit']")
  const position = window.getByTestId("review-position")
  const header = window.getByTestId("review-files-header")
  await expect(files).toHaveCount(9)
  await expect(header).toHaveText("Files9")

  // / from the diffs focuses the search; the letters of the review's keys (N, P) are typed, not pressed
  await diffs.focus()
  await page.keyboard.press("/")
  await expect(search).toBeFocused()
  await page.keyboard.type("printer")
  await expect(search).toHaveValue("printer")
  await expect(files).toHaveCount(3)
  await expect(header).toHaveText("Files3 of 9")
  await expect(position).toHaveText("File 1 / 3")
  await expect(code.getByTestId("review-file-header")).toHaveCount(3)

  // every word, in any part of the path
  await page.keyboard.type(" test")
  await expect(files).toHaveCount(1)
  await expect(files).toHaveAttribute("aria-label", "PrinterTest.kt")
  await expect(code.getByTestId("review-file-header")).toHaveCount(1)
  await expect(code).toContainText("class PrinterTest")

  // ↓ goes into the tree
  await page.keyboard.press("ArrowDown")
  await expect(files).toBeFocused()

  // Escape clears the text, Escape in the empty search gives the diffs the focus; the window stays
  await search.focus()
  await page.keyboard.press("Escape")
  await expect(search).toHaveValue("")
  await expect(files).toHaveCount(9)
  await expect(header).toHaveText("Files9")
  await page.keyboard.press("Escape")
  await expect(diffs).toBeFocused()
  await expect(window).toBeVisible()

  // a search that keeps nothing says so, Clear Filter shows all again
  await search.fill("nothing")
  await expect(window.getByTestId("review-files-no-match")).toContainText("No files match “nothing”")
  await expect(tree).toHaveCount(0)
  await window.getByRole("button", { name: "Clear Filter" }).click()
  await expect(search).toHaveValue("")
  await expect(files).toHaveCount(9)
})

simpleTest.describe("Commit review of a re-indented file", () => {
  simpleTest.beforeEach(async ({ setupRepo, syncAndWaitForBranches }) => {
    // the `commit_whitespace` template: Format.kt indents two lines again, adds a blank line apart from them and changes
    // `3` to `4`; Main.kt changes one line
    await setupRepo("commit_whitespace")
    await syncAndWaitForBranches()
  })

  simpleTest("N and P skip a block the whitespace policy ignores", async ({ page }) => {
    await expandBranch(page, findBranchRow(page, "format"))
    await openCommitPreview(page, getBranchCommitRow(page, "format", "indent the block of first and return 4"))
    const window = await showReviewWindow(page, await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1))
    const position = window.getByTestId("review-position")
    const code = window.getByTestId("commit-review-code")
    await expect(position).toHaveText("File 1 / 2")
    // Inline, the default: the row of `second` is its new line with the deleted `3` before the inserted `4`
    await expect(diffRows(code, "inline", { hasText: "fun second() = " }).locator("[data-inline-deleted]")).toHaveText("3")
    /** From the top of Format.kt, N goes through `changes` blocks there, then to Main.kt; P comes back to the last one */
    const stepThrough = async (changes: number) => {
      await window.getByRole("treeitem", { name: "Format.kt" }).click()
      await expect(position).toHaveText("File 1 / 2")
      await code.locator("[aria-label='Changes of the commit']").focus()
      for (let step = 0; step < changes; step++) {
        await page.keyboard.press("n")
        await expect(position).toHaveText("File 1 / 2")
      }
      await page.keyboard.press("n")
      await expect(position).toHaveText("File 2 / 2")
      await page.keyboard.press("p")
      await expect(position).toHaveText("File 1 / 2")
    }
    const choose = async (label: string, additions: string) => {
      await chooseWhitespace(page, window, label)
      await expect(window.getByRole("treeitem", { name: "Format.kt" })).toHaveAttribute("aria-description", additions)
    }

    // Do Not Ignore: the blank line and `4`; the tokens of the Kotlin file prove the indentation a change of formatting
    // alone, a quiet run with nothing to read, so N passes it (a file of no grammar: quiet-changes.spec.ts)
    await expect(window.getByRole("treeitem", { name: "Format.kt" })).toHaveAttribute("aria-description", "modified, +4 −3, 2 of 3 changes to read")
    await stepThrough(2)
    // Trim Whitespace: the indentation is an ignored block, no change at all; N stops at the same two
    await choose("Trim Whitespace", "modified, +2 −1")
    await stepThrough(2)
    // Ignore Whitespace: the blank line is a whitespace-only change, pale, and N still stops at it, as in IntelliJ
    await choose("Ignore Whitespace", "modified, +2 −1")
    await stepThrough(2)
    // Ignore Whitespace and Blank Lines: the blank line is ignored, so N passes it, and the counts say it
    await choose("Ignore Whitespace and Blank Lines", "modified, +1 −1, 1 line hidden by Whitespace")
    await stepThrough(1)
  })
})

simpleTest.describe("Commit review of lines the engine does not pair", () => {
  /** The review window of a commit of the branch `call` that changes src/Caller.kt from `before` to `after`, in Inline, the default */
  async function openCallerReview(page: Page, repo: TestRepositoryBuilder, sync: () => Promise<void>, before: string, after: string): Promise<Locator> {
    await repo.commit("Add the caller", { "src/Caller.kt": before }, 1704120600)
    await repo.pushInTerminal("master")
    await repo.commit("(call) change the call", { "src/Caller.kt": after }, 1704121200)
    await sync()
    await expandBranch(page, findBranchRow(page, "call"))
    await openCommitPreview(page, getBranchCommitRow(page, "call", "change the call"))
    const window = await showReviewWindow(page, await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1))
    await expect(window.getByRole("button", { name: "Inline", exact: true })).toHaveAttribute("aria-pressed", "true")
    return window
  }

  simpleTest("should show a call wrapped again line by line in Inline, and find the argument it lost", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // `gamma,` goes up a line and `, true` goes: the change of the line end has its sides in lines apart, so line 2
    // of the old side and of the new one are no pair, and a row of both would not show the lost argument
    const window = await openCallerReview(
      page,
      await setupRepo("simple"),
      syncAndWaitForBranches,
      "fun f() {\n  val result = compute(alpha, beta,\n      gamma, delta, epsilon, zeta, eta, true)\n}\n",
      "fun f() {\n  val result = compute(alpha, beta, gamma,\n      delta, epsilon, zeta, eta)\n}\n",
    )
    const { code, field, count } = await openFind(page, window, "delta, epsilon")
    await expect(diffRows(code, "deleted")).toHaveText([/compute\(alpha, beta,$/, /gamma, delta, epsilon, zeta, eta, true\)$/])
    await expect(diffRows(code, "added")).toHaveText([/compute\(alpha, beta, gamma,$/, /delta, epsilon, zeta, eta\)$/])
    await expect(diffRows(code, "inline")).toHaveCount(0)
    // the ranges of the engine stay on the rows: the lost argument is a changed part of its deleted row
    await expect.poll(() => joinedText(changedParts(diffRows(code, "deleted").last()))).toMatch(/, true$/)

    await field.fill("true")
    await expect(count).toHaveText("1 result")
    await field.press("Enter")
    await expect(count).toHaveText("1 of 1")
    await expect.poll(() => joinedText(findMarks(diffRows(code, "deleted").last(), "current"))).toBe("true")
    // as Unified finds it
    await window.getByRole("button", { name: "Unified", exact: true }).click()
    await expect(window.getByRole("button", { name: "Unified", exact: true })).toHaveAttribute("aria-pressed", "true")
    await expect(count).toHaveText("1 of 1")
  })

  simpleTest(
    "should mark a hit of the old line of an Inline row at its own text where Trim Whitespace pairs lines of another indent",
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      // the call is indented again and edited: Trim Whitespace pairs the two lines, whose text before the change is 8
      // and 12 characters long
      const window = await openCallerReview(
        page,
        await setupRepo("simple", { initialStoreValues: { diffView: { whitespacePolicy: "trim" } } }),
        syncAndWaitForBranches,
        "fun f() {\n    foo(bar)\n}\n",
        "fun f() {\n        foo(baz)\n}\n",
      )
      const { code, field, count } = await openFind(page, window, "foo(")
      const pair = diffRows(code, "inline")
      await expect(deletedParts(pair)).toHaveText("bar")
      await expect(changedParts(pair)).toHaveText("baz")

      // `foo(bar` stood in the old line alone: the row marks `foo(` of the new line, not its indent, and the struck `bar`
      await field.fill("foo(bar")
      await expect(count).toHaveText("1 result")
      await field.press("Enter")
      await expect(count).toHaveText("1 of 1")
      await expect.poll(() => joinedText(findMarks(pair, "current"))).toBe("foo(bar")
      await expect.poll(() => joinedText(deletedParts(pair).and(findMarks(pair, "current")))).toBe("bar")
      // `bar)`: the bracket after the inserted `baz`
      await field.fill("bar)")
      await expect(count).toHaveText("1 result")
      await field.press("Enter")
      await expect.poll(() => joinedText(findMarks(pair, "current"))).toBe("bar)")
      await expect(changedParts(pair).and(findMarks(pair))).toHaveCount(0)
    },
  )
})

simpleTest.describe("A commit with its branch", () => {
  // the `stack_push_alone` template: `perf-part-2`, one commit, stacked on `IJPL-900006`, two commits
  simpleTest.beforeEach(async ({ setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stack_push_alone")
    await syncAndWaitForBranches()
  })

  simpleTest("should review a commit of a stacked branch with its stack and its actions, and move to a commit of the chain", async ({ page }) => {
    await expandBranch(page, findBranchRow(page, "perf-part-2"))
    const own = getBranchCommitRow(page, "perf-part-2", "Cache the parsed icon")
    await own.hover()
    const opened = await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1)
    expect(opened.data).toMatchObject({ chain: ["IJPL-900006", "perf-part-2"], branchName: "perf-part-2" })
    focusedCommit(opened)

    const window = await openLinkedSubWindow(page, opened)
    // the stack of the commit's branch, the branch selected; its push in the title bar
    const segments = window.getByTestId("branch-review-segment")
    await expect(segments).toHaveCount(2)
    await expect(segments.nth(1)).toHaveAttribute("aria-pressed", "true")
    await expect(window.getByTestId("range-review-commit-header")).toContainText("Cache the parsed icon")
    await expect(window.getByTestId("branch-review-actions").getByRole("button", { name: /^Push/ })).toBeVisible()

    // From Root, then D on a commit of the parent in the main window: the window keeps the part, which has it
    await window.getByRole("button", { name: "From Root" }).click()
    await expect(window.getByRole("button", { name: "From Root" })).toHaveAttribute("aria-pressed", "true")
    await expandBranch(page, findBranchRow(page, "IJPL-900006"))
    await getBranchCommitRow(page, "IJPL-900006", "Load icons lazily").hover()
    const moved = await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 2)
    // the open is of the parent's commit; the window decides it is a move: its chain stays
    expect(moved.data).toMatchObject({ branchName: "IJPL-900006", chain: ["IJPL-900006"] })
    await reopenLinkedSubWindow(window, moved)
    await expect(window.getByTestId("range-review-commit-header")).toContainText("Load icons lazily")
    await expect(segments).toHaveCount(2)
    await expect(window.getByRole("button", { name: "From Root" })).toHaveAttribute("aria-pressed", "true")

    // the own part of the child: a commit of the parent shows the parent's segment
    await segments.nth(1).click()
    await expect(window.getByRole("button", { name: "From Root" })).toHaveAttribute("aria-pressed", "false")
    await getBranchCommitRow(page, "IJPL-900006", "Parse the icon off the EDT").hover()
    await reopenLinkedSubWindow(window, await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 3))
    await expect(window.getByTestId("range-review-commit-header")).toContainText("Parse the icon off the EDT")
    await expect(segments.nth(0)).toHaveAttribute("aria-pressed", "true")
    await expect(segments.nth(1)).toHaveAttribute("aria-pressed", "false")
  })
})

testWithUnassigned("should review a selection of several unassigned commits together, as a list of its own", async ({ page, setupUnassignedRepo }) => {
  // the `unassigned` template: two commits without a prefix
  await setupUnassignedRepo()
  const first = getUnassignedCommitRow(page, "Fix login validation bug")
  const second = getUnassignedCommitRow(page, "Add user authentication")
  await selectCommit(first)
  await multiSelectCommit(second)
  // D on a row of the selection: the selection, as a list of its own, in the order of the list
  await second.hover()
  const opened = await pressAndExpectReviewOpened<CommitsReviewWindowData>(page, () => page.keyboard.press("d"), 1)
  expect(opened.data).toMatchObject({ kind: "commits", listLabel: "Unassigned", index: 0 })
  expect(opened.data.commits.map(commit => commit.subject)).toEqual(["Fix login validation bug", "Add user authentication"])
  // Review Changes of the menu of the selection, enabled: the same
  await second.click({ button: "right" })
  const item = page.getByRole("menuitem", { name: "Review Changes" })
  await expect(item).toBeEnabled()
  expect((await pressAndExpectReviewOpened<CommitsReviewWindowData>(page, () => item.click(), 2)).data.commits).toHaveLength(2)
})

simpleTest("should review a selection of commits of a branch in the review of the branch, at the first of them", async ({ page, setupRepo, syncAndWaitForBranches }) => {
  // the `stack_push_alone` template: IJPL-900006, two commits, and perf-part-2 stacked on it
  await setupRepo("stack_push_alone")
  await syncAndWaitForBranches()
  await expandBranch(page, findBranchRow(page, "IJPL-900006"))
  const newer = getBranchCommitRow(page, "IJPL-900006", "Parse the icon off the EDT")
  const older = getBranchCommitRow(page, "IJPL-900006", "Load icons lazily")
  await selectCommit(newer)
  await multiSelectCommit(older)
  await older.hover()
  // the branch review lists both in its column: it opens at the first of the selection, as the list orders it
  const opened = await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1)
  expect(opened.data).toMatchObject({ kind: "branch", chain: ["IJPL-900006"], focus: { commitId: expect.stringMatching(/^[0-9a-f]{40}$/) } })
  expect(opened.title).toMatch(/^Review IJPL-900006 · [0-9a-f]{8}$/)
})

simpleTest("should review an unassigned commit in the review window of the commit", async ({ page, setupRepo, syncAndWaitForBranches }) => {
  await setupRepo("single_unassigned")
  await syncAndWaitForBranches()
  await getUnassignedCommitRow(page, "Fix critical bug").hover()
  const opened = await pressAndExpectReviewOpened<CommitsReviewWindowData>(page, () => page.keyboard.press("d"), 1)
  expect(opened.data).toMatchObject({ listLabel: "Unassigned", index: 0 })
})

simpleTest("should review a commit of a branch in conflict and of a blocked one in the review window of the commit", async ({ page, setupRepo, syncAndWaitForBranches }) => {
  // the `stacked_conflict` template: the copy of `auth` conflicts, so `login`, stacked on it, is blocked
  await setupRepo("stacked_conflict")
  await syncAndWaitForBranches()
  await expandBranch(page, findBranchRow(page, "login"))
  await getBranchCommitRow(page, "login", "Add login form").hover()
  expect((await pressAndExpectReviewOpened<CommitsReviewWindowData>(page, () => page.keyboard.press("d"), 1)).data).toMatchObject({ listLabel: "login" })

  await expandBranch(page, findBranchRow(page, "auth"))
  await getBranchCommitRow(page, "auth", "Read the auth config").hover()
  expect((await pressAndExpectReviewOpened<CommitsReviewWindowData>(page, () => page.keyboard.press("d"), 2)).data).toMatchObject({ listLabel: "auth" })
})

simpleTest(
  "should start a lock file and a minified file collapsed, their header saying why, and open one with its chevron",
  async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // the `generated_files` template, without the review plan: the names alone collapse a file
    await setupRepo("generated_files")
    await syncAndWaitForBranches()
    await findBranchRow(page, "search").click({ button: "right" })
    const review = await openLinkedSubWindow(page, await pressAndExpectReviewOpened(page, () => page.getByRole("menuitem", { name: "Review Changes" }).click(), 1))
    const header = (path: string) => review.locator(`[data-testid="diff-view-file"][data-path="${path}"]`).getByTestId("review-file-header")
    const name = (path: string) => path.split("/").at(-1)!
    const collapsed: [string, string][] = [
      ["pnpm-lock.yaml", "Lock file"],
      ["dist/app.min.js", "Minified"],
    ]
    for (const [path, why] of collapsed) {
      await expect(header(path).getByTestId("review-file-folded")).toHaveText(why)
      await expect(header(path).getByRole("button", { name: `Expand ${name(path)}` })).toHaveAttribute("aria-expanded", "false")
    }
    // the real work starts open, and so does a file only its attributes or its header call generated
    for (const path of ["src/App.kt", "config/mcp.json", "AGENTS.md"]) {
      await expect(header(path).getByRole("button", { name: `Collapse ${name(path)}` })).toHaveAttribute("aria-expanded", "true")
      await expect(header(path).getByTestId("review-file-folded")).toHaveCount(0)
    }

    // the chevron opens the lock file
    await header("pnpm-lock.yaml").getByRole("button", { name: "Expand pnpm-lock.yaml" }).click()
    await expect(header("pnpm-lock.yaml").getByRole("button", { name: "Collapse pnpm-lock.yaml" })).toHaveAttribute("aria-expanded", "true")
    await expect(review.getByTestId("diff-view")).toContainText("b@2.0.0")
  },
)

// a read of the selection lays the page out: the painter reads it once a pass, not once a row it replaces
simpleTest("a paint of the tokens of many rows reads the selection once a pass, never once a row", async ({ page, setupRepo, syncAndWaitForBranches }) => {
  // 150 changed lines of Kotlin: the rows in view and a viewport around them, each a row the tokens paint again
  const repo = await setupRepo("simple")
  const lines = (value: number) => Array.from({ length: 150 }, (_, index) => `fun line${index}() = ${value}\n`).join("")
  await repo.commit("Add the lines", { "src/Lines.kt": lines(1) }, 1704120600)
  await repo.pushInTerminal("master")
  await repo.commit("(lines) change the lines", { "src/Lines.kt": lines(2) }, 1704121200)
  await syncAndWaitForBranches()
  // every read of whether the selection selects something, in the review page that opens next
  await page.addInitScript(() => {
    const reads = { count: 0 }
    ;(window as unknown as { __selectionReads: typeof reads }).__selectionReads = reads
    const collapsed = Object.getOwnPropertyDescriptor(Selection.prototype, "isCollapsed")!
    Object.defineProperty(Selection.prototype, "isCollapsed", {
      ...collapsed,
      get(this: Selection) {
        reads.count++
        return collapsed.get!.call(this)
      },
    })
  })
  const release = await holdCommand(page, "get_blob_syntax")
  const { window, code } = await openMarksReview(page, "lines", "change the lines")
  // the rows are painted without their tokens, which the painter paints again as they come
  const rows = diffRows(code)
  await expect.poll(() => rows.count()).toBeGreaterThan(40)
  await page.evaluate(() => ((window as unknown as { __selectionReads: { count: number } }).__selectionReads.count = 0))
  release()
  await expect(code.getByText("fun", { exact: true }).first()).toHaveCSS("color", await tokenColor(window, "--syntax-keyword"))
  const reads = await page.evaluate(() => (window as unknown as { __selectionReads: { count: number } }).__selectionReads.count)
  expect(reads).toBeLessThanOrEqual(4)
})
