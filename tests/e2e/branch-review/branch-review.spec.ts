// @spec openspec/specs/branch/branch-review/spec.md
import type { Page } from "@playwright/test"
import type { PatronusProfile, PatronusReviewRequirement } from "../../../src/lib/bindings"
import type { ReviewRunRequest } from "../../../src/lib/review-runs"
import type { BranchReviewWindowData } from "../../../src/types/sub-window"
import { test, expect, expectErrorLog } from "../fixtures/test-fixtures"
import { expandBranch, findBranchRow, getBranchCommitRow, restOnBranchRow } from "../helpers/branch-helpers"
import { readClipboard, setupClipboardPermissions } from "../helpers/clipboard-helpers"
import { settledInvokes } from "../helpers/ipc-helpers"
import { AWAITING_CODE_OWNER, NO_REVIEW_NEEDED, ROBOTS_NOW, availableRobots, codeOwner, evaluatedGroup, minutes, robot, robotUrl, willFail } from "../helpers/patronus-helpers"
import { getCommitPreview } from "../helpers/preview-helpers"
import { availablePullRequests, createPullRequestDialog, getOpenedUrls, gitHubRequests, pullRequest } from "../helpers/pull-request-helpers"
import { remotePushes, virtualBranch } from "../helpers/push-helpers"
import { addRecentProject, switchRepository } from "../helpers/repository-switch-helpers"
import { reviewSidebar, turnOnReviewPlan } from "../helpers/review-plan-helpers"
import { openBranchPreview } from "../helpers/review-status-helpers"
import { openReviewWindow, pressAndExpectReviewOpened } from "../helpers/review-window-helpers"
import { popoverStart, safePushPopover } from "../helpers/safe-push-helpers"
import { clickContextMenuItem, openContextMenu, openSubmenu } from "../helpers/selection-helpers"
import { getEmittedEvents, getOpenedSubWindows, openLinkedSubWindow, openSubWindowPage, reopenLinkedSubWindow } from "../helpers/sub-window-helpers"
import { emitTauriEvent, runAndWaitForAnswer, runAndWaitForSync } from "../helpers/sync-helpers"
import type { TestRepositoryBuilder } from "../helpers/test-repository"
import { holdCommandCalls, recordCommand, recordRewrites, expectClosed, openTooltip } from "../helpers/wait-helpers"

/** The paths of the diffs the review shows, in the order of the tree: directories first */
/** The heads a `get_review` answer gives, `name=head` of each part, for the record of what a window read */
function answeredHeads(body: unknown): string {
  const segments: string[] = []
  const walk = (value: unknown): void => {
    if (Array.isArray(value)) {
      value.forEach(walk)
    } else if (value !== null && typeof value === "object") {
      const { name, head } = value as { name?: unknown; head?: unknown }
      if (typeof name === "string" && typeof head === "string") {
        segments.push(`${name}=${head.slice(0, 8)}`)
      } else {
        Object.values(value).forEach(walk)
      }
    }
  }
  walk(body)
  return segments.join(", ")
}

/**
 * The record of the reads of the stack of the review window `window` (`get_review`): each with the heads the window
 * decided to read it again for (`data-read-tips`, the tips of the table of its session), its version and the heads it
 * showed then, each answer with the heads it gave, so a failure of a test that counts the reads names what each was for
 */
function recordReads(window: Page): { reads: () => number; record: () => string; explained: (wait: Promise<void>) => Promise<void> } {
  const lines: string[] = []
  const started = Date.now()
  let reads = 0
  const note = (line: string) => lines.push(`+${Date.now() - started} ms ${line}`)
  const review = window.getByTestId("review-window")
  window.on("request", request => {
    if (request.url().endsWith("/invoke/get_review")) {
      reads++
      void Promise.all([
        review.getAttribute("data-read-tips"),
        review.getAttribute("data-view-version"),
        window.getByTestId("branch-review-segment").evaluateAll(shown => shown.map(it => `${it.dataset.name}=${(it.dataset.head ?? "").slice(0, 8)}`).join(", ")),
      ]).then(([tips, version, shown]) => note(`read ${reads} at view ${version} for tips ${tips}, the window showing ${shown}`))
    }
  })
  window.on("response", response => {
    if (response.url().endsWith("/invoke/get_review")) {
      void response.json().then(body => note(`answer: ${answeredHeads(body)}`))
    }
  })
  const record = () => `the stack was read ${reads} times since the count began:\n${lines.join("\n")}`
  // `wait`, whose failure says what the window read and why, and what it shows then: the review it read last is on
  // screen only once its files and diffs are read, and until then the window keeps the one before (`aria-busy`)
  const explained = async (wait: Promise<void>) => {
    try {
      await wait
    } catch (error) {
      const busy = await window.getByTestId("branch-review-body").getAttribute("aria-busy")
      const shown = await window.getByTestId("branch-review-segment").evaluateAll(parts => parts.map(it => `${it.dataset.name}=${(it.dataset.head ?? "").slice(0, 8)}`).join(", "))
      const now = `then the window showed ${shown}, ${busy === "true" ? "reading the review it read last (aria-busy)" : "reading nothing"}`
      throw new Error(`${error instanceof Error ? error.message : String(error)}\n${record()}\n${now}`, { cause: error })
    }
  }
  return { reads: () => reads, record, explained }
}

async function reviewedPaths(page: Page): Promise<string[]> {
  return page.getByTestId("review-file-header").evaluateAll(headers => headers.map(header => header.getAttribute("data-path")!))
}

/** The header of the diff of `path` */
function fileHeader(page: Page, path: string) {
  return page.locator(`[data-testid=review-file-header][data-path='${path}']`)
}

/** `name:count` of the owner chips */
async function ownerChips(page: Page): Promise<string[]> {
  return page.getByTestId("branch-review-owner").evaluateAll(chips => chips.map(chip => chip.textContent!))
}

/** Shows the window in the page, at its first diff */
async function showReviewWindow(page: Page, opened: Awaited<ReturnType<typeof openReviewWindow>>): Promise<BranchReviewWindowData> {
  await openSubWindowPage(page, opened)
  await expect(page.getByTestId("review-file-header").first()).toBeVisible()
  return opened.data
}

async function openReviewOf(page: Page, branch: string): Promise<BranchReviewWindowData> {
  return showReviewWindow(page, await openReviewWindow(page, branch))
}

/** The merge profiles Patronus offers on master (`patronusProfiles`) besides the default checks */
const PROFILES = { profiles: [{ id: "broad", name: "Broad Change", description: "All the tests", allowedPushModes: [], skipsReview: null }] satisfies PatronusProfile[] }

const LOGIN_PULL_REQUEST = pullRequest("login", 42)

/** stacked_ownership with auth pushed, without a pull request: its code owner has to approve in one (row 7) */
async function setupAuthWithoutPullRequest(
  page: Page,
  setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<unknown>,
) {
  const repo = await setupRepo("stacked_ownership", {
    syncOverrides: { remote: { auth: { remoteExists: true, unpushedCommits: [], myUnpushedCount: 0, commitsBehind: 0, fastForward: true } } },
    patronus: { ...availableRobots(), githubRepository: "acme/monorepo" },
    // the code owner a collaborator; the next pull request created is #77
    pullRequests: { ...availablePullRequests(), users: [{ login: "pshah", name: "Priya Shah" }], nextNumber: 77 },
    patronusProfiles: PROFILES,
  })
  await repo.setReviewAnswers({ answers: { auth: AWAITING_CODE_OWNER } })
  await syncAndWaitForBranches()
  await expect(findBranchRow(page, "auth").getByTestId("next-step-slot")).toHaveAttribute("data-step", "createPullRequest")
  return repo
}

/**
 * stacked_ownership with the robots and the pull request of login, no approval needed: the Safe Push of each part is
 * offered; with `otherRepository`, the path of another repository, the main window lists it to switch to
 */
async function setupLoginWithPullRequest(
  page: Page,
  setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<unknown>,
  { otherRepository }: { otherRepository?: string } = {},
) {
  const repo = await setupRepo("stacked_ownership", { patronus: availableRobots(), pullRequests: availablePullRequests(LOGIN_PULL_REQUEST), patronusProfiles: PROFILES })
  await repo.setReviewAnswers({ answers: { auth: NO_REVIEW_NEEDED, login: NO_REVIEW_NEEDED } })
  if (otherRepository !== undefined) {
    await addRecentProject(page, otherRepository)
  }
  await syncAndWaitForBranches()
  // the robots, the pull requests and the approvals load after the sync: the steps wait for them
  for (const branch of ["auth", "login"]) {
    await expect(findBranchRow(page, branch).getByTestId("next-step-slot")).toHaveAttribute("data-step", "safePush")
  }
  await expect(findBranchRow(page, "login").getByTestId("pull-request-chip")).toBeVisible()
  return repo
}

/** What the window asked the main window to run at the rows (`review/run`), without the ids */
async function windowRuns(page: Page): Promise<Omit<ReviewRunRequest, "id">[]> {
  return (await getEmittedEvents<ReviewRunRequest>(page, "review/run")).map(({ id: _id, ...request }) => request)
}

/** The labels of the buttons of the title bar of the window: the actions of the part, then "⋯" */
async function titleBarActions(window: Page): Promise<string[]> {
  return (
    window
      .getByTestId("branch-review-actions")
      .getByRole("button")
      // the label of an action is its first text, beside its key; "⋯" is named by its label
      .evaluateAll(buttons => buttons.map(button => button.getAttribute("aria-label") ?? button.querySelector("span")?.textContent ?? ""))
  )
}

/**
 * Closes the review window `first` once the owner chip Design it chose is remembered for the repository (by the writer
 * of the settings), and opens the review window of `branch`
 */
async function reopenOnDesign(page: Page, first: Page, testStore: { get: (key: string) => Promise<unknown> }, branch: string): Promise<Page> {
  await expect.poll(() => testStore.get("recentProjects")).toMatchObject([{ reviewOwnerChip: { kind: "owner", name: "Design" } }])
  await first.close()
  return openLinkedSubWindow(page, await openReviewWindow(page, branch))
}

test.describe("Opening the review", () => {
  test("should open the review of a branch in its window from its row, its menu and its preview", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stacked_ownership")
    await syncAndWaitForBranches()
    const preview = page.getByTestId("branch-preview")
    const plain = { range: "own", filter: { kind: "all" }, commitId: null, path: null }

    // D on the focused row: the window, no preview
    await findBranchRow(page, "login").focus()
    const byKey = await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1)
    expect(byKey).toMatchObject({ title: "Review login", data: { chain: ["auth", "login"], focus: plain } })
    await expectClosed(preview)

    // Review Changes of the menu, the only review item
    await findBranchRow(page, "auth").click({ button: "right" })
    await expect(page.getByRole("menuitem", { name: "Open in Window" })).toHaveCount(0)
    expect((await pressAndExpectReviewOpened(page, () => page.getByRole("menuitem", { name: "Review Changes" }).click(), 2)).title).toBe("Review auth")

    // D in the preview, and the button of its footer: the window, the preview closes
    await findBranchRow(page, "login").focus()
    await page.keyboard.press(" ")
    await expect(preview.getByTestId("branch-preview-body")).toBeFocused()
    expect((await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 3)).data.focus).toEqual(plain)
    await expectClosed(preview)
    await findBranchRow(page, "login").focus()
    await page.keyboard.press(" ")
    expect((await pressAndExpectReviewOpened(page, () => preview.getByTestId("branch-preview-review").click(), 4)).title).toBe("Review login")
    await expectClosed(preview)

    // in the window P is the previous change, not a push: J moves to the next file, P back to the change of the first
    // once the diffs are read (before, N and P find no change)
    await showReviewWindow(page, byKey)
    const position = page.getByTestId("review-position")
    await expect(position).toHaveText(/File 1 \/ \d+$/)
    await expect(page.getByTestId("diff-view")).toBeVisible()
    await expect(page.getByTestId("diff-view")).not.toHaveAttribute("aria-busy")
    await page.locator("[aria-label='Changes of the commit']").focus()
    await page.keyboard.press("j")
    await expect(position).toHaveText(/File 2 \/ \d+$/)
    await page.keyboard.press("p")
    await expect(position).toHaveText(/File 1 \/ \d+$/)
    expect(await windowRuns(page)).toEqual([])
  })
})

test.describe("A commit of the branch preview", () => {
  test("should review a commit of the branch preview in the review of the branch, at the commit", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stacked_ownership")
    await syncAndWaitForBranches()
    const preview = await openBranchPreview(page, "login")
    const commit = preview.getByTestId("branch-preview-commit").filter({ hasText: "Add the login form" })
    const opened = await pressAndExpectReviewOpened(page, () => commit.getByTestId("branch-preview-commit-review").click(), 1)
    expect(opened.data).toMatchObject({ chain: ["auth", "login"], focus: { commitId: expect.stringMatching(/^[0-9a-f]{40}$/) } })
    expect(opened.title).toMatch(/^Review login · [0-9a-f]{8}$/)
    // the preview closes once the window opened
    await expectClosed(preview)
    await openSubWindowPage(page, opened)
    await expect(page.getByTestId("range-review-commit-header")).toContainText("Add the login form")
  })
})

test.describe("Reading the review ahead", () => {
  test(
    "should read the review of a branch ahead as its window opens, once per state, and nothing on a hover or a focus of its row",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await setupRepo("stacked_ownership")
      await syncAndWaitForBranches()
      // the server reads it: the test only records the command
      const prefetches = await recordCommand(page, "prefetch_review")

      // the pointer rests on the row, the row gets the focus: nothing is read
      await restOnBranchRow(page, "login")
      await findBranchRow(page, "login").focus()
      await expect(findBranchRow(page, "login")).toBeFocused()
      await settledInvokes(page)
      expect(prefetches).toEqual([])

      // D opens the window and reads its own part on its parent, the stack from the root
      expect((await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 1)).title).toBe("Review login")
      await settledInvokes(page)
      expect(prefetches).toMatchObject([{ review: { target: { kind: "branch", chain: ["auth", "login"] } }, part: "own" }])

      // Review Changes of its menu: the window comes to the front, the branch is read already
      await openReviewWindow(page, "login")
      await settledInvokes(page)
      expect(prefetches).toHaveLength(1)

      // another branch: its own read
      await openReviewWindow(page, "auth")
      await settledInvokes(page)
      expect(prefetches).toMatchObject([
        { review: { target: { kind: "branch", chain: ["auth", "login"] } }, part: "own" },
        { review: { target: { kind: "branch", chain: ["auth"] } }, part: "own" },
      ])
    },
  )
})

test.describe("The scopes of the stack", () => {
  test(
    "should keep an unavailable Whole Stack in the scopes, announced as unavailable, its reason on hover, a press changing nothing",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      // the `stack_island` template, its stack branch not built: the review of the whole air stack can't open
      await setupRepo("stack_island", { syncOverrides: { stacks: { air: { tip: null } } } })
      await syncAndWaitForBranches()
      const window = await openLinkedSubWindow(page, await openReviewWindow(page, "bazel"))
      const whole = window.getByTestId("branch-review-whole-stack")
      await expect(whole).toHaveAttribute("aria-disabled", "true")
      await whole.hover()
      await expect(openTooltip(window)).toHaveText("The stack branch is not built yet: sync first")
      // a press (forced: Playwright waits for an enabled element) opens no review and presses nothing; From Root after it
      // still changes the scope
      await whole.click({ force: true })
      await expect(whole).toHaveAttribute("aria-pressed", "false")
      const fromRoot = window.getByRole("button", { name: "From Root" })
      await fromRoot.click()
      await expect(fromRoot).toHaveAttribute("aria-pressed", "true")
      await expect(whole).toHaveAttribute("aria-pressed", "false")
      expect(await getOpenedSubWindows(page)).toHaveLength(1)
    },
  )

  test("should move the review of a branch up to the whole stack, and down to a branch of it and to the branch of a commit", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // the `stack_island` template: air, bazel, bridge, runtime, deploy, and side-fix, side-test off bazel; two commits each
    await setupRepo("stack_island")
    await syncAndWaitForBranches()
    const window = await openLinkedSubWindow(page, await openReviewWindow(page, "bazel"))
    const whole = window.getByTestId("branch-review-whole-stack")
    await expect(window.getByRole("button", { name: "From Root" })).toHaveAttribute("aria-pressed", "false")
    await expect(whole).toHaveAttribute("aria-pressed", "false")

    // up: the stack branch, the chain the window showed as the way back
    // the window opens it itself, as the menus of the rows would
    const stack = await pressAndExpectReviewOpened(window, () => whole.click(), 1)
    expect(stack).toMatchObject({
      title: "Review the whole air stack",
      data: {
        chain: ["air"],
        wholeStack: true,
        from: [
          { name: "air", commits: 2 },
          { name: "bazel", commits: 2 },
        ],
      },
    })
    await reopenLinkedSubWindow(window, stack)
    await expect(whole).toHaveAttribute("aria-pressed", "true")
    const segments = window.getByTestId("branch-review-segment")
    await expect(segments).toHaveText(["air2", "bazel2"])

    // each commit of the whole stack names its branch, whose review its heading opens at the commit
    const fix = window.getByTestId("range-review-commit").filter({ hasText: "Fix the jar manifest, part 2" })
    await expect(fix.getByTestId("review-commit-branch")).toHaveText("side-fix")
    await fix.click()
    const atCommit = await pressAndExpectReviewOpened(window, () => window.getByTestId("range-review-commit-header").getByRole("button", { name: "Review side-fix" }).click(), 2)
    expect(atCommit.data).toMatchObject({ chain: ["air", "bazel", "side-fix"], focus: { commitId: expect.stringMatching(/^[0-9a-f]{40}$/) } })
    expect(atCommit.data.wholeStack).toBeUndefined()
    expect(atCommit.title).toMatch(/^Review side-fix · [0-9a-f]{8}$/)

    // down: a segment of the way back reviews its branch
    const back = await pressAndExpectReviewOpened(window, () => segments.first().click(), 3)
    expect(back.data).toMatchObject({ chain: ["air"] })
    expect(back.data.wholeStack).toBeUndefined()
  })

  test("should name the branch of each commit row of the plan's tree, from the root and in the whole stack, and review the branch of a commit shown alone", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    turnOnReviewPlan(await setupRepo("stack_island"))
    await syncAndWaitForBranches()
    const window = await openLinkedSubWindow(page, await openReviewWindow(page, "bazel"))
    const { commitRow, column } = reviewSidebar(window)

    // From Root, a part of two branches: the tree orders the commits by step, so each row says its branch, which the
    // column said by its headings
    await window.getByRole("button", { name: "From Root" }).click()
    await expect(commitRow("Add the agent, part 1").getByTestId("review-commit-branch")).toHaveText("air")
    await expect(commitRow("Build the deploy jar, part 2").getByTestId("review-commit-branch")).toHaveText("bazel")
    await expect(commitRow("Build the deploy jar, part 2")).toHaveAttribute("aria-description", /bazel, commit [0-9a-f]{8}$/)
    await expect(column).toHaveCount(1)

    // the whole stack: each commit row names the branch it came from; Enter shows it alone, whose heading reviews its branch
    await reopenLinkedSubWindow(window, await pressAndExpectReviewOpened(window, () => window.getByTestId("branch-review-whole-stack").click(), 1))
    const fix = commitRow("Fix the jar manifest, part 2")
    await expect(fix.getByTestId("review-commit-branch")).toHaveText("side-fix")
    await expect(column).toHaveCount(1)
    await fix.click()
    await fix.press("Enter")
    const header = window.getByTestId("range-review-commit-header")
    await expect(header).toContainText("Fix the jar manifest, part 2")
    const atCommit = await pressAndExpectReviewOpened(window, () => header.getByRole("button", { name: "Review side-fix" }).click(), 2)
    expect(atCommit.data).toMatchObject({ chain: ["air", "bazel", "side-fix"], focus: { commitId: expect.stringMatching(/^[0-9a-f]{40}$/) } })
  })

  test("should go down from the review of the whole stack the island opens, along its main line", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stack_island")
    await syncAndWaitForBranches()
    await page.getByTestId("stack-island").getByRole("button", { name: "More actions for the air stack" }).click()
    const opened = await pressAndExpectReviewOpened(page, () => page.getByRole("menuitem", { name: "Review Whole Stack" }).click(), 1)
    expect(opened.data.from?.map(branch => branch.name)).toEqual(["air", "bazel", "bridge", "runtime", "deploy"])
    // a segment pressed before the window holds the view of its session goes down once it does: the branch is in it
    let view: Awaited<ReturnType<typeof holdCommandCalls>> | undefined
    const window = await openLinkedSubWindow(page, opened, {
      beforeLoad: async window => {
        view = await holdCommandCalls(window, "subscribe_view")
      },
    })
    await expect.poll(() => view?.calls.length).toBe(1)
    const segment = await pressAndExpectReviewOpened(
      window,
      async () => {
        await window.getByTestId("branch-review-segment").filter({ hasText: "runtime" }).click()
        view?.release()
      },
      1,
    )
    expect(segment.data).toMatchObject({ chain: ["air", "bazel", "bridge", "runtime"] })
  })

  test("should offer the whole stack of a straight chain on a branch with branches built on it, as the last one from the root", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // the `stack_push_alone` template: perf-part-2 stacked on IJPL-900006, a straight chain
    await setupRepo("stack_push_alone")
    await syncAndWaitForBranches()
    const window = await openLinkedSubWindow(page, await openReviewWindow(page, "IJPL-900006"))
    const whole = window.getByTestId("branch-review-whole-stack")
    await whole.hover()
    await expect(openTooltip(window)).toHaveText("IJPL-900006 to perf-part-2 on origin/master: 2 branches · 3 commits, what the Safe Push of perf-part-2 lands")
    expect((await pressAndExpectReviewOpened(window, () => whole.click(), 1)).data).toMatchObject({ chain: ["IJPL-900006", "perf-part-2"], focus: { range: "all" } })

    // the last branch: From Root is the whole stack already
    await reopenLinkedSubWindow(window, await openReviewWindow(page, "perf-part-2"))
    await expect(window.getByRole("button", { name: "From Root" })).toBeVisible()
    await expect(whole).toHaveCount(0)
  })
})

/**
 * stacked_ownership with the code-owner check of login answering `answer`, held: the review window of login open before
 * the check answers, its diffs shown; `beforeLoad` routes the window's commands before it asks
 */
async function openLoginBeforeTheCheck(
  page: Page,
  setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<unknown>,
  answer: PatronusReviewRequirement,
  beforeLoad?: (window: Page) => Promise<unknown>,
): Promise<{ repo: TestRepositoryBuilder; window: Page }> {
  const repo = await setupRepo("stacked_ownership", { patronus: { ...availableRobots(), githubRepository: "acme/monorepo" }, pullRequests: availablePullRequests() })
  await repo.setReviewAnswers({ answers: { login: answer } })
  await repo.holdRemoteAnswers({ hold: ["readiness"] })
  await syncAndWaitForBranches()
  await repo.arrival("readiness")
  const window = await openLinkedSubWindow(page, await openReviewWindow(page, "login"), { beforeLoad })
  await expect(window.getByTestId("review-file-header").first()).toBeVisible()
  return { repo, window }
}

test.describe("Branch review window", () => {
  test("should mark the groups that need approval as the code-owner check answers while the window is open", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const { repo, window } = await openLoginBeforeTheCheck(page, setupRepo, syncAndWaitForBranches, AWAITING_CODE_OWNER)
    // the check hasn't answered: the owners of the files, no group that needs approval
    await expect.poll(() => ownerChips(window)).toEqual(["All4", "Auth Team1", "Design1", "Monorepo1", "UI Team1"])

    // it answers: the window marks its group without being opened again
    await repo.holdRemoteAnswers({ release: ["readiness"] })
    const group = window.getByTestId("branch-review-owner").filter({ hasText: "Code Insight" })
    await expect(group).toHaveText("Code Insight4")
    await group.hover()
    await expect(openTooltip(window, { name: "Needs approval for a Safe Push" })).toBeVisible()
  })

  test("should mark the groups of a code-owner check that answered before the session of the window told it the branches", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // the subscription of the window held: it shows the diffs it reads before its session told it the branches
    let view: Awaited<ReturnType<typeof holdCommandCalls>> | undefined
    const { repo, window } = await openLoginBeforeTheCheck(page, setupRepo, syncAndWaitForBranches, AWAITING_CODE_OWNER, async window => {
      view = await holdCommandCalls(window, "subscribe_view")
    })
    await expect.poll(() => view?.calls.length).toBe(1)
    // the check answers first: the steps of the main window stop waiting for it
    const waiting = page.locator("[data-testid='next-step-slot'][data-waits-for='readiness']")
    await expect(waiting).not.toHaveCount(0)
    await repo.holdRemoteAnswers({ release: ["readiness"] })
    await expect(waiting).toHaveCount(0)

    // the first view of the window's session brings the branches with the answer: the groups are of the tip it was
    // checked at, which the window holds now
    view?.release()
    await expect(window.getByTestId("review-window")).toHaveAttribute("data-view-version", /./)
    await expect(window.getByTestId("branch-review-owner").filter({ hasText: "Code Insight" })).toHaveText("Code Insight4")
  })

  test("should stay at the file on screen by its path when a sync moves the head while the chip of its group shows fewer files, until the check of the new head answers", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // the group Design of the check: the files of ui/ and the README; the OWNERSHIP files name Design the owner of ui/*.css
    const design = (paths: string[]): PatronusReviewRequirement => ({
      required: true,
      mergeRequest: null,
      groups: [evaluatedGroup("Design", false, [codeOwner("Priya Shah", "pshah", { suggested: true, approvalState: "reviewing" })], { paths, branchWide: false })],
      skipped: false,
    })
    // the window opens before the check answers: it knows the groups only as the check of the head tells them
    const { repo, window } = await openLoginBeforeTheCheck(page, setupRepo, syncAndWaitForBranches, design(["README.md", "ui/login.css", "ui/login.js"]))
    const position = window.getByTestId("review-position")
    const tree = window.getByRole("tree", { name: "Changed files" })
    await repo.holdRemoteAnswers({ release: ["readiness"] })
    await expect.poll(() => ownerChips(window)).toContain("Design3")
    await window.getByTestId("branch-review-owner").filter({ hasText: "Design" }).click()
    await expect.poll(() => reviewedPaths(window)).toEqual(["ui/login.css", "ui/login.js", "README.md"])
    await tree.getByRole("treeitem", { name: "login.js" }).click()
    await expect(position).toHaveText("All Changes · File 2 / 3 · Design")

    // a new head: until its check answers, the chip is the owner Design of the OWNERSHIP files, whose files lack login.js
    await repo.setReviewAnswers({ answers: { login: design(["README.md", "ui/button.css", "ui/login.css", "ui/login.js"]) } })
    await repo.holdRemoteAnswers({ hold: ["readiness"] })
    await repo.commit("(login) Style the button", { "ui/button.css": "button {}\n" }, 1704124800)
    await syncAndWaitForBranches()
    await expect.poll(() => reviewedPaths(window)).toEqual(["ui/button.css", "ui/login.css"])
    await repo.arrival("readiness")
    await repo.holdRemoteAnswers({ release: ["readiness"] })
    await expect.poll(() => reviewedPaths(window)).toEqual(["ui/button.css", "ui/login.css", "ui/login.js", "README.md"])
    await expect(position).toHaveText("All Changes · File 3 / 4 · Design")
    await expect(tree.getByRole("treeitem", { name: "login.js" })).toHaveAttribute("aria-selected", "true")
  })

  test("should review a stacked branch on its parent, then the whole stack, by owner", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stacked_ownership")
    await syncAndWaitForBranches()
    const data = await openReviewOf(page, "login")
    // its own part, all files, all changes, the first file
    expect(data).toMatchObject({
      chain: ["auth", "login"],
      baselineBranch: "origin/master",
      focus: { range: "own", filter: { kind: "all" }, commitId: null, path: null },
    })

    // the branch on top of its parent: the files of its own two commits
    const segments = page.getByTestId("branch-review-segment")
    await expect(segments).toHaveText(["auth1", "login2"])
    await expect(segments.nth(1)).toHaveAttribute("aria-pressed", "true")
    await expect.poll(() => reviewedPaths(page)).toEqual(["auth/token.js", "ui/login.css", "ui/login.js", "README.md"])
    // the stack is the title bar of the window
    await expect(page.getByRole("banner").getByTestId("branch-review-stack")).toBeVisible()
    // the owners by the OWNERSHIP files of the baseline, the most files first, above the files they mark
    await expect.poll(() => ownerChips(page)).toEqual(["All4", "Auth Team1", "Design1", "Monorepo1", "UI Team1"])
    await expect(page.getByTestId("review-sidebar").getByTestId("branch-review-owners")).toBeVisible()
    await expect(fileHeader(page, "ui/login.css").getByTestId("review-file-owner")).toHaveText("Design")

    // a chip filters the files to UI Team: login.js is the only one, and the footer counts that set
    await page.getByRole("tree", { name: "Changed files" }).getByRole("treeitem", { name: "login.js" }).click()
    await expect(page.getByTestId("review-position")).toHaveText("All Changes · File 3 / 4")
    await page.getByTestId("branch-review-owner").filter({ hasText: "UI Team" }).click()
    await expect(fileHeader(page, "README.md")).toHaveCount(0)
    await expect.poll(() => reviewedPaths(page)).toEqual(["ui/login.js"])
    await expect(page.getByTestId("review-position")).toHaveText("All Changes · File 1 / 1 · UI Team")

    // all files again: the same path remains selected at its place in the whole range
    await page.getByTestId("branch-review-owner").filter({ hasText: "All" }).click()
    await expect(fileHeader(page, "README.md")).toBeVisible()
    await expect(page.getByTestId("review-position")).toHaveText("All Changes · File 3 / 4")

    // the parent alone, one commit: the bar shows the part at once, the review keeps the files on screen until the files
    // of the part are read, then no column, the commit above its diffs
    const rangeFiles = await holdCommandCalls(page, "get_range_files")
    await segments.first().click()
    await expect(segments.first()).toHaveAttribute("aria-pressed", "true")
    await expect.poll(() => rangeFiles.calls.length).toBe(1)
    await expect.poll(() => reviewedPaths(page)).toEqual(["auth/token.js", "ui/login.css", "ui/login.js", "README.md"])
    await expect(page.getByTestId("branch-review-body")).toHaveAttribute("aria-busy", "true")
    rangeFiles.release()
    await expect.poll(() => reviewedPaths(page)).toEqual(["auth/token.js"])
    await expect(page.getByTestId("branch-review-body")).not.toHaveAttribute("aria-busy")
    await expect(page.getByTestId("range-review-commits")).toHaveCount(0)
    await expect(page.getByTestId("range-review-commit-header")).toContainText("Add the token")
    // then extended to the reviewed branch: the whole stack from the baseline
    await segments.nth(1).click({ modifiers: ["Shift"] })
    await expect(page.getByRole("button", { name: "From Root" })).toHaveAttribute("aria-pressed", "true")
    await expect.poll(() => reviewedPaths(page)).toEqual(["auth/token.js", "ui/login.css", "ui/login.js", "README.md"])

    // one commit of the part, under the name of its branch (the virtual commits have no prefix)
    const commits = page.getByTestId("range-review-commits")
    await expect(commits.getByText("auth", { exact: true })).toBeVisible()
    await expect(commits.getByTestId("range-review-commit")).toHaveText([/^All Changes3 commits$/, /^Style the form/, /^Add the login form/, /^Add the token/])
    await commits.getByTestId("range-review-commit").nth(1).click()
    await expect.poll(() => reviewedPaths(page)).toEqual(["ui/login.css", "README.md"])
    await expect(commits.getByTestId("range-review-commit").nth(1)).toHaveAttribute("aria-selected", "true")
    // the commit above its diffs: its subject, its author
    const header = page.getByTestId("range-review-commit-header")
    await expect(header).toContainText("Style the form")
    await expect(header).toContainText("Test User")
    await expect(page.getByTestId("review-position")).toHaveText(/^Commit 1 \/ 3 · File \d \/ 2$/)
    await expect(page.getByTestId("review-window-footer")).toContainText("Commits")

    // ⌥↓ twice from the diffs: the second while the next commit loads, the review keeps the focus
    await page.getByTestId("commit-review-code").locator("[tabindex='0']").first().focus()
    await page.keyboard.press("Alt+ArrowDown")
    await page.keyboard.press("Alt+ArrowDown")
    await expect(commits.getByTestId("range-review-commit").nth(3)).toHaveAttribute("aria-selected", "true")
    await expect.poll(() => reviewedPaths(page)).toEqual(["auth/token.js"])
    await expect(page.getByTestId("review-position")).toHaveText("Commit 3 / 3 · File 1 / 1")
    // ↑ in the column, to all changes
    await commits.focus()
    await page.keyboard.press("ArrowUp")
    await page.keyboard.press("ArrowUp")
    await page.keyboard.press("ArrowUp")
    await expect(commits.getByTestId("range-review-commit").first()).toHaveAttribute("aria-selected", "true")
    await expect(page.getByTestId("range-review-commit-header")).toHaveCount(0)
    // the commits keep the focus while the diffs of each choice mount beside them
    await expect.poll(() => reviewedPaths(page)).toEqual(["auth/token.js", "ui/login.css", "ui/login.js", "README.md"])
    await expect(commits).toBeFocused()
  })

  test("should filter tree, diffs and navigation to the files of an owner chip", { tag: "@webkit" }, async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stacked_ownership")
    await syncAndWaitForBranches()
    await openReviewOf(page, "login")
    const tree = page.getByRole("tree", { name: "Changed files" })
    const position = page.getByTestId("review-position")
    const owner = (name: string) => page.getByTestId("branch-review-owner").filter({ hasText: name })
    const focusDiffs = () => page.getByTestId("commit-review-code").locator("[tabindex='0']").first().focus()
    await expect(position).toHaveText("All Changes · File 1 / 4")

    // Monorepo owns README.md: its chip filters the tree and diffs, and the header says how many files are hidden
    await owner("Monorepo").click()
    await expect(owner("Monorepo")).toHaveAttribute("aria-pressed", "true")
    await expect.poll(() => reviewedPaths(page)).toEqual(["README.md"])
    await expect(tree.getByRole("treeitem")).toHaveCount(1)
    await expect(tree.getByRole("treeitem", { name: "README.md" })).toBeVisible()
    await expect(fileHeader(page, "auth/token.js")).toHaveCount(0)
    await expect(page.getByTestId("review-files-header")).toContainText("1 of 4")
    await expect(position).toHaveText("All Changes · File 1 / 1 · Monorepo")
    await page.getByRole("button", { name: "Show All Files" }).click()
    await expect(owner("All")).toHaveAttribute("aria-pressed", "true")
    await expect.poll(() => reviewedPaths(page)).toEqual(["auth/token.js", "ui/login.css", "ui/login.js", "README.md"])

    // the one file of Monorepo stays selected under its chip; J, K, N and P do not reach any hidden file
    await owner("Monorepo").click()
    await focusDiffs()
    await page.keyboard.press("j")
    await expect(position).toHaveText("All Changes · File 1 / 1 · Monorepo")
    await page.keyboard.press("k")
    await page.keyboard.press("n")
    await page.keyboard.press("p")
    await expect(position).toHaveText("All Changes · File 1 / 1 · Monorepo")
    await page.getByRole("button", { name: "Show All Files" }).click()
    // every file again, README.md the last of them: a key the page handled before it showed them all did nothing
    await expect(position).toHaveText("All Changes · File 4 / 4")
    await focusDiffs()
    await page.keyboard.press("p")
    await expect(position).toHaveText("All Changes · File 3 / 4")

    // J and K under the chip stay within its one file; with All they reach the other files
    await tree.getByRole("treeitem", { name: "token.js" }).click()
    await expect(position).toHaveText("All Changes · File 1 / 4")
    await owner("Monorepo").click()
    await focusDiffs()
    await page.keyboard.press("j")
    await page.keyboard.press("k")
    await expect(position).toHaveText("All Changes · File 1 / 1 · Monorepo")
    await page.getByRole("button", { name: "Show All Files" }).click()
    await expect(position).toHaveText("All Changes · File 4 / 4")
    await focusDiffs()
    await page.keyboard.press("k")
    await expect(position).toHaveText("All Changes · File 3 / 4")
  })

  test("should step N and P from the selected file once Show All Files shows the files above it, before the diffs showed a change", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    await setupRepo("stacked_ownership")
    await syncAndWaitForBranches()
    await openReviewOf(page, "login")
    const position = page.getByTestId("review-position")
    const owner = (name: string) => page.getByTestId("branch-review-owner").filter({ hasText: name })
    await expect(position).toHaveText("All Changes · File 1 / 4")
    // the one file of Monorepo, README.md, stays selected when All shows the three files above it
    await owner("Monorepo").click()
    await expect(position).toHaveText("All Changes · File 1 / 1 · Monorepo")
    await page.getByRole("button", { name: "Show All Files" }).click()
    await expect(owner("All")).toHaveAttribute("aria-pressed", "true")
    await expect(position).toHaveText("All Changes · File 4 / 4")
    // P from README.md, not from the first file: the change of login.js before it; N from there the one of README.md
    await page.getByTestId("commit-review-code").locator("[tabindex='0']").first().focus()
    await page.keyboard.press("p")
    await expect(position).toHaveText("All Changes · File 3 / 4")
    await page.keyboard.press("n")
    await expect(position).toHaveText("All Changes · File 4 / 4")
  })

  test("should navigate the long card to the next visible file of the chosen owner chip", { tag: "@webkit" }, async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupRepo("stacked_ownership")
    // a long file of Auth Team first in the tree, before the files of the others
    const lines = Array.from({ length: 40 }, (_, index) => `export const step${index + 1} = ${index + 1}\n`).join("")
    await repo.commit("(login) Keep the session", { "auth/session.js": lines }, 1704124800)
    await syncAndWaitForBranches()
    await openReviewOf(page, "login")
    const position = page.getByTestId("review-position")
    const owner = (name: string) => page.getByTestId("branch-review-owner").filter({ hasText: name })
    const session = page.locator("[data-testid=diff-view-file][data-path='auth/session.js']")
    await expect(position).toHaveText("All Changes · File 1 / 5")
    // the next file of all
    await expect(session.getByRole("button", { name: "Next: token.js auth", exact: true })).toBeVisible()

    // Auth Team has the current file and token.js: its chip keeps the next file in the same team
    await owner("Auth Team").click()
    await expect.poll(() => reviewedPaths(page)).toEqual(["auth/session.js", "auth/token.js"])
    await expect(page.getByTestId("review-files-header")).toContainText("2 of 5")
    const next = session.getByRole("button", { name: "Next: token.js auth", exact: true })
    await expect(next).toBeVisible()
    await next.click()
    await expect(position).toHaveText("All Changes · File 2 / 2 · Auth Team")
    await expect(page.getByRole("tree", { name: "Changed files" }).getByRole("treeitem", { name: "token.js" })).toHaveAttribute("aria-selected", "true")
    await expect(page.locator("[data-testid=diff-view-file][data-path='auth/token.js']").getByTestId("review-card-end")).toHaveText("End of the review")
  })

  test("should keep the chip of an owner with no files in the range and show no chips when one owner has them all", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stacked_ownership")
    await syncAndWaitForBranches()
    await openReviewOf(page, "login")
    await page.getByTestId("branch-review-owner").filter({ hasText: "Design" }).click()
    await expect.poll(() => reviewedPaths(page)).toEqual(["ui/login.css"])
    await expect(fileHeader(page, "README.md")).toHaveCount(0)
    await expect(page.getByTestId("review-files-header")).toContainText("1 of 4")
    await expect(page.getByTestId("branch-review-owner-empty")).toHaveCount(0)

    // the parent alone has no file of Design: it stays selected, but no filter removes the one file of the range
    await page.getByTestId("branch-review-segment").first().click()
    await expect.poll(() => ownerChips(page)).toEqual(["All1", "Auth Team1", "Design0"])
    await expect(page.getByTestId("branch-review-owner-empty")).toHaveText("No files of Design in this range")
    await expect.poll(() => reviewedPaths(page)).toEqual(["auth/token.js"])
    await expect(fileHeader(page, "auth/token.js")).toBeVisible()
    await expect(page.getByRole("tree", { name: "Changed files" }).getByRole("treeitem", { name: "token.js" })).toBeVisible()

    // all files: one owner has them all, so no chip would mark less; the header of the files names the owner
    await page.getByTestId("branch-review-owner").filter({ hasText: "All" }).click()
    await expect(page.getByTestId("branch-review-owners")).toHaveCount(0)
    await expect(page.getByTestId("branch-review-files")).toHaveText("Files1Auth Team")
    await expect.poll(() => reviewedPaths(page)).toEqual(["auth/token.js"])
  })

  test("should keep the tree in view under the chips of tens of owners, the others under N More with their search", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // the `generated_range` template: jps-bridge, 3008 files, the 3000 generated BUILD.bazel of Team 0 … Team 29 (a hundred
    // each), the 7 of build/ of Build Tools, the lock file at the root of no owner: 33 chips with All
    await setupRepo("generated_range")
    await syncAndWaitForBranches()
    // the owners of 3008 files take seconds under load (beside a full run, past the 5 s of a look): their answer first
    await runAndWaitForAnswer(page, "get_file_owners", () => openReviewOf(page, "jps-bridge"))
    const tree = page.getByRole("tree", { name: "Changed files" })
    const owner = (name: string) => page.getByTestId("branch-review-owner").filter({ hasText: name })
    const more = page.getByTestId("branch-review-more-owners")

    // the header shows All and the owners of the most files, of as many in the order of their numbers, the others under
    // N More: the tree keeps its place below
    await expect.poll(() => ownerChips(page)).toEqual(["All3008", "Team 0100", "Team 1100", "Team 2100", "Team 3100", "Team 4100", "Team 5100", "Team 6100"])
    await expect(more).toHaveText("25 More")
    await expect(tree.getByRole("treeitem").first()).toBeInViewport()

    // N More finds an owner by its name; the chosen one shows in the header, pressed, and marks its files
    await more.click()
    await page.getByRole("combobox", { name: "Owner", exact: true }).fill("build")
    await expect(page.getByTestId("branch-review-more-owner")).toHaveText(["Build Tools7"])
    await page.getByRole("option", { name: /Build Tools/ }).click()
    await expect(owner("Build Tools")).toHaveAttribute("aria-pressed", "true")
    await expect(more).toHaveText("24 More")
    await expect(page.getByTestId("review-files-header")).toContainText("7 of 3008")
    await expect(tree.getByRole("treeitem", { name: "Converter.kt" })).toBeInViewport()
    await expect(tree.getByRole("treeitem", { name: "BUILD.bazel" })).toHaveCount(0)

    // All again: the chip of Build Tools goes back under N More
    await owner("All").click()
    await expect(owner("Build Tools")).toHaveCount(0)
    await expect(more).toHaveText("25 More")
  })

  test("should open on the owner chip last chosen in a review window of the repository where it marks files", async ({ page, setupRepo, syncAndWaitForBranches, testStore }) => {
    await setupRepo("stacked_ownership")
    await syncAndWaitForBranches()
    const owner = (window: Page, name: string) => window.locator(`[data-testid=branch-review-owner][data-owner='${name}']`)
    const first = await openLinkedSubWindow(page, await openReviewWindow(page, "login"))
    await expect.poll(() => ownerChips(first)).toEqual(["All4", "Auth Team1", "Design1", "Monorepo1", "UI Team1"])
    await expect(owner(first, "All")).toHaveAttribute("aria-pressed", "true")
    await owner(first, "Design").click()
    await expect.poll(() => reviewedPaths(first)).toEqual(["ui/login.css"])
    await expect(fileHeader(first, "README.md")).toHaveCount(0)
    // remembered for the repository by the writer of the settings; the next review window opens with only its files shown
    const second = await reopenOnDesign(page, first, testStore, "login")
    await expect(owner(second, "Design")).toHaveAttribute("aria-pressed", "true")
    await expect.poll(() => reviewedPaths(second)).toEqual(["ui/login.css"])
    await expect(fileHeader(second, "README.md")).toHaveCount(0)
    await expect(fileHeader(second, "ui/login.css")).toBeVisible()
  })

  // the window of changes the remembered chip marks no file of, apart from the windows it opens: one test of the three
  // windows took 30 s under load
  test("should open on All where the owner chip last chosen marks no file", async ({ page, setupRepo, syncAndWaitForBranches, testStore }) => {
    await setupRepo("stacked_ownership")
    await syncAndWaitForBranches()
    const first = await openLinkedSubWindow(page, await openReviewWindow(page, "login"))
    await first.locator("[data-testid=branch-review-owner][data-owner='Design']").click()
    // auth has no file of Design: the window opens on All, which needs no chip here (one owner has every file)
    const second = await reopenOnDesign(page, first, testStore, "auth")
    await expect(second.getByTestId("branch-review-files")).toHaveText("Files1Auth Team")
    await expect(second.getByTestId("branch-review-owners")).toHaveCount(0)
    await expect(fileHeader(second, "auth/token.js")).toBeVisible()
  })

  test("should save the diff view the window chooses through the writer of the backend", async ({ page, setupRepo, syncAndWaitForBranches, testStore }) => {
    await setupRepo("stacked_ownership")
    await syncAndWaitForBranches()
    const reviewPage = await openLinkedSubWindow(page, await openReviewWindow(page, "login"))
    const unified = reviewPage.getByRole("button", { name: "Unified" })
    await expect(unified).toHaveAttribute("aria-pressed", "false")
    await unified.click()
    // the review window sends its change to the writer of the backend (`set_setting`), which keeps what differs from
    // the defaults
    await expect.poll(() => testStore.get("diffView")).toEqual({ mode: "unified" })
    // the writer's answer keeps the choice
    await expect(unified).toHaveAttribute("aria-pressed", "true")
  })

  test("should read the stack again from the window's own session when a sync of the main window moves a tip of it, and keep a branch that left", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRepo("stacked_ownership")
    await syncAndWaitForBranches()
    // the open says what to review; the window reads the heads and the actions from its own session
    const opened = await openReviewWindow(page, "login")
    const window = await openLinkedSubWindow(page, opened)
    const segments = window.getByTestId("branch-review-segment")
    await expect(segments).toHaveText(["auth1", "login2"])
    // the window holds the view of its own subscription to the session: the version the main window holds. Each window
    // hears a patch on its own channel, either one first (a fact the remote answers after the sync): both are read
    // until they agree
    const review = window.getByTestId("review-window")
    const sameVersion = async () => {
      const shown = await review.getAttribute("data-view-version")
      return shown !== null && shown === (await page.getByTestId("sync-button").getAttribute("data-view-version"))
    }
    const expectMainVersion = () => expect.poll(sameVersion, { message: "the review window holds the version of the main window" }).toBe(true)
    await expectMainVersion()
    // each read from here on, with what it was for, in the message of a failure
    const { reads, record, explained } = recordReads(window)

    // a commit of login in a terminal, then Sync of the main window: its patches reach the window on its own channel
    await repo.commit("(login) Add the logout link", { "ui/logout.js": "export function logout() {}\n" }, 1704124800)
    await syncAndWaitForBranches()
    await expectMainVersion()
    // the stack read again once, at the new head of login; the part stays: the reviewed branch on its parent (a failure
    // here, at the head before, said nothing of the read: now it says whether the read came and the window still read
    // the files and diffs of the new review)
    await explained(expect(segments).toHaveText(["auth1", "login3"]))
    await expect.poll(() => reviewedPaths(window)).toContain("ui/logout.js")
    await expect(segments.nth(1)).toHaveAttribute("aria-pressed", "true")
    expect(reads(), record()).toBe(1)
    const push = window.getByTestId("branch-review-actions").getByRole("button", { name: /^Push/ })
    await explained(expect(push).toBeEnabled())

    // login renamed in the main window: the sync of the rename leaves it out of the session's table
    await openContextMenu(page, findBranchRow(page, "login"))
    await clickContextMenuItem(page, "Rename…")
    const input = page.getByTestId("inline-rename-input").locator('input[type="text"]')
    await input.fill("signin")
    await runAndWaitForSync(page, () => input.press("Enter"))
    await expect(findBranchRow(page, "signin")).toBeVisible()
    await expectMainVersion()
    // the review keeps its last view, says why, and is not read again
    await expect(window.getByTestId("branch-review-gone")).toHaveText("login is no longer a branch: it landed or was renamed")
    await expect(window.getByTestId("review-file-header").first()).toBeVisible()
    await expect(segments).toHaveText(["auth1", "login3"])
    // the push of login, which no longer is a branch, stays, disabled
    await explained(expect(push).toBeDisabled())
    expect(reads(), record()).toBe(1)
  })

  test("should build the actions of the title bar of each part from the window's own session, and open the pull request itself", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    await setupLoginWithPullRequest(page, setupRepo, syncAndWaitForBranches)
    const window = await openLinkedSubWindow(page, await openReviewWindow(page, "login"))
    const actions = window.getByTestId("branch-review-actions")
    // login: its pull request (O), its Safe Push, which lands auth with it (S), the push of its stack, without a key
    // (P is the previous change in the review); then its whole menu
    await expect.poll(() => titleBarActions(window)).toEqual(["Open Pull Request #42", "Safe Push · 2", "Push Stack (2 branches)", "More actions for login"])
    await actions.getByRole("button", { name: "Push Stack (2 branches)", exact: true }).hover()
    await expect(openTooltip(window, { name: "Pushes auth and login, parents first" })).toBeVisible()
    await window.mouse.move(0, 0)
    const footer = window.getByTestId("review-window-footer")
    await expect(window.getByTestId("review-position")).toHaveText("All Changes · File 1 / 4")
    await expect(footer).toContainText("JKFiles")
    await expect(footer).toContainText("NPChanges")
    await expect(footer).toContainText("EscClose")

    // O opens the pull request in the window itself, nothing asked of the main window
    await window.locator("[aria-label='Changes of the commit']").focus()
    await window.keyboard.press("o")
    await expect.poll(() => getOpenedUrls(window)).toEqual([LOGIN_PULL_REQUEST.url])
    // the parent alone: its actions, without a pull request; the remote lacks auth, so its first push is a step of its
    // Create and its Safe Push: disabled with why, in its place, "⋯" pushes it alone
    await window.getByTestId("branch-review-segment").first().click()
    await expect.poll(() => titleBarActions(window)).toEqual(["Create Pull Request…", "Safe Push", "Push Branch (1)", "More actions for auth"])
    const firstPush = actions.getByRole("button", { name: /^Push/ })
    await expect(firstPush).toBeDisabled()
    await firstPush.hover()
    await expect(openTooltip(window, { name: 'Safe Push and Create Pull Request… push auth first: "⋯" pushes it alone' })).toBeVisible()
    expect(await windowRuns(window)).toEqual([])
  })

  test("should run the Safe Push and the push of the title bar at the rows of the main window, switched to the repository of the review first", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
    otherRepository,
  }) => {
    expectErrorLog(page, /^Cannot push branch login: elsewhere is no longer among the repositories of the main window$/)
    const repo = await setupLoginWithPullRequest(page, setupRepo, syncAndWaitForBranches, { otherRepository })
    const opened = await openReviewWindow(page, "login")
    const { repositoryPath } = opened.data
    const window = await openLinkedSubWindow(page, opened)
    const actions = window.getByTestId("branch-review-actions")
    const push = actions.getByRole("button", { name: "Push Stack (2 branches)", exact: true })
    await expect(push).toBeEnabled()

    // the main window shows another repository: an action it runs at a row says that it switches back first
    await switchRepository(page, otherRepository)
    await push.hover()
    await expect(openTooltip(window).filter({ hasText: /^Switches the main window to / })).toBeVisible()
    await window.mouse.move(0, 0)
    // the push asks first at the row when it would drop remote commits: the main window runs it there, switched back,
    // the stack in one push
    await runAndWaitForAnswer(page, "execute", () => push.click())
    expect(await remotePushes(repo)).toEqual([["auth", "login"]])
    await expect(findBranchRow(page, "login")).toBeVisible()

    // S: the Safe Push of login lands auth with it, something to say: the popover at login's row of the main window
    await window.locator("[aria-label='Changes of the commit']").focus()
    await window.keyboard.press("s")
    await expect(safePushPopover(page)).toHaveAttribute("data-decision", "confirm")
    await expect(safePushPopover(page).getByTestId("safe-push-lands")).toContainText("Lands login with auth")
    expect(await windowRuns(window)).toEqual([
      { repositoryPath, subject: "login", itemId: "push" },
      { repositoryPath, subject: "login", itemId: "safe-push" },
    ])
    // the main window comes to the front, once per action it ran
    expect(await page.evaluate(() => (window as unknown as { __e2eWindowCalls?: string[] }).__e2eWindowCalls?.filter(it => it === "set_focus"))).toEqual(["set_focus", "set_focus"])

    // a repository the main window can't switch to: refused with the reason, shown in the window
    await emitTauriEvent(page, "review/run", { id: "elsewhere", repositoryPath: "/elsewhere", subject: "login", itemId: "push" } satisfies ReviewRunRequest)
    await expect
      .poll(async () => (await getEmittedEvents<{ id: string; ok: boolean }>(page, "review/reply")).filter(it => it.id === "elsewhere"))
      .toEqual([{ id: "elsewhere", ok: false }])
    await expect(window.getByText("elsewhere is no longer among the repositories of the main window")).toBeVisible()
  })

  test("should run an item of the branch's menu from the window's ⋯, in the main window", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupAuthWithoutPullRequest(page, setupRepo, syncAndWaitForBranches)
    const reviewPage = await openLinkedSubWindow(page, await openReviewWindow(page, "auth"))
    // the whole menu of the row, not only the buttons of the title bar
    await reviewPage.getByTestId("branch-review-actions").getByRole("button", { name: "More actions for auth" }).click()
    await reviewPage.getByRole("menuitem", { name: "Rename…" }).click()
    // the main window runs it: the rename form of the row
    await expect(page.getByTestId("inline-rename-input")).toBeVisible()
    expect(await windowRuns(reviewPage)).toEqual([expect.objectContaining({ subject: "auth", itemId: "rename" })])
  })

  test("should show the Unstack the row runs as running in the window's menu, from the window's own session, and run it once", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setupRepo("stacked_branches")
    await syncAndWaitForBranches()
    const window = await openLinkedSubWindow(page, await openReviewWindow(page, "oauth"))
    await expect(window.getByTestId("review-file-header").first()).toBeVisible()
    const unstacks = await recordRewrites(page, "unstack")
    // the row's menu starts it: it waits in the session for the repository lock another process holds
    await repo.holdRepositoryLock(true)
    await openContextMenu(page, findBranchRow(page, "oauth"))
    await openSubmenu(page, "Stack")
    await clickContextMenuItem(page, "Unstack from login")
    await expect.poll(() => unstacks.length).toBe(1)
    // the window's session runs it: the item of its menu is running, as on the row, so a click there starts nothing
    await window.getByTestId("branch-review-actions").getByRole("button", { name: "More actions for oauth" }).click()
    await expect(window.getByRole("menuitem", { name: "Unstack from login" })).toBeDisabled()
    await window.keyboard.press("Escape")
    await runAndWaitForSync(page, () => repo.holdRepositoryLock(false))
    await expect(page.getByText(/^Unstacked oauth/)).toBeVisible()
    expect(unstacks).toHaveLength(1)
    expect(await windowRuns(window)).toEqual([])
  })

  test("should create the pull request in the window, with the context of its own session", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setupAuthWithoutPullRequest(page, setupRepo, syncAndWaitForBranches)

    const reviewPage = await openLinkedSubWindow(page, await openReviewWindow(page, "auth"))
    const actions = reviewPage.getByTestId("branch-review-actions")
    const windowCalls = () => reviewPage.evaluate(() => (window as unknown as { __e2eWindowCalls?: string[] }).__e2eWindowCalls ?? [])

    // the dialog opens here, with the code owner Patronus suggests; the main window stays where it is
    await actions.getByRole("button", { name: "Create Pull Request…" }).click()
    const dialog = createPullRequestDialog(reviewPage)
    await expect(dialog.getByTestId("create-pull-request-title")).toHaveValue("Add the token")
    await expect(dialog.getByTestId("create-pull-request-reviewers").locator("[data-slot=combobox-chip]")).toHaveText(["pshah"])
    await expectClosed(createPullRequestDialog(page))
    expect(await page.evaluate(() => (window as unknown as { __e2eWindowCalls?: string[] }).__e2eWindowCalls ?? [])).not.toContain("set_focus")

    // the title takes the focus with the caret after its text, a frame after the open ("Focus" in docs/design/e2e-testing.md)
    // S and O are letters of the title while the dialog is open, not the keys of the review
    await expect(dialog.getByTestId("create-pull-request-title")).toBeFocused()
    await reviewPage.keyboard.type(" so")
    await expect(dialog.getByTestId("create-pull-request-title")).toHaveValue("Add the token so")
    expect(await windowRuns(reviewPage)).toEqual([])
    expect(await getOpenedUrls(reviewPage)).toEqual([])

    // Escape closes the dialog, not the window
    await reviewPage.keyboard.press("Escape")
    await expectClosed(dialog)
    expect(await windowCalls()).not.toContain("close")

    // the window creates it (the push, then the pull request: the answer first); the toast is in the window, which
    // opens the pull request
    await actions.getByRole("button", { name: "Create Pull Request…" }).click()
    await runAndWaitForAnswer(reviewPage, "execute", () => dialog.getByTestId("create-pull-request-submit").click())
    await expectClosed(dialog)
    const toast = reviewPage.locator("[data-slot=toast]", { hasText: "Created pull request #77" })
    await expect(toast).toBeVisible()
    expect(await gitHubRequests(repo, "POST", "pulls")).toEqual([expect.objectContaining({ head: "user-name/virtual/auth", title: "Add the token" })])
    expect(await gitHubRequests(repo, "POST", "pulls", 77, "requested_reviewers")).toEqual([{ reviewers: ["pshah"] }])
    await toast.getByRole("button", { name: "Open Pull Request" }).click()
    await expect.poll(() => getOpenedUrls(reviewPage)).toEqual([pullRequest("auth", 77).url])

    expect(await windowRuns(reviewPage)).toEqual([])
  })

  test("should keep the Create pull request dialog of the window while a commit is reviewed, and move to the commit once it closes", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    await setupAuthWithoutPullRequest(page, setupRepo, syncAndWaitForBranches)
    const reviewPage = await openLinkedSubWindow(page, await openReviewWindow(page, "login"))
    await expect(reviewPage.getByTestId("range-review-commit-header")).toHaveCount(0)
    await reviewPage.getByTestId("branch-review-actions").getByRole("button", { name: "Create Pull Request…" }).click()
    const dialog = createPullRequestDialog(reviewPage)
    const title = dialog.getByTestId("create-pull-request-title")
    await expect(title).toBeFocused()
    await reviewPage.keyboard.type(" so")
    const typed = await title.inputValue()
    expect(typed).toMatch(/ so$/)

    // D on a commit of the chain on screen: a move, which waits for the dialog
    await expandBranch(page, findBranchRow(page, "login"))
    await getBranchCommitRow(page, "login", "Add the login form").hover()
    const moved = await pressAndExpectReviewOpened(page, () => page.keyboard.press("d"), 2)
    expect(moved.data).toMatchObject({ branchName: "login", chain: ["auth", "login"], focus: { commitId: expect.stringMatching(/^[0-9a-f]{40}$/) } })
    await reopenLinkedSubWindow(reviewPage, moved)
    await expect(title).toHaveValue(typed)
    await expect(reviewPage.getByTestId("range-review-commit-header")).toHaveCount(0)

    // the review of another chain would start the window over: the window refuses it, the dialog keeps what was typed
    await findBranchRow(page, "auth").click({ button: "right" })
    await reopenLinkedSubWindow(reviewPage, await pressAndExpectReviewOpened(page, () => page.getByRole("menuitem", { name: "Review Changes" }).click(), 3))
    await expect(reviewPage.locator("[data-slot=toast]", { hasText: "Cannot review auth" })).toBeVisible()
    await expect(title).toHaveValue(typed)

    // the dialog closes: the window shows the commit
    await reviewPage.keyboard.press("Escape")
    await expectClosed(dialog)
    await expect(reviewPage.getByTestId("range-review-commit-header")).toContainText("Add the login form")
  })

  test("should push up to a commit of the review from its menu in the main window", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    // the `stacked_ownership` template: login, two commits, stacked on auth
    const repo = await setupRepo("stacked_ownership")
    await syncAndWaitForBranches()
    const window = await openLinkedSubWindow(page, await openReviewWindow(page, "login"))
    const column = window.getByTestId("range-review-commit")
    const older = column.filter({ hasText: "Add the login form" })
    // the actions of the main window came, those of the title bar and of the menus of the commits alike
    await expect(window.getByTestId("branch-review-actions").getByRole("button", { name: /^Push / })).toBeVisible()

    // the right-click of a commit: the menu of its row, without key hints; Push Up to Here pushes in the main window
    await older.click({ button: "right" })
    await expect(window.getByRole("menuitem")).toHaveText([
      "Reword…",
      "Move to…",
      "Move to Unassigned",
      "Push Up to Here",
      "Drop Commit…",
      "Copy Commit Hash",
      "Copy Commit Message",
      "Copy Changed Paths",
    ])
    // the main window pushes: its answer, however long the push takes
    await runAndWaitForAnswer(page, "execute", () => window.getByRole("menuitem", { name: "Push Up to Here" }).click())
    // one push of the stack: login up to the copy of that commit, its newer commit left out
    expect(await remotePushes(repo)).toEqual([["auth", "login"]])
    expect((await repo.getRemoteBranches())[virtualBranch("login")]).toBe(await repo.revision(`${virtualBranch("login")}~1`))
  })

  test("should run the menu of a commit of the review in the main window, its forms at the row, its copies in the window", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("stacked_ownership")
    await syncAndWaitForBranches()
    const window = await openLinkedSubWindow(page, await openReviewWindow(page, "login"))
    const older = window.getByTestId("range-review-commit").filter({ hasText: "Add the login form" })

    // the copies run in the window: the message of the commit as it shows it, in the virtual branch
    await setupClipboardPermissions(page.context())
    await older.click({ button: "right" })
    await window.getByRole("menuitem", { name: "Copy Commit Message" }).click()
    await expect.poll(() => readClipboard(window)).toBe("Add the login form")
    // the menu fades out: its items are there until it is gone, beside those of the next menu
    await expectClosed(window.getByRole("menu"))

    // "⋯" of the heading of the shown commit: Move to… opens the form of the row in the main window, at the commit. The
    // menu opened while the diffs of the commit load stays open as they come and the heading moves into the diffs
    const diffs = await holdCommandCalls(window, "get_file_diffs")
    await older.click()
    await window
      .getByTestId("range-review-commit-header")
      .getByRole("button", { name: /^More actions for / })
      .click()
    await expect(window.getByRole("menuitem", { name: "Move to…" })).toBeVisible()
    await expect.poll(() => diffs.calls.length).toBeGreaterThan(0)
    diffs.release()
    await expect(window.getByTestId("diff-view")).not.toHaveAttribute("aria-busy")
    await expect(window.getByRole("menuitem", { name: "Move to…" })).toBeVisible()
    await window.getByRole("menuitem", { name: "Move to…" }).click()
    await expect(page.getByTestId("inline-branch-target")).toBeVisible()
    await expect(getBranchCommitRow(page, "login", "Add the login form")).toHaveAttribute("data-selected", "true")
    await page.keyboard.press("Escape")
    await expectClosed(window.getByRole("menu"))

    // Drop Commit…: the confirmation below the row in the main window, at the commit
    await older.click({ button: "right" })
    await window.getByRole("menuitem", { name: "Drop Commit…" }).click()
    await expect(page.getByTestId("drop-commits-form").getByRole("button", { name: "Drop Commit" })).toBeFocused()
    await expect(getBranchCommitRow(page, "login", "Add the login form")).toHaveAttribute("data-selected", "true")
    await page.keyboard.press("Escape")
    await expect(page.getByTestId("drop-commits-form")).toHaveCount(0)

    // Reword…: the preview of the commit in the main window, its message in edit
    await older.click({ button: "right" })
    await window.getByRole("menuitem", { name: "Reword…" }).click()
    await expect(getCommitPreview(page).getByRole("textbox", { name: "Commit message" })).toBeVisible()
  })

  test("should start the Safe Push without review the window's dialog offers in the main window", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupAuthWithoutPullRequest(page, setupRepo, syncAndWaitForBranches)

    const reviewPage = await openLinkedSubWindow(page, await openReviewWindow(page, "auth"))
    await reviewPage.getByTestId("branch-review-actions").getByRole("button", { name: "Create Pull Request…" }).click()
    const dialog = createPullRequestDialog(reviewPage)
    await dialog.getByRole("button", { name: "Safe Push Without Review…" }).click()
    await expectClosed(dialog)
    // the popover of the row, in the main window, which comes to the front: without review, its profile to choose
    const popover = safePushPopover(page)
    await expect(popover).toHaveAttribute("data-decision", "choose")
    await expect(popover.getByTestId("safe-push-lands")).toHaveText("Lands auth into master: 1 commit.")
    await expect(popover.getByTestId("safe-push-status")).toHaveText("Choose the profile that skips the code-owner review")
    await expect(popoverStart(page)).toHaveText("Safe Push Without Review")
    await expect.poll(() => page.evaluate(() => (window as unknown as { __e2eWindowCalls?: string[] }).__e2eWindowCalls ?? [])).toContain("set_focus")
  })
})

test.describe("The robot in the title bar", () => {
  // two Safe Pushes of 40 minutes a day ago, of other branches: the usual time of a Safe Push
  const history = ["a", "b"].map(id =>
    robot(`old-${id}`, `old-${id}`, { status: "success", startTime: ROBOTS_NOW - minutes(24 * 60), finishTime: ROBOTS_NOW - minutes(24 * 60 - 40) }),
  )
  const running = robot("JIRA-456", "running-robot", { startTime: ROBOTS_NOW - minutes(18) })

  test(
    "should show the running Safe Push of the branch after its stack bar as its row does, its details with Open in Patronus on hover, a click opening it",
    { tag: "@webkit" },
    async ({ page, setupRepo, syncAndWaitForBranches }) => {
      await setupRepo("issue_links", { patronus: availableRobots(running, ...history) })
      await syncAndWaitForBranches()
      await expect(findBranchRow(page, "JIRA-456").getByTestId("robot-time")).toHaveText("18m · ~22m")
      const window = await openLinkedSubWindow(page, await openReviewWindow(page, "JIRA-456"))
      // in the title bar, after the branch: the ring, the time and the line, as the Status cell of its row
      const status = window.locator("header").getByTestId("review-robot")
      await expect(status.getByTestId("robot-time")).toHaveText("18m · ~22m")
      await expect(status.getByTestId("robot-ring")).toBeVisible()
      await expect(status.getByTestId("robot-progress")).toBeVisible()
      await expect(status.getByTestId("robot-progress")).not.toHaveAttribute("data-failing")
      await expect(status.getByTestId("review-robot-lands-with")).toHaveCount(0)
      const stackEnd = await window.getByTestId("branch-review-stack").evaluate(bar => bar.getBoundingClientRect().right)
      expect(await status.evaluate(it => it.getBoundingClientRect().left)).toBeGreaterThan(stackEnd)

      // its hover is a popover of its details: the robot, Open in Patronus; a click on the button opens it
      const chip = status.getByTestId("patronus-chip")
      await chip.hover()
      const popover = window.getByTestId("patronus-popover")
      await expect(popover.getByTestId("patronus-name")).toHaveText("Safe Push of JIRA-456")
      await popover.getByRole("button", { name: "Open in Patronus" }).click()
      await expect.poll(() => getOpenedUrls(window)).toEqual([robotUrl("running-robot")])
      await window.keyboard.press("Escape")
      await expectClosed(popover)
      // a click on the robot opens it too
      await chip.click()
      await expect.poll(() => getOpenedUrls(window)).toEqual([robotUrl("running-robot"), robotUrl("running-robot")])

      // a narrow window whose stack bar and actions leave no room for the time: the ring and the line stay after the
      // branch, the time only in the name of the robot
      await window.setViewportSize({ width: 480, height: 720 })
      await expect(status.getByTestId("robot-time")).toBeHidden()
      await expect(status.getByTestId("robot-ring")).toBeVisible()
      await expect(status.getByTestId("robot-progress")).toBeVisible()
      await expect(chip).toHaveAccessibleName("Safe Push: Running, 18 minutes, about 22 minutes left")
    },
  )

  test("should show the robot that will fail in the colour of a failure, Failing in place of the time left", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("issue_links", { patronus: availableRobots(running, ...history), patronusDetails: willFail("running-robot") })
    await syncAndWaitForBranches()
    await expect(findBranchRow(page, "JIRA-456").getByTestId("robot-progress")).toHaveAttribute("data-failing", "true")
    const window = await openLinkedSubWindow(page, await openReviewWindow(page, "JIRA-456"))
    const status = window.getByTestId("review-robot")
    await expect(status.getByTestId("robot-time")).toHaveText("18m · Failing")
    await expect(status.getByTestId("robot-ring")).toHaveClass(/text-destructive/)
    await expect(status.getByTestId("robot-progress")).toHaveAttribute("data-failing", "true")
  })

  test("should show the running Safe Push of a branch built on the branch that lands it, and nothing on a branch it doesn't land", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // stacked_branches: login and session are built on auth; the Safe Push of session lands auth with it, not login
    await setupRepo("stacked_branches", { patronus: availableRobots(robot("session", "session-robot", { startTime: ROBOTS_NOW - minutes(18) }), ...history) })
    await syncAndWaitForBranches()
    await expect(findBranchRow(page, "session").getByTestId("robot-time")).toHaveText("18m · ~22m")
    const window = await openLinkedSubWindow(page, await openReviewWindow(page, "login"))
    const segments = window.getByTestId("branch-review-segment")
    await expect(segments).toHaveText(["auth1", "login1"])
    // auth alone: the robot of session, which lands it, said so; its chip stands where it stays from the first, so a
    // pointer that goes there finds it (a width of the bar that animates, slow here, would slide it away)
    await window.addStyleTag({ content: "[data-testid=branch-review-segment] { transition-duration: 1s !important }" })
    await segments.first().click()
    const status = window.getByTestId("review-robot")
    await expect(status.getByTestId("review-robot-lands-with")).toHaveText("lands with session")
    const chip = status.getByTestId("patronus-chip")
    const shownAt = await chip.boundingBox()
    await expect(status.getByTestId("robot-time")).toHaveText("18m · ~22m")
    await chip.hover()
    expect(await chip.boundingBox()).toEqual(shownAt)
    await expect(window.getByTestId("patronus-popover").getByTestId("patronus-name")).toHaveText("Safe Push of session")
    await window.keyboard.press("Escape")
    // login on auth: no robot lands login
    await segments.last().click()
    await expect(segments.last()).toHaveAttribute("aria-pressed", "true")
    await expect(segments.first()).toHaveAttribute("aria-pressed", "false")
    await expect(status).toHaveCount(0)
  })
})
