// @spec openspec/specs/branch/patronus/spec.md
// @spec openspec/specs/repository/landing-overview/spec.md
import type { Page } from "@playwright/test"
import type { PatronusReviewRequirement, PullRequest } from "../../../src/lib/bindings"
import { test, expect } from "../fixtures/test-fixtures"
import { findBranchRow, getRowWait } from "../helpers/branch-helpers"
import { NOT_EVALUATED, availableRobots, robot } from "../helpers/patronus-helpers"
import { availablePullRequests, gitHubRequests, pullRequest, reviewer } from "../helpers/pull-request-helpers"
import { landingRow, openLandingOverview } from "../helpers/review-status-helpers"
import { slotSafePush } from "../helpers/safe-push-helpers"
import { openSubmenu } from "../helpers/selection-helpers"
import { moveClockUntil, pushedRemote } from "../helpers/sync-helpers"
import type { TestRepositoryBuilder } from "../helpers/test-repository"
import { waitForStepFacts } from "../helpers/wait-helpers"

const BRANCH = "JIRA-456"

/** The mark Safe Push When Approved of a body, with its scope */
function markOf(body: unknown): string | null {
  const match = /<!-- branch-deck: safe-push when approved; scope=(\w+) -->/.exec(typeof body === "string" ? body : "")
  return match?.[1] ?? null
}

/**
 * issue_links mirrored to `acme/monorepo`, JIRA-456 pushed (but `unpushed`: the remote lacks it), these pull requests; Patronus doesn't evaluate the pull
 * request (`NOT_EVALUATED`: IJPL Code Platform must approve), nor of the branches `also`; the groups whose approval starts a Safe Push by itself are
 * `groups` (`branchdeck.autoSafePushGroups`)
 */
async function setup(
  page: Page,
  setupRepo: (template: string, options: object) => Promise<TestRepositoryBuilder>,
  syncAndWaitForBranches: () => Promise<unknown>,
  {
    groups,
    pullRequests = [],
    answer = NOT_EVALUATED,
    unpushed = false,
    also = [],
  }: { groups?: string; pullRequests?: PullRequest[]; answer?: PatronusReviewRequirement; unpushed?: boolean; also?: string[] },
): Promise<TestRepositoryBuilder> {
  const repo = await setupRepo("issue_links", {
    patronus: { ...availableRobots(), githubRepository: "acme/monorepo" },
    pullRequests: { ...availablePullRequests(...pullRequests), nextNumber: 1079 },
    ...(!unpushed && { syncOverrides: pushedRemote(BRANCH) }),
    ...(groups !== undefined && { landing: { setting: null, autoSafePushGroups: groups } }),
  })
  await repo.setReviewAnswers({ answers: Object.fromEntries([BRANCH, ...also].map(name => [name, answer])) })
  await syncAndWaitForBranches()
  for (const name of [BRANCH, ...also]) {
    await waitForStepFacts(findBranchRow(page, name).getByTestId("next-step-slot"))
  }
  return repo
}

test.describe("Safe Push When Approved", () => {
  test("should open the pull request marked for the group the user named, wait for a new approval, and start from its comment", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, { groups: "IJPL Code Platform", unpushed: true })
    const row = findBranchRow(page, BRANCH)
    // row 7″: the Safe Push itself, which says it opens the pull request and starts once the group approves
    await expect(slotSafePush(page, BRANCH)).toBeEnabled()
    await slotSafePush(page, BRANCH).click()
    // the pull request opened with the mark, and nothing started yet
    await expect(page.locator("[data-slot=toast]", { hasText: "Safe Push When Approved" })).toBeVisible()
    expect((await gitHubRequests(repo, "POST", "pulls")).map(it => markOf((it as { body?: unknown }).body))).toEqual(["own"])
    expect(await gitHubRequests(repo, "POST", "issues", 1079, "comments")).toEqual([])
    // row 10″: the wait for a new approval of its head
    await expect(getRowWait(row)).toHaveText("Starts once IJPL Code Platform approves")

    // the review bot of the group approves the head: the app starts the Safe Push from the comment of the pull request
    const approved = pullRequest(BRANCH, 1079, { reviewers: [reviewer("ikorennoy", "approved")], armed: "own", approvedAt: 1704189700 })
    await repo.setPullRequests(availablePullRequests(approved))
    // the pull requests of a marked one are listed every minute, no focus needed: its new approval starts the Safe Push
    // by itself
    await moveClockUntil(repo, 60_000, async () => (await gitHubRequests(repo, "POST", "issues", 1079, "comments")).length > 0)
    expect(await gitHubRequests(repo, "POST", "issues", 1079, "comments")).toEqual([{ body: "/patronus merge --keep-source-branch" }])
    // Patronus lists the robot of the comment: the toast says who started it
    const started = robot(BRANCH, "pr-robot", { sourceRevision: null, startTime: Math.floor(Date.now() / 1000), pullRequest: { number: 1079, url: approved.url } })
    await repo.setPatronus({ ...availableRobots(started), githubRepository: "acme/monorepo" })
    const toast = page.locator("[data-slot=toast]", { hasText: `Safe Push of ${BRANCH} started by the approval of ikorennoy` })
    await moveClockUntil(repo, 15_000, () => toast.isVisible())
    await expect(toast.getByRole("button", { name: "Open Pull Request #1079" })).toBeVisible()
  })

  test("should mark the pull request of every unit of Your move whose step is Safe Push When Approved by Safe Push All of the overview, told in one toast", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, { groups: "IJPL Code Platform", unpushed: true, also: ["feature-auth"] })
    await expect(slotSafePush(page, "feature-auth")).toBeEnabled()
    const overview = await openLandingOverview(page)
    await expect(landingRow(overview, BRANCH)).toBeVisible()
    await overview.getByTestId("landing-your-move").getByRole("button", { name: "Safe Push All (2)" }).click()
    // each Safe Push opened its pull request with the mark, and nothing started: one toast names them
    const toast = page.locator("[data-slot=toast]", { hasText: "Safe Push When Approved of 2 pull requests" })
    await expect(toast).toBeVisible()
    await expect(toast).toContainText("feature-auth")
    await expect(toast).toContainText(BRANCH)
    await expect(page.locator("[data-slot=toast]", { hasText: "Safe Push When Approved" })).toHaveCount(1)
    expect((await gitHubRequests(repo, "POST", "pulls")).map(it => markOf((it as { body?: unknown }).body))).toEqual(["own", "own"])
    expect(await gitHubRequests(repo, "POST", "issues", 1079, "comments")).toEqual([])
    for (const name of [BRANCH, "feature-auth"]) {
      await expect(getRowWait(findBranchRow(page, name))).toHaveText("Starts once IJPL Code Platform approves")
    }
  })

  test("should leave another team's approval to the user, and arm it from Patronus › Safe Push When Approved", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, { groups: "Air Plugin" })
    const row = findBranchRow(page, BRANCH)
    // row 7: the pull request to create, the Safe Push disabled
    await expect(row.getByTestId("next-step-slot")).toHaveAttribute("data-step", "createPullRequest")
    await row.click({ button: "right" })
    await openSubmenu(page, "Patronus")
    await page.getByRole("menuitem", { name: "Safe Push When Approved" }).click()
    await expect(page.locator("[data-slot=toast]", { hasText: "Safe Push When Approved" })).toBeVisible()
    expect((await gitHubRequests(repo, "POST", "pulls")).map(it => markOf((it as { body?: unknown }).body))).toEqual(["any"])
    await expect(getRowWait(row)).toHaveText("Starts once IJPL Code Platform approves")
  })

  test("should cancel Safe Push When Approved from the menu: the row waits for no approval any more", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    const marked = pullRequest(BRANCH, 1078, { armed: "own" })
    await setup(page, setupRepo, syncAndWaitForBranches, { groups: "IJPL Code Platform", pullRequests: [marked] })
    const row = findBranchRow(page, BRANCH)
    await expect(getRowWait(row)).toHaveText("Starts once IJPL Code Platform approves")
    await row.click({ button: "right" })
    await page.getByRole("menuitem", { name: "Cancel Safe Push When Approved" }).click()
    await expect(page.locator("[data-slot=toast]", { hasText: "Canceled Safe Push When Approved of #1078" })).toBeVisible()
    // the wait is gone: the Safe Push of row 7″ marks it again
    await expect(slotSafePush(page, BRANCH)).toBeEnabled()
  })

  test("should turn the wait into Request Review… once the review bot asks for a person, and tell it in a toast with its verdict", async ({
    page,
    setupRepo,
    syncAndWaitForBranches,
  }) => {
    // the bot reviewed the pull request before, so the listing knows it as a review bot
    const bot = reviewer("intellij-air-bot[bot]", "commented")
    const marked = pullRequest(BRANCH, 1078, { armed: "own", reviewers: [bot] })
    const repo = await setup(page, setupRepo, syncAndWaitForBranches, { groups: "IJPL Code Platform", pullRequests: [marked] })
    const row = findBranchRow(page, BRANCH)
    await expect(getRowWait(row)).toHaveText("Starts once IJPL Code Platform approves")
    // the bot answers: a person must read it
    const verdict = { login: "intellij-air-bot[bot]", url: "https://github.com/acme/monorepo/pull/1078#issuecomment-1", at: 1704189700 }
    await repo.setPullRequests(availablePullRequests({ ...marked, botVerdict: verdict }))
    const toast = page.locator("[data-slot=toast]", { hasText: "intellij-air-bot[bot] asks for a person to read #1078" })
    await moveClockUntil(repo, 300_000, () => toast.isVisible(), { focus: page })
    await expect(toast.getByRole("button", { name: "Open Verdict" })).toBeVisible()
    // row 9″: Request Review…, the user's move; the mark stays
    await expect(row.getByTestId("next-step-slot")).toHaveAttribute("data-step", "requestReview")
    await expect(row.getByTestId("next-step-slot").getByRole("button", { name: "Request Review…" })).toBeVisible()
  })
})
