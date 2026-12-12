// @spec openspec/specs/branch/patronus/spec.md
import type { Locator, Page } from "@playwright/test"
import type { Intent } from "../../../src/lib/bindings"
import { expect, test } from "../fixtures/test-fixtures"
import { findBranchRow, pushFromRowMenu } from "../helpers/branch-helpers"
import { setupRobots, startRequest } from "../helpers/patronus-helpers"
import { GITHUB_REPOSITORY, getOpenedUrls } from "../helpers/pull-request-helpers"
import { expectPushedToRemote, pushedBranches } from "../helpers/push-helpers"
import { safePushPopover, slotSafePush } from "../helpers/safe-push-helpers"
import { runAndWaitForAnswer, runAndWaitForSync } from "../helpers/sync-helpers"
import { expectClosed, openTooltip } from "../helpers/wait-helpers"

/** The Safe Push of `branch` that an agent's `brd safe-push` runs */
function safePushOf(branch: string): Intent {
  return { kind: "land", subject: { kind: "branch", name: branch }, mode: "rebaseAutosquash", profile: { kind: "default" } }
}

/** The tips of the stores of Branch Deck of a repository that has none */
const NO_STORE_TIPS = { issueGroups: null, stackParents: null, parked: null } as const

/** The robots of `setupRobots`, `brd` running the Safe Push of JIRA-456: the repository and the slot of its row, which says so */
async function bdRunsSafePushOfJira(
  page: Page,
  setupRepo: Parameters<typeof setupRobots>[1],
  syncAndWaitForBranches: Parameters<typeof setupRobots>[2],
): Promise<{ repo: Awaited<ReturnType<typeof setupRobots>>; slot: Locator }> {
  const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
  await repo.setForeignOperation(safePushOf("JIRA-456"))
  const slot = slotSafePush(page, "JIRA-456")
  await expect(slot).toHaveText("bd: Safe Push of JIRA-456…")
  return { repo, slot }
}

function toastWith(page: Page, text: string): Locator {
  return page.locator("[data-slot=toast]", { hasText: text })
}

test.describe("Operations of another process of the repository", () => {
  test("should show the Safe Push bd runs on its row, refuse a start and a push of it, and push another branch beside it", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    const agent = await repo.setForeignOperation(safePushOf("JIRA-456"))
    const slot = slotSafePush(page, "JIRA-456")
    // the window watches the operations registry of the repository: the row shows what bd runs, busy, named by its pid
    await expect(slot).toHaveText("bd: Safe Push of JIRA-456…")
    await expect(slot).toHaveAttribute("aria-busy", "true")
    // the long label truncates inside the step track and does not overlap the actions beside it
    const slotBox = await slot.boundingBox()
    const moreBox = await findBranchRow(page, "JIRA-456").getByRole("button", { name: "More actions for JIRA-456" }).boundingBox()
    expect(slotBox).not.toBeNull()
    expect(moreBox).not.toBeNull()
    expect(slotBox!.width).toBeLessThanOrEqual(160)
    expect(slotBox!.x + slotBox!.width).toBeLessThanOrEqual(moreBox!.x)
    await slot.hover()
    await expect(openTooltip(page)).toHaveText(`\`bd\` (pid ${agent!.pid}) runs the Safe Push of JIRA-456, which holds what it needs until it ends`)

    // S says why it can't start, and opens no popover
    await findBranchRow(page, "JIRA-456").focus()
    await page.keyboard.press("s")
    await expect(toastWith(page, "Safe Push of JIRA-456 can't start")).toContainText(`\`bd\` (pid ${agent!.pid}) runs the Safe Push of JIRA-456`)
    await expectClosed(safePushPopover(page))

    // a push of the branch needs what bd holds: its item says so before Rust is asked, and P says it in an info toast;
    // another branch pushes
    await findBranchRow(page, "JIRA-456").click({ button: "right" })
    // as its button: disabled, named without what it would send
    const push = page.getByRole("menuitem", { name: /^Push Branch P$/ })
    await expect(push).toHaveAttribute("aria-disabled", "true")
    await page.keyboard.press("Escape")
    await findBranchRow(page, "JIRA-456").focus()
    await page.keyboard.press("p")
    await expect(toastWith(page, "bd: Safe Push of JIRA-456…")).toBeVisible()
    await runAndWaitForAnswer(page, "execute", () => pushFromRowMenu(page, "ABC-123"))
    await expectPushedToRemote(repo, ["ABC-123"])
    expect(await pushedBranches(repo)).toEqual(["ABC-123"])
    expect((await repo.getPatronusLog()).starts).toEqual([])
  })

  test("should show the rewrite bd runs on the ⋯ of its row as bd's, and free the row once it ended", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    const more = findBranchRow(page, "JIRA-456").getByRole("button", { name: "More actions for JIRA-456" })
    await expect(more).toBeVisible()
    await expect(more).not.toHaveAttribute("aria-busy")
    // an agent's `bd rename` records its rewrite in the operations registry, holding HEAD
    const rename: Intent = { kind: "rewrite", rewrite: "rename", branchName: "JIRA-456", newName: "JIRA-456-login", witness: { head: "0".repeat(40), storeTips: NO_STORE_TIPS } }
    await repo.setForeignOperation(rename, [{ kind: "head" }])
    // the window watches the registry: the "⋯" of its row shows it busy, named as bd's
    await expect(more).toHaveAttribute("aria-busy", "true")
    await more.hover()
    await expect(page.locator("[data-slot=tooltip-content][data-open]", { hasText: "bd: Renaming JIRA-456 to JIRA-456-login…" })).toBeVisible()

    // its record left the registry: the row is free again, its menu opens
    await repo.setForeignOperation(null)
    await expect(more).not.toHaveAttribute("aria-busy")
    await more.click()
    await expect(page.getByRole("menuitem", { name: /^Rename…/ })).toBeVisible()
  })

  test("should start the Safe Push of a branch once the operation of bd that held it ended", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const { repo, slot } = await bdRunsSafePushOfJira(page, setupRepo, syncAndWaitForBranches)

    // its record left the registry: the row offers the start again, which pushes and starts once
    await repo.setForeignOperation(null)
    await expect(slot).not.toHaveAttribute("aria-busy", "true")
    await expect(slot).toHaveText(/^Safe Push/)
    await runAndWaitForAnswer(page, "execute", () => slot.click())
    await expect(findBranchRow(page, "JIRA-456").getByTestId("patronus-chip")).toHaveAccessibleName(/^Safe Push: Running, /)
    expect((await repo.getPatronusLog()).starts).toEqual([startRequest("JIRA-456")])
    await expectPushedToRemote(repo, ["JIRA-456"])
  })

  test("should show a start whose answer was lost on its row, refuse a start of it, and start again once it is forgotten", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    await repo.setForeignOperation(safePushOf("JIRA-456"), undefined, true)
    const row = findBranchRow(page, "JIRA-456")
    const slot = slotSafePush(page, "JIRA-456")
    // no process runs it any more, and Patronus can't tell yet whether its robot started: it holds the branch
    await expect(slot).toHaveText("Start Unknown")
    const why =
      "Cannot tell whether the Safe Push of JIRA-456 started: its answer was lost. It holds until Patronus lists its robot, or until Forget This Start; Patronus may still run it"
    // a status of the slot, not an action that is off: the button of the slot, disabled and not dimmed, its reason its
    // description for a screen reader, its actions beside it
    await expect(slot).toHaveRole("button")
    await expect(slot).toHaveAccessibleName("Start Unknown")
    await expect(slot).toHaveAccessibleDescription(why)
    await expect(slot).toHaveAttribute("aria-disabled", "true")
    expect(await slot.evaluate(status => getComputedStyle(status).opacity)).toBe("1")
    await expect(row.getByTestId("open-unknown-start")).toBeVisible()
    // Open in Patronus opens where its robot would be
    expect(await getOpenedUrls(page)).toEqual([])
    await row.getByTestId("open-unknown-start").click()
    await expect.poll(() => getOpenedUrls(page)).toEqual(["https://patronus.test/"])
    await slot.hover()
    await expect(openTooltip(page)).toHaveText(why)
    // and on the focus of the keyboard: a focus after a key is one a tooltip opens on (`:focus-visible`)
    await page.mouse.move(0, 0)
    await expectClosed(openTooltip(page))
    await page.keyboard.press("Shift")
    await slot.focus()
    await expect(openTooltip(page)).toHaveText(why)

    // S says why it can't start, and opens no popover
    await row.focus()
    await page.keyboard.press("s")
    await expect(toastWith(page, "Safe Push of JIRA-456 can't start")).toContainText("Cannot tell whether the Safe Push of JIRA-456 started")
    await expectClosed(safePushPopover(page))

    // Forget This Start lets it go: nothing is asked of Patronus, and the toast says it may still run it
    await runAndWaitForAnswer(page, "execute", () => row.getByTestId("forget-start").click())
    await expect(toastWith(page, "Forgot the start of JIRA-456")).toContainText("Patronus may still run it")
    expect((await repo.getPatronusLog()).starts).toEqual([])
    await expect(row.getByTestId("forget-start")).toHaveCount(0)
    await expect(slot).toHaveText(/^Safe Push/)
    await runAndWaitForAnswer(page, "execute", () => slot.click())
    await expect(row.getByTestId("patronus-chip")).toHaveAccessibleName(/^Safe Push: Running, /)
    expect((await repo.getPatronusLog()).starts).toEqual([startRequest("JIRA-456")])
  })

  // the slot keeps its element as the start bd runs turns into one whose answer was lost: the focus stays on it, and the
  // keys of the row with it
  test(
    "should keep the focus and the keys of the row on the slot as the Safe Push bd runs turns into a start whose answer was lost",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const { repo, slot } = await bdRunsSafePushOfJira(page, setupRepo, syncAndWaitForBranches)
      await slot.focus()
      await expect(slot).toBeFocused()
      await repo.setForeignOperation(safePushOf("JIRA-456"), undefined, true)
      await expect(slot).toHaveText("Start Unknown")
      await expect(slot).toBeFocused()
      await expect(slot).toHaveAccessibleDescription(/^Cannot tell whether the Safe Push of JIRA-456 started/)
      // S from the slot is the key of the row: it says why it can't start, opens no popover, and the focus stays
      await page.keyboard.press("s")
      await expect(toastWith(page, "Safe Push of JIRA-456 can't start")).toContainText("Cannot tell whether the Safe Push of JIRA-456 started")
      await expectClosed(safePushPopover(page))
      await expect(slot).toBeFocused()
    },
  )

  // Base UI cancels the keys of a disabled button that stays focusable, but Enter and Space no more (the patch of
  // @base-ui/react): the keys of the row reach it from the disabled Safe Push of its slot, which presses nothing
  test(
    "should take the keys of the row from its disabled Safe Push: the arrows move to the rows beside, S says why it can't start, Enter presses nothing",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
      // the second row: a row above it and one below
      await expect(page.getByTestId("branch-row")).toHaveCount(7)
      await expect
        .poll(() => page.getByTestId("branch-row").evaluateAll(rows => rows.slice(0, 3).map(row => row.getAttribute("data-branch-name"))))
        .toEqual(["JIRA-456", "ABC-123", "feature-docs"])
      const agent = await repo.setForeignOperation(safePushOf("ABC-123"))
      const slot = slotSafePush(page, "ABC-123")
      await expect(slot).toHaveText("bd: Safe Push of ABC-123…")
      await expect(slot).toHaveAttribute("aria-disabled", "true")

      // Enter and Space press nothing: no popover, no start, the focus stays
      await slot.focus()
      await page.keyboard.press("Enter")
      await page.keyboard.press(" ")
      // S says why it can't start, and opens no popover
      await page.keyboard.press("s")
      await expect(toastWith(page, "Safe Push of ABC-123 can't start")).toContainText(`\`bd\` (pid ${agent!.pid}) runs the Safe Push of ABC-123`)
      await expectClosed(safePushPopover(page))
      await expect(slot).toBeFocused()
      expect((await repo.getPatronusLog()).starts).toEqual([])

      // the arrows move to the rows beside
      await page.keyboard.press("ArrowDown")
      await expect(findBranchRow(page, "feature-docs")).toBeFocused()
      await slot.focus()
      await page.keyboard.press("ArrowUp")
      await expect(findBranchRow(page, "JIRA-456")).toBeFocused()
    },
  )

  test("should open the pull request of a comment start whose answer was lost", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    const url = `https://github.com/${GITHUB_REPOSITORY.owner}/${GITHUB_REPOSITORY.name}/pull/7`
    await repo.setForeignOperation(safePushOf("JIRA-456"), undefined, true, { number: 7, url })
    const row = findBranchRow(page, "JIRA-456")
    await expect(slotSafePush(page, "JIRA-456")).toHaveText("Start Unknown")
    expect(await getOpenedUrls(page)).toEqual([])
    await row.getByRole("button", { name: "Open Pull Request #7" }).click()
    await expect.poll(() => getOpenedUrls(page)).toEqual([url])
  })

  test("should sync when bd touched the stamp of the repository after a mutation, without a focus", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRobots(page, setupRepo, syncAndWaitForBranches)
    await expect(findBranchRow(page, "JIRA-456")).toBeVisible()
    // an agent's bd adds a branch behind the app's back, and touches the stamp after its mutation
    await repo.commit("(agent-docs) Add the docs of the agent", { "agent-docs.md": "docs\n" }, 1_704_200_000)
    await expect(findBranchRow(page, "agent-docs")).toHaveCount(0)
    await runAndWaitForSync(page, () => repo.touchStamp())
    await expect(findBranchRow(page, "agent-docs")).toBeVisible()
  })
})
