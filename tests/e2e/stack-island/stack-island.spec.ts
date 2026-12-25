// @spec openspec/specs/branch/stack-island/spec.md
import type { Locator, Page } from "@playwright/test"
import type { BranchReviewWindowData } from "../../../src/types/sub-window"
import { test, expect, allowErrorLog } from "../fixtures/test-fixtures"
import { expandBranch, findBranchRow, getBranchCommitRows, getBranchDetailsRow, getPushButton, getRowWait, getStackChip, verifyBranchState } from "../helpers/branch-helpers"
import { pressCopyKey, readClipboard } from "../helpers/clipboard-helpers"
import { columnLefts, expectColumnAligned } from "../helpers/column-helpers"
import { NOT_EVALUATED, availableRobots, expectPatronusStarts, mergeRunningRobots, robot, startRequest, wholeStackStartRequest } from "../helpers/patronus-helpers"
import { availablePullRequests, getOpenedUrls, pullRequest, stackPullRequest, withStackPullRequests } from "../helpers/pull-request-helpers"
import {
  branchOf,
  confirmForcePush,
  expectPushedToRemote,
  fixesOfOthersOnRemote,
  holdRemotePushes,
  pushedBefore,
  remotePushes,
  stackBranchOf,
  virtualBranch,
} from "../helpers/push-helpers"
import { pressAndExpectReviewOpened } from "../helpers/review-window-helpers"
import { closeRefusal, expectDisabledItems, expectPopoverAtSlot, openSafePushWithKey, popoverStart, safePushPopover } from "../helpers/safe-push-helpers"
import { closeMenus, openContextMenu, openSubmenu } from "../helpers/selection-helpers"
import type { SetupRepoOptions } from "../helpers/setup-options"
import { runAndWaitForAnswer, runAndWaitForSync, syncBranches } from "../helpers/sync-helpers"
import type { TestRepositoryBuilder } from "../helpers/test-repository"
import { routeCommandError, waitForStorePersistence, expectClosed, openTooltip, waitForStepFacts } from "../helpers/wait-helpers"

/** The island of the stack on `root` */
function island(page: Page, root: string): Locator {
  return page.locator(`[data-testid="stack-island"][data-stack-root="${root}"]`)
}

/**
 * The popover of the Safe Push of the whole air stack at `slot` (above or below it), the only one: Enter starts it (its
 * start enabled, the focus in it)
 */
async function expectWholeStackPopoverAt(popover: Locator, slot: Locator): Promise<void> {
  await expect(popover).toHaveCount(1)
  await expect(popover).toHaveAttribute("aria-label", "Safe Push of the whole air stack")
  await expect(popover.getByTestId("safe-push-start")).toBeEnabled()
  await expect.poll(() => popover.page().evaluate(() => document.activeElement?.closest("[data-testid=safe-push-popover]") != null)).toBe(true)
  await expectPopoverAtSlot(popover, slot)
}

/** The "⋯" of the island of air says why its header has no push: Push with Children in it is disabled with `reason` */
async function expectNoIslandPush(page: Page, reason: string): Promise<void> {
  await island(page, "air").getByRole("button", { name: "More actions for the air stack" }).click()
  await expectDisabledItems(page, [[/^Push with Children/, reason]])
  await closeMenus(page)
}

/**
 * The starts of the island of air: the default checks, no code-owner review, every start refused by the fake Patronus
 * (logged, no robot holds the next start); the island, the slot of its header and the popover
 */
async function refuseIslandStarts(page: Page, repo: TestRepositoryBuilder): Promise<{ air: Locator; headerSlot: Locator; popover: Locator }> {
  await repo.refusePatronusStarts("Patronus is restarting")
  allowErrorLog(page, /^Cannot start the (Safe Push|Dry Run) of .*: Patronus is restarting$/, "the refusal keeps a robot from holding the next start")
  const air = island(page, "air")
  return { air, headerSlot: air.getByTestId("stack-island-actions").getByTestId("next-step-slot"), popover: safePushPopover(page) }
}

/** The island of air synced, its starts refused (`refuseIslandStarts`) */
async function islandWithRefusedStarts(
  page: Page,
  setupRepo: (template: string, options?: SetupRepoOptions) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<void>,
): Promise<{ repo: TestRepositoryBuilder; air: Locator; headerSlot: Locator; popover: Locator }> {
  const repo = await setupRepo("stack_island", { patronus: availableRobots() })
  await syncAndWaitForBranches()
  return { repo, ...(await refuseIslandStarts(page, repo)) }
}

/** `press` starts the Safe Push of the whole air stack, which the fake Patronus refuses: one start asked, its refusal closed */
async function startRefused(page: Page, repo: TestRepositoryBuilder, press: () => Promise<unknown>): Promise<void> {
  await runAndWaitForAnswer(page, "execute", press)
  await expectPatronusStarts(repo, [wholeStackStartRequest("air")])
  await closeRefusal(page)
}

/**
 * Presses Sync and holds the sync where it reports the stack branches (`stackBranches`): its rows and islands show, no
 * island has a whole stack yet, and no row or island a step, its table not committed
 */
async function syncHeldAtTheStackBranch(page: Page, repo: TestRepositoryBuilder): Promise<void> {
  await repo.holdRemoteAnswers({ hold: ["stackBranches"] })
  const syncButton = page.getByTestId("sync-button")
  await expect(syncButton).toBeEnabled({ timeout: 0 })
  await syncButton.click()
  await repo.arrival("stackBranches")
}

/** The branch rows of a table or an island, in display order */
async function rowNames(scope: Locator): Promise<string[]> {
  return scope.getByTestId("branch-row").evaluateAll(rows => rows.map(row => row.getAttribute("data-branch-name") ?? ""))
}

test.describe("Stack island", () => {
  test("should show a big stack as an island below the table, the commits of a row on its lane only while it is expanded, oldest first", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    await setupRepo("stack_island")
    await syncAndWaitForBranches()
    const air = island(page, "air")
    await expect(air).toBeVisible()
    // the table keeps the lone branch and the small stack; the island the seven branches of air
    await expect.poll(() => rowNames(page.locator("table").first())).toEqual(["docs", "auth", "login"])
    const names = await rowNames(air)
    expect(names).toEqual(["air", "bazel", "side-fix", "side-test", "bridge", "runtime", "deploy"])
    await expect(air.getByTestId("stack-island-size")).toHaveText("Stack · 7 branches · 14 commits")
    // the header sizes the stack: its root row has no chip
    await expect(findBranchRow(page, "air").getByTestId("stack-chip")).toHaveCount(0)
    // its rows are the rows of the table: collapsed, none shows a commit below it
    for (const name of names) {
      await verifyBranchState(findBranchRow(page, name), "closed")
    }

    // a click on the row shows its commits on its lane, oldest first, the push arrow on each the remote lacks
    const row = findBranchRow(page, "air")
    const commits = getBranchCommitRows(page, "air")
    await row.getByTestId("branch-commit-count").click()
    await verifyBranchState(row, "open")
    await expect(commits).toHaveCount(2)
    await expect(commits).toContainText(["Add the agent, part 1", "Add the agent, part 2"])
    await expect(commits.getByTestId("commit-push-mark")).toHaveCount(2)
    // the next click hides them; the folder button, → and ← and Enter on the focused row show and hide them alike
    await row.getByTestId("branch-commit-count").click()
    await verifyBranchState(row, "closed")
    await row.getByRole("button", { name: "Expand air" }).click()
    await expect(commits).toHaveCount(2)
    await row.getByRole("button", { name: "Collapse air" }).click()
    await verifyBranchState(row, "closed")
    await row.focus()
    await page.keyboard.press("ArrowRight")
    await expect(commits).toHaveCount(2)
    await page.keyboard.press("ArrowLeft")
    await verifyBranchState(row, "closed")
    await page.keyboard.press("Enter")
    await expect(commits).toHaveCount(2)
    await page.keyboard.press("Enter")
    await verifyBranchState(row, "closed")

    // the last branch of the main line: its commits oldest first too, its lane ending at the last of them
    await expandBranch(page, findBranchRow(page, "deploy"))
    const deploy = getBranchCommitRows(page, "deploy")
    await expect(deploy).toHaveCount(2)
    await expect(deploy).toContainText(["Deploy the runtime, part 1", "Deploy the runtime, part 2"])
    await expect(getBranchDetailsRow(page, "deploy").getByTestId("commit-rail").locator("xpath=..")).toHaveAttribute("data-lane-end", "")
  })

  test("should line up the columns of the table, the island and its header, whatever each card shows", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // the Safe Push of deploy lands the main line: those rows say "lands with deploy" after their status, the rows of the
    // table say nothing there, and the header of the island has no step while it runs
    await setupRepo("stack_island", { patronus: availableRobots(robot("deploy", "deploy-robot")) })
    await syncAndWaitForBranches()
    const air = island(page, "air")
    await expect(findBranchRow(page, "air").getByTestId("landing-span")).toHaveText("lands with deploy")
    await expect(findBranchRow(page, "docs").getByTestId("landing-span")).toHaveCount(0)
    await expect(air.getByTestId("stack-island-actions").getByTestId("next-step-slot")).toHaveCount(0)
    const rowTrack = (track: string) => page.getByTestId("branch-row").locator(`[data-track=${track}]`)
    // the rows of the table and of the island
    for (const track of ["state", "landed", "step", "more"]) {
      await expectColumnAligned(rowTrack(track))
    }
    // the header's actions stand in the tracks of the rows' actions: its "⋯" over theirs, though its slot is empty
    await expectColumnAligned(page.locator("[data-track=more]"))
    const headerMore = air.getByTestId("stack-island-actions").locator("[data-track=more]")
    await expect
      .poll(async () => {
        const [header, rows] = await Promise.all([columnLefts(headerMore), columnLefts(rowTrack("more"))])
        return header.join() === rows.join() ? "aligned" : `the header at ${header.join()}, the rows at ${rows.join()}`
      })
      .toBe("aligned")

    // ⌘C on a row of the island copies its full name, as in the table
    await findBranchRow(page, "bazel").focus()
    await pressCopyKey(page)
    await expect.poll(() => readClipboard(page)).toBe("user-name/virtual/bazel")
  })

  test("should collapse the island into its header, per repository", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stack_island")
    await syncAndWaitForBranches()
    const air = island(page, "air")
    await air.getByTestId("stack-island-root").click()
    await expect(air).toHaveAttribute("data-state", "closed")
    await expect(air.getByTestId("branch-row")).toHaveCount(0)
    // the header still says what the stack holds
    await expect(air.getByTestId("stack-island-size")).toHaveText("Stack · 7 branches · 14 commits")

    // the repository remembers the collapsed root
    await waitForStorePersistence(page, "recentProjects", projects => (projects as { collapsedStacks?: string[] }[] | undefined)?.[0]?.collapsedStacks?.includes("air") === true)
    await page.reload()
    await syncBranches(page, ['[data-testid="branch-row"][data-branch-name="docs"]'])
    await expect(island(page, "air")).toHaveAttribute("data-state", "closed")
    await island(page, "air").getByTestId("stack-island-root").click()
    await expect(findBranchRow(page, "deploy")).toBeVisible()
  })

  test("should step from the table into the island with the arrows, and collapse it with Alt+Left", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stack_island")
    await syncAndWaitForBranches()
    await findBranchRow(page, "login").focus()
    await page.keyboard.press("ArrowDown")
    await expect(findBranchRow(page, "air")).toBeFocused()
    await page.keyboard.press("ArrowDown")
    await expect(findBranchRow(page, "bazel")).toBeFocused()
    await page.keyboard.press("ArrowUp")
    await page.keyboard.press("ArrowUp")
    await expect(findBranchRow(page, "login")).toBeFocused()

    // from any row of the island: its header takes the focus, as its rows hide
    await findBranchRow(page, "runtime").focus()
    await page.keyboard.press("Alt+ArrowLeft")
    await expect(island(page, "air")).toHaveAttribute("data-state", "closed")
    await expect(island(page, "air").locator("[data-slot=collapsible-trigger]")).toBeFocused()
  })

  test("should say what the stack holds in the header, each state a way to its first branch", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stack_island", {
      patronus: availableRobots(
        robot("runtime", "running-robot", { startTime: 1704189600 - 18 * 60 }),
        robot("side-fix", "failed-robot", { status: "failure", finishTime: 1704142800 }),
      ),
      pullRequests: availablePullRequests(pullRequest("air", 812, { reviewDecision: "approved" }), pullRequest("bazel", 813, { reviewDecision: "changesRequested" })),
    })
    await syncAndWaitForBranches()
    const air = island(page, "air")
    const states = air.getByTestId("stack-island-states")
    // where the branches are on their way into master, as their nodes say it: the four branches the robot of runtime
    // lands, the two it holds and side-fix waiting: its robot failed, but runtime lands bazel, a part of it, so the
    // failure waits for that robot (its restart would land bazel a second time)
    await expect(states.getByRole("button")).toHaveText(["4 landing", "3 waiting"])
    await expect(states.getByRole("button", { name: "3 waiting" })).not.toHaveClass(/text-destructive/)
    await expect(air.getByTestId("stack-island-pull-requests")).toHaveText("2 pull requests open · 1 approved · 1 changes requested")
    // the robot of runtime lands the branches it is built on
    await expect(air.getByTestId("stack-island-landing")).toContainText("Safe Push of runtime lands 4 branches")
    // one ring for the one running robot, on its chip: the landing line says what it lands
    await expect(states.getByTestId("robot-ring")).toHaveCount(1)
    await expect(air.getByTestId("stack-island-landing").getByTestId("robot-ring")).toHaveCount(0)
    // a Safe Push runs in the stack: the header has no push and no Safe Push, as a row of a running branch; "⋯" says why
    await expect(air.getByTestId("stack-island-push")).toHaveCount(0)
    await expectNoIslandPush(page, "A Safe Push of runtime is running: it lands 2 commits of air with it")
    await expect(air.getByTestId("stack-island-actions").getByTestId("next-step-slot")).toHaveCount(0)
    // side-fix is built on bazel, which runtime lands: no restart, which would land bazel a second time; it lands after
    // that robot, a wait its failed robot outranks in the Status cell, and side-test, built on it, says it; their Safe
    // Push starts beside that robot only from its popover, which asks
    await expect(findBranchRow(page, "side-fix").getByTestId("next-step-slot")).toHaveAttribute("data-step", "landsAfter")
    await expect(findBranchRow(page, "side-fix").getByRole("button", { name: /^Safe Push ·/ })).toHaveCount(0)
    await expect(getRowWait(findBranchRow(page, "side-test"))).toHaveText("Lands after runtime")

    // collapsed, the island still tells it, and the count shows its branch
    await air.getByTestId("stack-island-root").click()
    await states.getByRole("button", { name: "3 waiting" }).click()
    await expect(air).toHaveAttribute("data-state", "open")
    await expect(getBranchDetailsRow(page, "side-fix")).toBeVisible()
  })

  test("should push the whole stack from the header in one push, parents first", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRepo("stack_island")
    await syncAndWaitForBranches()
    const held = await holdRemotePushes(repo)
    // the compact push of a row: the commits it sends, the action its name
    const push = island(page, "air").getByTestId("stack-island-push")
    await expect(push).toHaveAccessibleName("Push with Children (7 branches)")
    await push.hover()
    const description = page.getByTestId("stack-island-push-description")
    await expect(description).toContainText("Pushes 7 branches, parents first:")
    // read, then pushed: the click, later than half a second after the hover opened, leaves it open with the progress
    await page.clock.fastForward(1000)
    await push.click()
    // one push of the 7 branches, waiting at the remote: the header names it, and every row of it shows the one progress
    await held.arrived()
    await expect(push).toHaveAccessibleName(/^Pushing 7 branches \d+%$/)
    await expect(description).toContainText(/Writing objects: +\d+% \(\d+\/\d+\)/)
    await expect(description).toHaveAttribute("data-open", "")
    for (const name of ["air", "bazel", "side-test"]) {
      await expect(findBranchRow(page, name).getByTestId("push-button")).toHaveAccessibleName(/^Pushing \d+%$/)
    }
    await runAndWaitForAnswer(page, "execute", () => held.release())
    expect(await remotePushes(repo)).toEqual([["air", "bazel", "bridge", "deploy", "runtime", "side-fix", "side-test"]])
    // the branches are on the remote, the stack branch of the whole stack is not (no pull request, no Safe Push put it
    // there): nothing to push, so no button, and the header has the focus it took along; its "⋯" says why
    await expect(push).toHaveCount(0)
    await expect(island(page, "air").locator("[data-slot=collapsible-trigger]")).toBeFocused()
    await page.mouse.move(0, 0)
    await expectNoIslandPush(page, "The branches of the stack are on the remote. Its stack branch goes there with the pull request or the Safe Push of the whole stack")
  })

  test("should act on the whole stack with the keys of a row on the focused header: D, O, P and ⌘C, and D on the row under the pointer", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const stack = stackPullRequest("air", 12)
    const repo = await setupRepo("stack_island", { patronus: availableRobots(), pullRequests: withStackPullRequests(availablePullRequests(), { air: stack }) })
    await syncAndWaitForBranches()
    const air = island(page, "air")
    await expect(air.getByTestId("stack-island-open-pull-request")).toBeVisible()
    const header = air.locator("[data-slot=collapsible-trigger]")
    await header.focus()
    await pressCopyKey(page)
    await expect.poll(() => readClipboard(page)).toBe("user-name/stack/air")
    await page.keyboard.press("o")
    await expect.poll(() => getOpenedUrls(page)).toEqual([stack.url])
    const opened = await pressAndExpectReviewOpened<BranchReviewWindowData>(page, () => page.keyboard.press("d"), 1)
    expect(opened.data).toMatchObject({ chain: ["air"], wholeStack: true })

    // the pointer on a row: D looks at that row, as while a row has the focus
    await findBranchRow(page, "bazel").hover()
    const row = await pressAndExpectReviewOpened<BranchReviewWindowData>(page, () => page.keyboard.press("d"), 2)
    expect(row.data).not.toHaveProperty("wholeStack", true)
    await page.mouse.move(0, 0)

    // P: Push with Children of the stack; with nothing left it says why, as its item in "⋯" does
    await runAndWaitForAnswer(page, "execute", () => page.keyboard.press("p"))
    expect((await remotePushes(repo)).at(-1)).toEqual(expect.arrayContaining(["air", "side-test"]))
    await expect(air.getByTestId("stack-island-push")).toHaveCount(0)
    await page.keyboard.press("p")
    await expect(page.locator("[data-slot=toast]").filter({ hasText: "Nothing to push: the stack is on the remote" })).toBeVisible()
  })

  test("should show Review Changes of a row and of the header only on hover and focus, its room kept, and review the whole stack from the header", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    await setupRepo("stack_island")
    await syncAndWaitForBranches()
    const air = island(page, "air")
    const ofRow = findBranchRow(page, "bazel").getByRole("button", { name: "Review Changes of bazel" })
    const ofStack = air.getByRole("button", { name: "Review Changes of the air stack" })
    const more = air.getByRole("button", { name: "More actions for the air stack" })
    await page.mouse.move(0, 0)
    await expect(ofRow).toHaveCSS("opacity", "0")
    await expect(ofStack).toHaveCSS("opacity", "0")
    const before = await more.boundingBox()

    await findBranchRow(page, "bazel").hover()
    await expect(ofRow).toHaveCSS("opacity", "1")
    await expect(ofStack).toHaveCSS("opacity", "0")
    await air.getByTestId("stack-island-root").hover()
    await expect(ofStack).toHaveCSS("opacity", "1")
    await expect(ofRow).toHaveCSS("opacity", "0")
    expect(await more.boundingBox()).toEqual(before)
    // the keyboard: the focus in the row, in the header
    await page.mouse.move(0, 0)
    await findBranchRow(page, "bazel").focus()
    await expect(ofRow).toHaveCSS("opacity", "1")
    await ofStack.focus()
    await expect(ofStack).toHaveCSS("opacity", "1")
    const opened = await pressAndExpectReviewOpened<BranchReviewWindowData>(page, () => ofStack.click(), 1)
    expect(opened.data).toMatchObject({ chain: ["air"], wholeStack: true })
    // the click is the button's: the island stays as it is
    await expect(air).toHaveAttribute("data-state", "open")
  })

  test("should ask in the row of the root before the header's push drops its remote commits, and leave out a branch whose drop nobody showed", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRepo("stack_island")
    await syncAndWaitForBranches()
    // Ann pushed a fix onto the remote branch of air and Bob one onto side-test's, both on master; a fetch brought them
    const theirs = await fixesOfOthersOnRemote(repo, { air: "Ann <ann@example.com>", "side-test": "Bob <bob@example.com>" })
    await runAndWaitForSync(page, () => page.getByTestId("sync-button").click())

    // the header's push asks first in the push button of air, which lists Ann's commit; nothing went yet
    const push = island(page, "air").getByTestId("stack-island-push")
    await expect(push).toHaveAccessibleName("Push with Children (6 branches)")
    await push.click()
    await expect(getPushButton(findBranchRow(page, "air"))).toHaveAttribute("aria-expanded", "true")
    const description = page.getByTestId("push-description").filter({ has: page.getByTestId("push-confirm") })
    await expect(description.getByTestId("dropped-commits")).toContainText("Fix air")
    await expect(description.getByTestId("dropped-commits")).not.toContainText("Fix side-test")
    expect(await remotePushes(repo)).toEqual([])

    // its Force Push runs the header's push on that drop: one push of air over Ann's commit and of the branches that drop
    // nothing; side-test, whose drop nobody showed, keeps Bob's commit
    await confirmForcePush(page, "Force Push Branch (2)")
    const sent = ["air", "bazel", "bridge", "deploy", "runtime", "side-fix"]
    expect(await remotePushes(repo)).toEqual([sent])
    await expectPushedToRemote(repo, sent)
    expect((await repo.getRemoteBranches())[virtualBranch("side-test")]).toBe(theirs["side-test"])
  })

  test("should take the whole stack branch along in the header's push once it is on the remote, and push it alone from the menu", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRepo("stack_island")
    await syncAndWaitForBranches()
    // its pull request or Safe Push put the stack branch on the remote; the sync rebuilt it with 2 commits that remote lacks
    await pushedBefore(page, repo, [stackBranchOf("air")], { lacking: 2 })
    const air = island(page, "air")
    const push = air.getByTestId("stack-island-push")

    // the header's push: the 7 branches and the stack branch, one more branch, named in the hover; its commits counted once
    await expect(push).toHaveAccessibleName("Push with Children (8 branches)")
    await expect(push).toHaveText("14")
    await push.hover()
    const description = page.getByTestId("stack-island-push-description")
    await expect(description).toContainText("Pushes 8 branches, parents first:")
    await expect(description).toContainText("user-name/stack/air · the whole stack branch · 2 commits")
    await runAndWaitForAnswer(page, "execute", () => push.click())
    // one push of the 8, the stack branch over what its remote had
    expect(await remotePushes(repo)).toEqual([["air", "bazel", "bridge", "deploy", "runtime", "side-fix", "side-test", "stack:air"]])
    await expectPushedToRemote(repo, [stackBranchOf("air")])
    await expect(push).toHaveCount(0)
    await page.mouse.move(0, 0)

    // the branches stay on the remote, the stack branch lacks its newest commit there again: the "⋯" pushes it alone
    await repo.pushInTerminal(branchOf(stackBranchOf("air")), { revision: `${branchOf(stackBranchOf("air"))}~1` })
    await runAndWaitForSync(page, () => page.getByTestId("sync-button").click())
    await expect(push).toHaveAccessibleName("Push with Children (the whole stack branch)")
    await expect(push).toHaveText("1")
    await air.getByRole("button", { name: "More actions for the air stack" }).click()
    await runAndWaitForAnswer(page, "execute", () => page.getByRole("menuitem", { name: "Push with Children (the whole stack branch)" }).click())
    await expect(page.locator("[data-slot=toast]").filter({ hasText: "Pushed the whole stack branch of air" })).toBeVisible()
    expect((await remotePushes(repo)).at(-1)).toEqual(["stack:air"])
    await expectPushedToRemote(repo, [stackBranchOf("air")])
  })

  test("should hold the push of the whole stack branch once every branch of the stack landed, and push what is left without the landed ones", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // the Safe Pushes of deploy and side-test run: between them they land every branch of the stack
    const deploy = robot("deploy", "deploy-robot")
    const sideTest = robot("side-test", "side-test-robot")
    const repo = await setupRepo("stack_island", { patronus: availableRobots(deploy, sideTest), pullRequests: availablePullRequests() })
    await syncAndWaitForBranches()
    // its pull request or a push put the stack branch on the remote; the sync rebuilt it with 2 commits that remote lacks
    await pushedBefore(page, repo, [stackBranchOf("air")], { lacking: 2 })
    const air = island(page, "air")
    const push = air.getByTestId("stack-island-push")
    await expect(push).toHaveCount(0)
    await expectNoIslandPush(page, "A Safe Push of side-test is running: it lands 2 commits of air with it")

    // both merged: nothing of the stack is left to push, its stack branch neither, though its remote lacks commits of it
    await mergeRunningRobots(page, repo, [deploy, sideTest])
    await expect(findBranchRow(page, "air").getByTestId("landed-with")).toHaveText("Landed with deploy")
    await expect(findBranchRow(page, "side-fix").getByTestId("landed-with")).toHaveText("Landed with side-test")
    const reason = "Landed in master with deploy and side-test"
    const nothingLeft = `${reason}: nothing of air and its children is left to push`
    await expect(push).toHaveCount(0)
    // the "⋯" of the island: Push with Children and the pull request of the whole stack, each saying why
    await air.getByRole("button", { name: "More actions for the air stack" }).click()
    await expectDisabledItems(page, [
      ["Push with Children", nothingLeft],
      ["Create Pull Request of the Stack…", reason],
    ])
    await page.keyboard.press("Escape")
    // the root's menu says it too, in its "Stack ›"
    await openContextMenu(page, findBranchRow(page, "air"))
    await openSubmenu(page, "Stack")
    await expectDisabledItems(page, [["Push with Children", nothingLeft]])
    await closeMenus(page)
    expect(await remotePushes(repo)).toEqual([])

    // a commit of side-test added since is what is left: it goes with the stack branch, the landed branches stay
    await runAndWaitForSync(page, async () => {
      await repo.commit("(side-fix/side-test) Test the manifest, part 3", { "side-test/part3.txt": "Test the manifest 3\n" }, 1704200000)
      await page.getByTestId("sync-button").click()
    })
    await expect(findBranchRow(page, "side-test").getByTestId("landed-with")).toHaveText("Landed · 1 commit after it")
    await expect(push).toHaveAccessibleName("Push with Children (2 branches)")
    await runAndWaitForAnswer(page, "execute", () => push.click())
    await expect(page.locator("[data-slot=toast]").filter({ hasText: "Pushed branch side-test" })).toBeVisible()
    expect(await remotePushes(repo)).toEqual([["side-test", "stack:air"]])
  })

  test("should land the whole stack in one Safe Push from the header, its popover at the header", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRepo("stack_island", { patronus: availableRobots() })
    await syncAndWaitForBranches()
    const held = await holdRemotePushes(repo)
    const { air, headerSlot, popover } = await refuseIslandStarts(page, repo)
    const safePushOfAir = wholeStackStartRequest("air")
    const lands = "Lands 7 branches · 14 commits into master in one Safe Push: air, bazel, … side-fix and side-test"

    // collapsed: the Safe Push of the whole stack, its stack branch, opens its popover at the header; the island stays
    // collapsed
    await air.getByTestId("stack-island-root").click()
    await expect(air).toHaveAttribute("data-state", "closed")
    const safePush = headerSlot.getByTestId("safe-push-button")
    await expect(safePush).toHaveText("Safe Push · 7")
    await safePush.hover()
    await expect(openTooltip(page)).toHaveText(lands)
    // it lands more than a row: the click opens the popover once its plan is read ("Checking…" until then)
    await runAndWaitForAnswer(page, "prepare", () => safePush.click())
    await expectWholeStackPopoverAt(popover, headerSlot)
    await expect(popover.getByTestId("safe-push-lands")).toHaveText(`${lands}.`)
    // no branch of the stack is on the remote: none to stay as it is there
    await expect(popover.getByTestId("safe-push-stack-branch")).toHaveText("Pushes only its stack branch user-name/stack/air.")
    await expect(air).toHaveAttribute("data-state", "closed")
    // Enter: the stack branch alone is pushed, its progress in the button of the start, the one indicator: the header's
    // push waits without it; then the robot starts from it
    await page.keyboard.press("Enter")
    // as the compact push of a row: the spinner and the percent, the push in its name
    await held.arrived()
    await expect(safePush).toHaveText(/^\d+%$/)
    await expect(safePush).toHaveAccessibleName(/^Pushing \d+%$/)
    await expect(safePush).toHaveAttribute("aria-busy", "true")
    const push = air.getByTestId("stack-island-push")
    await expect(push).toBeDisabled()
    await expect(push).not.toHaveAttribute("aria-busy", "true")
    expect((await repo.getPatronusLog()).starts).toEqual([])
    await runAndWaitForAnswer(page, "execute", () => held.release())
    await expectPatronusStarts(repo, [safePushOfAir])
    expect(await remotePushes(repo)).toEqual([["stack:air"]])
    await expectClosed(popover)
    await closeRefusal(page)
  })

  // a start a test, as the next ones: each start is seconds of push, gate and robot under load, and the starts of every
  // surface of the header in one test ran past its timeout (docs/design/e2e-testing.md, "A test of many starts")
  test("should start the whole stack from Safe Push Whole Stack of the island's ⋯, the popover at the header", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const { repo, air, headerSlot, popover } = await islandWithRefusedStarts(page, setupRepo, syncAndWaitForBranches)

    // expanded: "⋯" has the Safe Push and the Dry Run of the whole stack, and opens the same popover at the header
    await expect(air).toHaveAttribute("data-state", "open")
    await air.getByRole("button", { name: "More actions for the air stack" }).click()
    await expect(page.getByRole("menu", { name: "More actions for the air stack" }).getByRole("menuitem")).toHaveText([
      "Safe Push Whole Stack",
      "Dry Run Whole Stack",
      "Patronus",
      "Push with Children (7 branches)",
      "Review Whole Stack",
      "Copy",
      "Collapse Stack",
    ])
    // the item opens the popover once the plan of the whole stack is read, which takes seconds under load
    await runAndWaitForAnswer(page, "prepare", () => page.getByRole("menuitem", { name: "Safe Push Whole Stack" }).click())
    await expectWholeStackPopoverAt(popover, headerSlot)
    await startRefused(page, repo, () => popoverStart(page).click())
    await expectClosed(popover)
    // the start pushed the stack branch alone
    expect(await remotePushes(repo)).toEqual([["stack:air"]])
  })

  test("should start the whole stack with S and Enter on the island's header, the popover at the header", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const { repo, air, headerSlot, popover } = await islandWithRefusedStarts(page, setupRepo, syncAndWaitForBranches)

    // S right after the sync: its popover reads the facts of the start as they come, its start enabled once they did
    await air.getByRole("button", { name: /^air Stack · 7 branches/ }).focus()
    await page.keyboard.press("s")
    await expectWholeStackPopoverAt(popover, headerSlot)
    await startRefused(page, repo, () => page.keyboard.press("Enter"))
  })

  test("should start the whole stack with S and Enter on the row of its root, the popover at the header", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const { repo, headerSlot, popover } = await islandWithRefusedStarts(page, setupRepo, syncAndWaitForBranches)

    // the root's row hosts the whole stack, whose step the header right above it shows: its slot leaves the step to the
    // header, as its push leaves Push with Children there; S on the row starts the whole stack, its popover at the header
    const root = findBranchRow(page, "air")
    await expect(headerSlot.getByTestId("safe-push-button")).toHaveText("Safe Push · 7")
    await expect(root.getByTestId("safe-push-button")).toHaveCount(0)
    await root.focus()
    await page.keyboard.press("s")
    await expectWholeStackPopoverAt(popover, headerSlot)
    await startRefused(page, repo, () => page.keyboard.press("Enter"))
  })

  test("should open the popover of S pressed on the island's header before the sync built its stack branch, and start the whole stack from it", async ({ page, setupRepo }) => {
    const repo = await setupRepo("stack_island", { patronus: availableRobots() })
    const { air, headerSlot, popover } = await refuseIslandStarts(page, repo)
    // the island has no whole stack yet, its header no step
    await syncHeldAtTheStackBranch(page, repo)
    const header = air.getByRole("button", { name: /^air Stack · 7 branches/ })
    await expect(header).toBeVisible()
    await expect(headerSlot).toHaveCount(0)

    // S waits for the stack branch, never dropped: its popover opens at the header once the sync reported it, its plan
    // read as it loads, and Enter starts the whole stack
    await header.focus()
    await page.keyboard.press("s")
    await repo.holdRemoteAnswers({ release: ["stackBranches"] })
    await expectWholeStackPopoverAt(popover, headerSlot)
    await startRefused(page, repo, () => page.keyboard.press("Enter"))
  })

  test("should open the popover of S pressed on a row before the first sync gave its step, and start its Safe Push from it", async ({ page, setupRepo }) => {
    const repo = await setupRepo("stack_island", { patronus: availableRobots() })
    const { popover } = await refuseIslandStarts(page, repo)
    // the rows of the first sync show before it committed its table: no row has a step yet
    await syncHeldAtTheStackBranch(page, repo)
    const docs = findBranchRow(page, "docs")
    const slot = docs.getByTestId("next-step-slot")
    await expect(docs).toBeVisible()
    await expect(slot).toHaveCount(0)

    // S asks the start all the same: its popover opens at the slot once the row has it, its plan read as it loads, and
    // Enter starts the Safe Push
    await docs.focus()
    await page.keyboard.press("s")
    await repo.holdRemoteAnswers({ release: ["stackBranches"] })
    await expect(popover).toHaveAttribute("aria-label", "Safe Push of docs")
    await expect(popover.getByTestId("safe-push-start")).toBeEnabled()
    await expectPopoverAtSlot(popover, slot)
    await runAndWaitForAnswer(page, "execute", () => page.keyboard.press("Enter"))
    await expectPatronusStarts(repo, [startRequest("docs")])
    await closeRefusal(page)
  })

  test("should check the whole stack in a Dry Run from the island's ⋯, its popover at the header", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRepo("stack_island", { patronus: availableRobots() })
    await syncAndWaitForBranches()
    const { air, headerSlot, popover } = await refuseIslandStarts(page, repo)

    // Dry Run Whole Stack: checks the whole stack, its popover at the header too
    await air.getByRole("button", { name: "More actions for the air stack" }).click()
    await runAndWaitForAnswer(page, "prepare", () => page.getByRole("menuitem", { name: "Dry Run Whole Stack" }).click())
    await expect(popover).toHaveAttribute("aria-label", "Dry Run of the whole air stack")
    await expect(popover.getByTestId("safe-push-lands")).toHaveText("Checks 7 branches · 14 commits on master in one Dry Run: air, bazel, … side-fix and side-test.")
    await expectPopoverAtSlot(popover, headerSlot)
    await runAndWaitForAnswer(page, "execute", () => popoverStart(page).click())
    await expectPatronusStarts(repo, [wholeStackStartRequest("air", { mode: "DRY_RUN" })])
    await expect(page.locator("[data-slot=toast]", { hasText: "Cannot start the Dry Run" })).toBeVisible()
    // a Dry Run checks the stack branch on the remote too: it pushed it alone first
    expect(await remotePushes(repo)).toEqual([["stack:air"]])
  })

  test("should keep the popover of a row of the island at its slot, and review the whole stack in the window of its stack branch", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    await setupRepo("stack_island", { patronus: availableRobots() })
    await syncAndWaitForBranches()
    const air = island(page, "air")
    const popover = safePushPopover(page)

    // the row of deploy keeps its own popover at its slot: the Safe Push of deploy and what it is built on
    await openSafePushWithKey(page, "deploy")
    await expect(popover).toHaveAttribute("aria-label", "Safe Push of deploy")
    await expectPopoverAtSlot(popover, findBranchRow(page, "deploy").getByTestId("next-step-slot"))
    await page.keyboard.press("Escape")
    await expectClosed(popover)

    // Review Whole Stack: the review window of its stack branch, every branch of the stack
    await air.getByRole("button", { name: "More actions for the air stack" }).click()
    const opened = await pressAndExpectReviewOpened(page, () => page.getByRole("menuitem", { name: "Review Whole Stack" }).click(), 1)
    expect(opened).toMatchObject({ windowId: "review", title: "Review the whole air stack", data: { chain: ["air"], wholeStack: true } })
  })

  test("should disable the whole stack's Safe Push while its stack branch conflicts, and land it in pieces from the header", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRepo("stack_side_conflict", { patronus: availableRobots() })
    await syncAndWaitForBranches()
    await waitForStepFacts(page.getByTestId("next-step-slot"))
    await routeCommandError(page, "get_stack_independence", { code: "internal", message: "The trial build failed" })
    const { air, headerSlot, popover } = await refuseIslandStarts(page, repo)
    const conflict = /^The stack branch conflicts at [0-9a-f]{8} in config\.js: the stack lands in pieces$/

    // the button of the whole stack is there, disabled with the conflict of its stack branch
    const safePush = headerSlot.getByTestId("safe-push-button")
    await expect(safePush).toHaveText("Safe Push · 6")
    await expect(safePush).toHaveAttribute("aria-disabled", "true")
    await safePush.hover()
    await expect(openTooltip(page)).toHaveText(conflict)

    // the menu says the same of both starts, and offers the piece of the main line
    await air.getByRole("button", { name: "More actions for the air stack" }).click()
    const menu = page.getByRole("menu", { name: "More actions for the air stack" })
    await expect(menu.getByRole("menuitem", { name: "Safe Push Whole Stack" })).toHaveAttribute("aria-disabled", "true")
    await expect(menu.getByRole("menuitem", { name: "Dry Run Whole Stack" })).toHaveAttribute("aria-disabled", "true")
    // the button's description, which says the same, fades out first (and so does the one of "⋯")
    const conflictTooltip = openTooltip(page, { name: conflict })
    await expectClosed(conflictTooltip)
    await menu.getByRole("menuitem", { name: "Safe Push Whole Stack" }).hover()
    await expect(conflictTooltip).toHaveText(conflict)
    await runAndWaitForAnswer(page, "prepare", () => menu.getByRole("menuitem", { name: "Safe Push deploy" }).click())
    await expect(popover).toHaveAttribute("aria-label", "Safe Push of deploy")
    await expect(popover.getByTestId("safe-push-lands")).toHaveText("Lands deploy with air, bazel, bridge and runtime, which it is built on: 5 branches · 5 commits into master.")
    await expectPopoverAtSlot(popover, headerSlot)
    await page.keyboard.press("Escape")
    await expectClosed(popover)

    // S on the header says why it can't start, and lands it in pieces from the notice: the main line first
    await air.getByRole("button", { name: /^air Stack · 6 branches/ }).focus()
    await page.keyboard.press("s")
    const notice = page.locator("[data-slot=toast]").filter({ hasText: "Safe Push of the whole air stack can't start" })
    await expect(notice).toContainText("the stack lands in pieces")
    await runAndWaitForAnswer(page, "prepare", () => notice.getByRole("button", { name: "Safe Push deploy" }).click())
    await expect(popover).toHaveAttribute("aria-label", "Safe Push of deploy")
    await expectPopoverAtSlot(popover, headerSlot)
    await runAndWaitForAnswer(page, "execute", () => popoverStart(page).click())
    // the piece: the virtual branch of deploy, not the stack branch
    await expectPatronusStarts(repo, [startRequest("deploy")])
    expect(await remotePushes(repo)).toEqual([["air", "bazel", "bridge", "deploy", "runtime"]])
  })

  test("should show the last branch of the main line instead of its start while its pull request comes first", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // the stack branch conflicts, so the stack lands in pieces; deploy, the first piece, lacks the approvals of its code owners
    const repo = await setupRepo("stack_side_conflict", { patronus: availableRobots(), pullRequests: availablePullRequests() })
    await repo.setReviewAnswers({ answers: { deploy: NOT_EVALUATED } })
    await syncAndWaitForBranches()
    await waitForStepFacts(page.getByTestId("next-step-slot"))
    await expect(findBranchRow(page, "deploy").getByTestId("next-step")).toHaveText("Create Pull Request…")

    await island(page, "air")
      .getByRole("button", { name: /^air Stack · 6 branches/ })
      .focus()
    await page.keyboard.press("s")
    const notice = page.locator("[data-slot=toast]").filter({ hasText: "Safe Push of the whole air stack can't start" })
    await expect(notice).toContainText("the stack lands in pieces")
    await expect(notice.getByRole("button", { name: "Safe Push deploy" })).toHaveCount(0)
    await notice.getByRole("button", { name: "Show deploy" }).click()
    await expect(findBranchRow(page, "deploy")).toBeFocused()
    expect((await repo.getPatronusLog()).starts).toEqual([])
  })

  test("should collapse a side stack into its root, from its chip and with Alt+Left before the whole stack", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stack_island")
    await syncAndWaitForBranches()
    const air = island(page, "air")
    // side-fix forks off bazel and side-test is built on it: its chip sizes the side stack
    const chip = getStackChip(findBranchRow(page, "side-fix"))
    await expect(chip).toContainText("2 branches")
    await chip.click()
    await expect(chip).toHaveAttribute("data-stack", "collapsed")
    await expect.poll(() => rowNames(air)).toEqual(["air", "bazel", "side-fix", "bridge", "runtime", "deploy"])
    await chip.click()
    await expect.poll(() => rowNames(air)).toEqual(["air", "bazel", "side-fix", "side-test", "bridge", "runtime", "deploy"])

    // as ← in a tree: the side stack first, its root takes the focus; then the whole stack
    await findBranchRow(page, "side-test").focus()
    await page.keyboard.press("Alt+ArrowLeft")
    await expect(findBranchRow(page, "side-fix")).toBeFocused()
    await expect.poll(() => rowNames(air)).toEqual(["air", "bazel", "side-fix", "bridge", "runtime", "deploy"])
    await page.keyboard.press("Alt+ArrowRight")
    await expect.poll(() => rowNames(air)).toContain("side-test")
    await page.keyboard.press("Alt+ArrowLeft")
    await page.keyboard.press("Alt+ArrowLeft")
    await expect(air).toHaveAttribute("data-state", "closed")
  })
})
