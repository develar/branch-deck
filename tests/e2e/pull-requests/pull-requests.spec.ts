// @spec openspec/specs/branch/pull-requests/spec.md
import type { Locator, Page } from "@playwright/test"
import { test as baseTest, expect, expectErrorLog } from "../fixtures/test-fixtures"
import { expectNothingToPush, findBranchRow, getLandingNode, getPushButton, pushFromRowMenu, verifyBranchState } from "../helpers/branch-helpers"
import { readClipboard } from "../helpers/clipboard-helpers"
import { expectColumnAligned, expectGap } from "../helpers/column-helpers"
import {
  availablePullRequests,
  createPullRequestDialog,
  type GitHubFixture,
  getOpenedUrls,
  gitHubRequests,
  gitHubWrites,
  pullRequest,
  repoPath,
  requestReviewFromSearch,
  reviewer,
  unavailablePullRequests,
} from "../helpers/pull-request-helpers"
import { expectPushedToast, holdRemotePushes, pushedToast, remotePushes, virtualBranch } from "../helpers/push-helpers"
import {
  EARLIER_COMMIT,
  clickStatusChipAfterHover,
  hoverStatusChip,
  openBranchPreview,
  landingRow,
  openLandingOverview,
  switchBranchPreview,
} from "../helpers/review-status-helpers"
import { expectPopoverAtSlot } from "../helpers/safe-push-helpers"
import { openSubmenu } from "../helpers/selection-helpers"
import { reloadInLook } from "../helpers/settings-helpers"
import { intentAnswer, moveClockUntil, pressSyncHeld, releaseHeldSync, runAndWaitForAnswer } from "../helpers/sync-helpers"
import type { TestRepositoryBuilder } from "../helpers/test-repository"
import { recordCommand, expectClosed, openTooltip } from "../helpers/wait-helpers"

// the `issue_links` template: 7 branches, none pushed
const APPROVED = pullRequest("JIRA-456", 760, {
  title: "Fix the database connection pool",
  reviewDecision: "approved",
  checks: { state: "passing", passed: 4, failed: 0, pending: 0, failedNames: [] },
  reviewers: [reviewer("alice", "approved"), reviewer("platform-team", "requested")],
})
const CHANGES_REQUESTED = pullRequest("ABC-123", 761, {
  reviewDecision: "changesRequested",
  checks: { state: "failing", passed: 9, failed: 1, pending: 2, failedNames: ["tests"] },
  reviewers: [reviewer("bob", "changesRequested")],
})
const DRAFT = pullRequest("feature-docs", 762, { isDraft: true })
const MERGED = pullRequest("feature-db", 763, { state: "merged", reviewDecision: "approved" })
const CLOSED = pullRequest("feature-ui", 764, { state: "closed" })
// shows a commit the local branch no longer is at, and the remote doesn't have (the branch is not pushed)
const OUTDATED = pullRequest("feature-api", 765, { headRefOid: EARLIER_COMMIT })
// the collaborators of the repository, whom a review can be asked from; the next pull request created is #900
const USERS = [
  { login: "user-name", name: "Bobby Me" },
  { login: "bob", name: "Bob Builder" },
  { login: "carol", name: "Carol Danvers" },
]
const ALL: GitHubFixture = { ...availablePullRequests(APPROVED, CHANGES_REQUESTED, DRAFT, MERGED, CLOSED, OUTDATED), users: USERS, nextNumber: 900 }

const test = baseTest.extend<{ repo: TestRepositoryBuilder }>({
  repo: [
    async ({ page, setupRepo, syncAndWaitForBranches }, use) => {
      const repo = await setupRepo("issue_links", { pullRequests: ALL })
      await syncAndWaitForBranches()
      // the unassigned commits card can render after the branches and move the rows away from the pointer
      await expect(page.getByTestId("unassigned-commits-section")).toBeVisible()
      await expect(page.getByTestId("pull-request-chip")).toHaveCount(6)
      await use(repo)
    },
    { auto: true },
  ],
})

/** The text the dialog of feature-auth starts with: its one commit, as the real core writes it */
const AUTH_TITLE = "JIRA-123: Add authentication service"
const AUTH_BODY = "[JIRA-123](https://jira.example.com/browse/JIRA-123)"

/** Pushes feature-auth and opens the "Create pull request" dialog from the push toast */
async function openDialogAfterPush(page: Page): Promise<Locator> {
  await pushFromRowMenu(page, "feature-auth")
  await pushedToast(page, "feature-auth").getByRole("button", { name: "Create Pull Request…" }).click()
  return createPullRequestDialog(page)
}

/** Creates the pull request of feature-auth from the menu of its row, with the text its dialog starts with */
async function createFromRowMenu(page: Page, row: Locator): Promise<void> {
  await row.click({ button: "right" })
  await page.getByRole("menuitem", { name: "Create Pull Request…" }).click()
  const title = createPullRequestDialog(page).getByTestId("create-pull-request-title")
  await expect(title).toHaveValue(AUTH_TITLE)
  await title.press("ControlOrMeta+Enter")
}

/** feature-auth was pushed once, then its pull request created once, with the text its dialog starts with */
async function expectPushedThenCreated(page: Page, repo: TestRepositoryBuilder): Promise<void> {
  await expect(page.locator("[data-slot=toast]", { hasText: "Created pull request #900" })).toBeVisible()
  expect(await remotePushes(repo)).toEqual([["feature-auth"]])
  expect(gitHubWrites(await repo.getGitHubLog())[0]).toEqual([
    "POST",
    repoPath("pulls"),
    { title: AUTH_TITLE, body: AUTH_BODY, head: "user-name/virtual/feature-auth", base: "master" },
  ])
  await expect(page.locator("[data-slot=toast]", { hasText: "Cannot create" })).toHaveCount(0)
}

/** The menu of a branch with an open pull request: Open Pull Request in the place of Create; the menu stays open. */
async function expectOpenInPlaceOfCreate(page: Page, branchName: string, number: number): Promise<void> {
  await findBranchRow(page, branchName).click({ button: "right" })
  await expect(page.getByRole("menuitem", { name: `Open Pull Request #${number}` })).toBeVisible()
  await expect(page.getByRole("menuitem", { name: "Create Pull Request…" })).toHaveCount(0)
}

function getChip(page: Page, branchName: string): Locator {
  return findBranchRow(page, branchName).getByTestId("pull-request-chip")
}

function hoverChip(page: Page, branchName: string): Promise<Locator> {
  return hoverStatusChip(page, getChip(page, branchName), "pull-request-popover")
}

test.describe("Pull request chip", () => {
  test("should show the icon of the pull request before its number in the classic look and the stripe of its tone in the IDE look", async ({ page, testStore }) => {
    const changesRequested = getChip(page, "ABC-123")
    await expect(changesRequested.locator("svg.lucide-git-pull-request")).toBeVisible()
    await expect(changesRequested.locator(".ide-chip-stripe")).toHaveCount(0)

    await reloadInLook(page, testStore, "ide")
    // failing checks: the stripe in the destructive tone, no icon
    await expect(changesRequested.locator(".ide-chip-stripe")).toHaveClass(/\bbg-destructive\b/)
    await expect(changesRequested.locator("svg")).toHaveCount(0)
    await expect(getChip(page, "JIRA-456").locator(".ide-chip-stripe")).toHaveClass(/\bbg-success\b/)
  })

  test("should show each pull request state in the status cell", async ({ page }) => {
    const approved = getChip(page, "JIRA-456")
    await expect(approved).toHaveText("#760")
    await expect(approved).toHaveAccessibleName("Pull request #760: Approved")
    await expect(approved).toHaveAttribute("data-color", "success")

    const changesRequested = getChip(page, "ABC-123")
    await expect(changesRequested).toHaveAttribute("data-color", "error")
    await expect(changesRequested.getByTestId("pull-request-checks-dot")).toBeVisible()

    await expect(getChip(page, "feature-docs")).toHaveAttribute("data-kind", "draft")
    await expect(getChip(page, "feature-db")).toHaveAttribute("data-kind", "merged")
    await expect(getChip(page, "feature-db")).toHaveAttribute("data-color", "info")
    await expect(getChip(page, "feature-ui")).toHaveAttribute("data-kind", "closed")

    const outdated = getChip(page, "feature-api")
    await expect(outdated).toHaveAccessibleName("Pull request #765: Review required")
    await expect(outdated.getByTestId("pull-request-outdated-dot")).toBeVisible()
    // up to date: no warning dot
    await expect(approved.getByTestId("pull-request-outdated-dot")).toHaveCount(0)

    await expect(getChip(page, "feature-auth")).toHaveCount(0)
  })

  test("should show the details on hover and open the pull request on click", async ({ page }) => {
    const popover = await hoverChip(page, "JIRA-456")
    await expect(popover.getByTestId("pull-request-title")).toHaveText("Fix the database connection pool")
    await expect(popover.getByTestId("pull-request-state")).toHaveText("Approved")
    await expect(popover.getByTestId("pull-request-checks")).toHaveText("All 4 passed")
    await expect(popover.getByTestId("pull-request-reviewers")).toHaveText("alice approvedplatform-team review requested")

    await popover.getByRole("button", { name: "Open Pull Request" }).click()
    expect(await getOpenedUrls(page)).toEqual([APPROVED.url])
    // the popover would cover the next rows
    await page.keyboard.press("Escape")
    await expectClosed(popover)

    // the click opens the pull request and leaves the hover open; the row does not toggle
    await clickStatusChipAfterHover(page, getChip(page, "ABC-123"), "pull-request-popover")
    expect(await getOpenedUrls(page)).toEqual([APPROVED.url, CHANGES_REQUESTED.url])
    await verifyBranchState(findBranchRow(page, "ABC-123"), "closed")
  })

  test("should say when the branch changed since the pull request's head", async ({ page }) => {
    const popover = await hoverChip(page, "feature-api")
    await expect(popover.getByTestId("pull-request-outdated")).toHaveText("Shows 01234567; the branch has changed since: push to update the pull request.")
  })

  test("should say only quietly that the pull request shows an earlier build of the same commits", async ({ page, repo, syncAndWaitForBranches }) => {
    // the remote branch is an earlier build of the commits of the branch, which the sync rebuilt since, and the pull
    // request shows it; the app starts again, so its session lists the pull requests anew
    const earlier = await repo.pushInTerminal(virtualBranch("feature-api"), { earlierBuild: true })
    await repo.setPullRequests({ ...ALL, ...availablePullRequests(APPROVED, CHANGES_REQUESTED, DRAFT, MERGED, CLOSED, { ...OUTDATED, headRefOid: earlier }) })
    await repo.closeSessions()
    await page.reload()
    await syncAndWaitForBranches()
    await expectNothingToPush(findBranchRow(page, "feature-api"))
    await expect(getChip(page, "feature-api").getByTestId("pull-request-outdated-dot")).toHaveCount(0)
    const popover = await hoverChip(page, "feature-api")
    await expect(popover.getByTestId("pull-request-rebased")).toHaveText("Shows an earlier build of the same commits.")
    await expect(popover.getByTestId("pull-request-outdated")).toHaveCount(0)
  })

  test("should refresh after a push", async ({ page, repo }) => {
    // GitHub now shows the pushed commit
    await repo.setPullRequests(availablePullRequests(APPROVED, CHANGES_REQUESTED, DRAFT, MERGED, CLOSED, { ...OUTDATED, headRefOid: "" }))
    const calls = await repo.getPullRequestCalls()

    await getPushButton(findBranchRow(page, "feature-api")).click()

    await expect(getChip(page, "feature-api").getByTestId("pull-request-outdated-dot")).toHaveCount(0)
    expect(await repo.getPullRequestCalls()).toBe(calls + 1)
  })

  test("should open the pull request from the branch context menu", async ({ page }) => {
    await findBranchRow(page, "JIRA-456").click({ button: "right" })
    // the number says which one it opens
    await page.getByRole("menuitem", { name: "Open Pull Request #760" }).click()
    expect(await getOpenedUrls(page)).toEqual([APPROVED.url])

    await findBranchRow(page, "feature-auth").click({ button: "right" })
    await expect(page.getByRole("menuitem", { name: "Review Changes" })).toBeVisible()
    await expect(page.getByRole("menuitem", { name: "Open Pull Request" })).toHaveCount(0)
    await openSubmenu(page, "Copy")
    await expect(page.getByRole("menuitem", { name: "Copy Branch Name" })).toBeVisible()
    await expect(page.getByRole("menuitem", { name: "Copy Pull Request Link" })).toHaveCount(0)
  })

  test("should open the pull request with O on the focused row, and copy its link from the branch menu and the popover", async ({ page }) => {
    // the key the menu item shows works on the focused row
    await findBranchRow(page, "JIRA-456").click({ button: "right" })
    await expect(page.getByRole("menuitem", { name: "Open Pull Request #760" }).locator("[data-slot=kbd]")).toHaveText("O")
    await openSubmenu(page, "Copy")
    await page.getByRole("menuitem", { name: "Copy Pull Request Link" }).click()
    expect(await readClipboard(page)).toBe(APPROVED.url)

    await findBranchRow(page, "JIRA-456").focus()
    await page.keyboard.press("o")
    expect(await getOpenedUrls(page)).toEqual([APPROVED.url])
    // a branch without one opens nothing
    await findBranchRow(page, "feature-auth").focus()
    await page.keyboard.press("o")
    expect(await getOpenedUrls(page)).toEqual([APPROVED.url])

    const popover = await hoverChip(page, "ABC-123")
    const copy = popover.getByRole("button", { name: "Copy Pull Request Link" })
    const box = await copy.boundingBox()
    await copy.click()
    const copied = popover.getByRole("button", { name: "Copied" })
    await expect(copied).toBeVisible()
    expect(await readClipboard(page)).toBe(CHANGES_REQUESTED.url)
    // the words that say it copied keep the width of the button, so the popover keeps its size under the pointer that
    // clicked: the next move of the pointer there leaves it open
    expect(await copied.boundingBox()).toEqual(box)
    await page.mouse.move(box!.x + box!.width / 2, box!.y + box!.height / 2 + 1)
    await expect(copied).toBeVisible()
  })

  test("should offer to create the pull request of a branch in the push toast, the branch menu and the preview", async ({ page, repo }) => {
    const texts = await recordCommand(page, "get_new_pull_request")
    const dialog = createPullRequestDialog(page)
    const row = findBranchRow(page, "feature-auth")

    // not on the remote yet: the menu offers it, the dialog pushes the branch on Create, never on its opening
    await row.click({ button: "right" })
    await page.getByRole("menuitem", { name: "Create Pull Request…" }).click()
    await expect(dialog).toBeVisible()
    await page.keyboard.press("Escape")
    await expectClosed(dialog)
    expect(await remotePushes(repo)).toEqual([])

    // the dialog pushes it on Create: the row offers no push of its own, the menu does; the footer of the preview keeps
    // its push in place, disabled with why
    await expect(getPushButton(row)).toHaveCount(0)
    const firstPreview = await openBranchPreview(page, "feature-auth")
    await expect(firstPreview.getByRole("button", { name: "Create Pull Request…" })).toBeVisible()
    const footerPush = firstPreview.getByTestId("push-button")
    await expect(footerPush).toBeDisabled()
    await footerPush.hover()
    await expect(page.getByTestId("push-description")).toContainText('Create Pull Request… pushes feature-auth first: "⋯" pushes it alone')
    await page.mouse.move(0, 0)
    await page.keyboard.press("Escape")
    await expectClosed(firstPreview)
    await pushFromRowMenu(page, "feature-auth")
    const toast = pushedToast(page, "feature-auth")
    await toast.getByRole("button", { name: "Create Pull Request…" }).click()
    await expect(dialog).toBeVisible()
    // the action opened a dialog: its toast closed, never left over the footer of the dialog
    await expectClosed(toast)
    // the baseline `origin/master` is `master` on the remote
    await expect(dialog.getByTestId("create-pull-request-base")).toHaveText("feature-auth → master")
    await expect(dialog.getByTestId("create-pull-request-title")).toHaveValue(AUTH_TITLE)
    await expect(dialog.getByTestId("create-pull-request-body")).toHaveValue(AUTH_BODY)
    expect(texts.at(-1)).toEqual({ repositoryPath: expect.any(String), head: "user-name/virtual/feature-auth", base: "master", stackAncestors: [] })
    await page.keyboard.press("Escape")
    await expectClosed(dialog)

    // the preview offers it where "Open Pull Request" would be, and closes for the dialog; Space would press the
    // focused push button
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur())
    const preview = await openBranchPreview(page, "feature-auth")
    await preview.getByRole("button", { name: "Create Pull Request…" }).click()
    await expectClosed(preview)
    await expect(dialog).toBeVisible()
    await page.keyboard.press("Escape")
    await expectClosed(dialog)

    await row.click({ button: "right" })
    await page.getByRole("menuitem", { name: "Create Pull Request…" }).click()
    await expect(dialog).toBeVisible()
    // nothing went to GitHub's form
    expect(await getOpenedUrls(page)).toEqual([])
  })

  test("should create the pull request with the reviewers it searched and the user as its assignee", async ({ page, repo }) => {
    const searches = await recordCommand(page, "search_github_users")
    const dialog = await openDialogAfterPush(page)
    // the intents the page runs after the push (`execute`): the creation
    const runs = await recordCommand(page, "execute")

    const title = dialog.getByTestId("create-pull-request-title")
    await expect(title).toHaveValue(AUTH_TITLE)
    await title.fill("Add auth & login")

    const search = dialog.getByTestId("create-pull-request-reviewer-search")
    await search.fill("bo")
    // the user is never asked to review the own pull request
    const option = page.getByRole("option", { name: /bob/ })
    await expect(option).toHaveText("bobBob Builder")
    await expect(page.getByRole("option")).toHaveCount(1)
    await option.click()
    await expect(dialog.getByTestId("create-pull-request-reviewers").locator("[data-slot=combobox-chip]")).toHaveText(["bob"])
    expect(searches.at(-1)).toEqual({ repositoryPath: expect.any(String), query: "bo" })
    await expect(dialog.getByTestId("create-pull-request-assign")).toBeChecked()

    await title.press("ControlOrMeta+Enter")
    await expectClosed(dialog)
    expect(runs).toEqual([
      expect.objectContaining({
        // the repository only: Rust resolves the prefix of its branches, the head and the base
        repositoryPath: expect.any(String),
        intent: {
          kind: "createPullRequest",
          subject: { kind: "branch", name: "feature-auth" },
          title: "Add auth & login",
          body: AUTH_BODY,
          reviewers: ["bob"],
          assignSelf: true,
          onGitHub: false,
        },
      }),
    ])
    // GitHub got the pull request, then the user as its assignee, then the reviewer
    expect(gitHubWrites(await repo.getGitHubLog())).toEqual([
      ["POST", repoPath("pulls"), { title: "Add auth & login", body: AUTH_BODY, head: "user-name/virtual/feature-auth", base: "master" }],
      ["POST", repoPath("issues", 900, "assignees"), { assignees: ["user-name"] }],
      ["POST", repoPath("pulls", 900, "requested_reviewers"), { reviewers: ["bob"] }],
    ])
    const toast = page.locator("[data-slot=toast]", { hasText: "Created pull request #900" })
    await expect(toast.locator("[data-slot=toast-description]")).toHaveText("feature-auth → master · review requested from bob · assigned to you")
    // the row has it at once, before GitHub's search lists it
    await expect(getChip(page, "feature-auth")).toBeVisible()
    await toast.getByRole("button", { name: "Open Pull Request" }).click()
    expect(await getOpenedUrls(page)).toEqual([pullRequest("feature-auth", 900).url])
  })

  test("should create the pull request asked for while the push of its branch sends, on what that push left", async ({ page, repo }) => {
    const held = await holdRemotePushes(repo)
    const row = findBranchRow(page, "feature-auth")
    await row.focus()
    await page.keyboard.press("p")
    await held.arrived()

    // Create while the push sends: the session admits the creation behind the push of the branch (its node waits for
    // GitHub from then on)
    await createFromRowMenu(page, row)
    await expect(getLandingNode(row)).toHaveAttribute("data-kind", "waiting")
    // decided again on what the push left: one push, then the pull request, its answer before what it did
    const created = intentAnswer(page, "createPullRequest")
    await held.release()
    await created
    await expectPushedThenCreated(page, repo)
  })

  test("should create the pull request asked for during a held sync once that sync ended, its push first, the sync ending once", async ({ page, repo }) => {
    const executions = await recordCommand(page, "execute")
    const syncs = await pressSyncHeld(page, repo)
    // Create during the sync: the dialog opens and the creation goes to the session at once, never refused
    await createFromRowMenu(page, findBranchRow(page, "feature-auth"))
    await expect.poll(() => executions.length).toBe(1)
    // its push waits for the table of the sync: nothing pushed, nothing created yet
    expect(await remotePushes(repo)).toEqual([])
    expect(gitHubWrites(await repo.getGitHubLog())).toEqual([])

    // the push and the creation run once the sync ended: the answer of the creation, then what it did
    const created = intentAnswer(page, "createPullRequest")
    await releaseHeldSync(page, repo, syncs)
    await created
    await expectPushedThenCreated(page, repo)
    expect(executions).toHaveLength(1)
  })

  test("should say whom GitHub refused, and keep the dialog when GitHub creates nothing", async ({ page, repo }) => {
    expectErrorLog(page, /^Cannot create pull request: GitHub doesn't have user-name\/virtual\/feature-auth yet/)
    // a branch GitHub doesn't have yet, and a reviewer who is no collaborator
    await repo.setPullRequests({ ...ALL, missingBranches: ["user-name/virtual/feature-auth"], users: [...USERS, { login: "stranger", name: null }] })
    const dialog = await openDialogAfterPush(page)
    const title = dialog.getByTestId("create-pull-request-title")
    // the text of the branch comes after the dialog opens: a fill before it races with it (its text stayed in front)
    await expect(title).toHaveValue(AUTH_TITLE)
    await title.fill("Add auth & login")
    await dialog.getByTestId("create-pull-request-reviewer-search").fill("stranger")
    await page.getByRole("option", { name: /stranger/ }).click()

    // nothing was created, the text stays for another try
    await dialog.getByTestId("create-pull-request-submit").click()
    const failed = page.locator("[data-slot=toast]", { hasText: "Cannot create pull request" })
    await expect(failed).toContainText("GitHub doesn't have user-name/virtual/feature-auth yet: a mirror copies a pushed branch a moment later; try again")
    await expect(dialog).toBeVisible()
    await expect(title).toHaveValue("Add auth & login")

    // the mirror copied the branch; the stranger lost the access the search saw
    await repo.setPullRequests(ALL)
    await dialog.getByTestId("create-pull-request-submit").click()
    await expectClosed(dialog)
    const toast = page.locator("[data-slot=toast]", { hasText: "Created pull request #900" })
    await expect(toast.locator("[data-slot=toast-icon] .lucide-triangle-alert")).toBeVisible()
    await expect(toast.locator("[data-slot=toast-description]")).toHaveText(
      "feature-auth → master · assigned to you · cannot request review from stranger: Reviews may only be requested from collaborators. One or more of the users or teams you specified is not a collaborator of the acme/monorepo repository.",
    )
  })

  test("should say why it can't create, and offer only Open Pull Request once the branch has one", async ({ page, repo }) => {
    const dialog = await openDialogAfterPush(page)
    const title = dialog.getByTestId("create-pull-request-title")
    await expect(title).toHaveValue(AUTH_TITLE)

    // a disabled Create says why on hover
    await title.fill("")
    const submit = dialog.getByTestId("create-pull-request-submit")
    await expect(submit).toBeDisabled()
    await submit.hover()
    await expect(openTooltip(page)).toHaveText("Enter a title")
    await title.fill("Add auth")
    await expect(submit).toBeEnabled()

    // a refresh on focus finds the pull request someone made meanwhile: the session lists them on a focus two minutes on
    await repo.setPullRequests(availablePullRequests(APPROVED, CHANGES_REQUESTED, DRAFT, MERGED, CLOSED, OUTDATED, pullRequest("feature-auth", 905)))
    await moveClockUntil(repo, 121_000, () => dialog.getByTestId("create-pull-request-exists").isVisible(), { focus: page })
    await expect(dialog.getByTestId("create-pull-request-exists")).toContainText("feature-auth already has pull request #905.")
    await expect(submit).toBeDisabled()
    // GitHub's form would open nothing: disabled with the reason, the alert opens the pull request
    const onGitHub = dialog.getByTestId("create-pull-request-on-github")
    await expect(onGitHub).toBeDisabled()
    // the tooltip of Create, under the pointer since, closes first: both say the same
    await page.mouse.move(0, 0)
    await expectClosed(openTooltip(page))
    await onGitHub.hover()
    await expect(openTooltip(page)).toHaveText("feature-auth already has pull request #905")
    await dialog.getByTestId("create-pull-request-exists").getByRole("button", { name: "Open Pull Request" }).click()
    expect(await getOpenedUrls(page)).toEqual([pullRequest("feature-auth", 905).url])
  })

  test("should refuse a new pull request beside a merged one that landed the branch, offer one beside a merged one that did not land it, and refuse one beside an open one, alike in the menu, the dialog and the backend", async ({
    page,
    repo,
  }) => {
    const prepare = async (name: string) =>
      (await repo.invoke("prepare", {
        repositoryPath: repo.path,
        intent: { kind: "createPullRequest", subject: { kind: "branch", name }, title: "Again", body: "", assignSelf: false, reviewers: [], onGitHub: false },
      })) as { fingerprint: string; blockers: unknown[]; intent: unknown }

    // #763 of feature-db merged at its tip landed it (its next step says so): the menu offers Open Pull Request #763 in
    // the place of Create, and the plan of a creation is refused by it
    await expectOpenInPlaceOfCreate(page, "feature-db", 763)
    await page.keyboard.press("Escape")
    await expectClosed(page.getByRole("menu"))
    expect((await prepare("feature-db")).blockers).toEqual([{ code: "pullRequestMerged", number: 763 }])

    // #763 of feature-db merged a commit the branch is no longer at, so none of feature-db is in master (its next step
    // says nothing landed it): the menu offers Create Pull Request… beside Open Pull Request #763, the dialog says nothing
    // against it, the plan has no blocker
    const elsewhere = pullRequest("feature-db", 763, { state: "merged", reviewDecision: "approved", headRefOid: EARLIER_COMMIT })
    await repo.setPullRequests({ ...ALL, ...availablePullRequests(APPROVED, CHANGES_REQUESTED, DRAFT, elsewhere, CLOSED, OUTDATED) })
    await moveClockUntil(repo, 121_000, async () => (await prepare("feature-db")).blockers.length === 0, { focus: page })
    await findBranchRow(page, "feature-db").click({ button: "right" })
    await expect(page.getByRole("menuitem", { name: "Open Pull Request #763" })).toBeVisible()
    await page.getByRole("menuitem", { name: "Create Pull Request…" }).click()
    const dialog = createPullRequestDialog(page)
    await expect(dialog.getByTestId("create-pull-request-title")).toBeVisible()
    await expect(dialog.getByTestId("create-pull-request-exists")).toHaveCount(0)
    await page.keyboard.press("Escape")
    await expectClosed(dialog)
    expect((await prepare("feature-db")).blockers).toEqual([])

    // #760 of JIRA-456 is open: the menu offers Open Pull Request #760 in the place of Create, and the backend refuses a
    // creation asked anyway (a window of a state before, another client) before a push and before GitHub would (422)
    await expectOpenInPlaceOfCreate(page, "JIRA-456", 760)
    await page.keyboard.press("Escape")
    await expectClosed(page.getByRole("menu"))
    const plan = await prepare("JIRA-456")
    expect(plan.blockers).toEqual([{ code: "pullRequestOpen", number: 760 }])
    expect(await repo.invoke("execute", { repositoryPath: repo.path, intent: plan.intent, fingerprint: plan.fingerprint, accepted: [] })).toEqual({
      status: "error",
      error: expect.objectContaining({ code: "plan_changed", message: "Nothing was pushed or created: JIRA-456 has the open pull request #760: Open Pull Request shows it" }),
    })
    expect(await gitHubRequests(repo, "POST", "pulls")).toEqual([])
    expect(await remotePushes(repo)).toEqual([])
  })

  test("should open the pull request of a pushed branch from the push toast", async ({ page }) => {
    await getPushButton(findBranchRow(page, "JIRA-456")).click()
    const toast = pushedToast(page, "JIRA-456")
    await toast.getByRole("button", { name: "Open Pull Request" }).click()
    expect(await getOpenedUrls(page)).toEqual([APPROVED.url])

    // it has one: nothing to create
    await expectOpenInPlaceOfCreate(page, "JIRA-456", 760)
  })

  test("should show the pull request in the branch preview and open it with O", async ({ page }) => {
    const preview = await openBranchPreview(page, "ABC-123")

    const section = preview.getByTestId("branch-preview-pull-request")
    await expect(section.getByTestId("pull-request-state")).toHaveText("Changes requested")
    await expect(section.getByTestId("pull-request-checks")).toHaveText("1 failing (tests), 2 running, 9 passed")
    await expect(section.getByTestId("pull-request-reviewers")).toHaveText("bob requested changes")
    await expect(preview.getByTestId("pull-request-chip")).toHaveText("#761")

    await page.keyboard.press("o")
    expect(await getOpenedUrls(page)).toEqual([CHANGES_REQUESTED.url])
    // the button of the footer, the item of the menu
    await preview.getByRole("button", { name: "Open Pull Request #761" }).click()
    expect(await getOpenedUrls(page)).toEqual([CHANGES_REQUESTED.url, CHANGES_REQUESTED.url])
    // the keys of the preview from its body again: Space would press the focused button
    await preview.getByTestId("branch-preview-body").focus()

    // a branch without a pull request has no section
    await switchBranchPreview(page, preview, "feature-auth")
    await expect(preview.getByTestId("branch-preview-pull-request")).toHaveCount(0)
    await expect(preview.getByRole("button", { name: "Open Pull Request" })).toHaveCount(0)
  })
})

test.describe("Request Review without Patronus", () => {
  test("should ask for a review from the branch menu, the row's ⋯ and the preview, the popover at the row", async ({ page, repo }) => {
    const row = findBranchRow(page, "ABC-123")
    const popover = page.getByTestId("request-review-popover")
    // no next step where Patronus doesn't answer; the anchor of the popover takes no room: "⋯" follows the push at its
    // gutter, where the "⋯" of a row without a pull request stands (its first push is a step of Create)
    await expect(row.getByTestId("request-review-anchor")).toHaveCount(1)
    await expect(page.getByTestId("next-step-slot")).toHaveCount(0)
    await expectGap(getPushButton(row), row.getByTestId("branch-review-button"), 8)
    await expectColumnAligned(page.getByTestId("branch-row").getByRole("button", { name: /^More actions for / }))

    // the right-click: the popover at the row; no code owner without Patronus, the search finds whom to ask
    await row.click({ button: "right" })
    await page.getByRole("menuitem", { name: "Request Review…" }).click()
    // the click closed the menu: its items stay in the page until its exit ended, beside those of the next menu
    await expectClosed(page.getByRole("menu"))
    await expect(popover).toContainText("Request a review on #761")
    await expect(popover.getByTestId("request-review-candidates")).toHaveCount(0)
    await expectPopoverAtSlot(popover, row)
    await page.keyboard.press("Escape")
    await expectClosed(popover)

    // the row's "⋯": the same popover, which asks GitHub, the branch pushed first so the reviewer sees its commits
    await row.getByRole("button", { name: "More actions for ABC-123" }).click()
    await page.getByRole("menuitem", { name: "Request Review…" }).click()
    await expectPopoverAtSlot(popover, row)
    await requestReviewFromSearch(page, popover, "ca", /carol/)
    await expect(page.locator("[data-slot=toast]", { hasText: "Requested a review from Carol Danvers on #761" })).toBeVisible()
    expect(await gitHubRequests(repo, "POST", "pulls", 761, "requested_reviewers")).toEqual([{ reviewers: ["carol"] }])
    expect(await remotePushes(repo)).toEqual([["ABC-123"]])
    await expectClosed(popover)

    // the preview's "⋯": the preview closes, the popover opens at the row
    const preview = await openBranchPreview(page, "ABC-123")
    await preview.getByRole("button", { name: "More actions for ABC-123" }).click()
    await page.getByRole("menuitem", { name: "Request Review…" }).click()
    await expectClosed(preview)
    await expect(popover).toContainText("Request a review on #761")
    await expectPopoverAtSlot(popover, row)
  })
})

test.describe("Pull requests in the landing overview", () => {
  test("should show the pull request chips of the rows, and a pull request that waits for its author as a fix", async ({ page }) => {
    // off Patronus: a branch lands through its pull request, whose changes requested and failing checks are the author's
    await expect(page.getByTestId("landing-indicator")).toHaveAttribute("data-urgent", "needsFix")
    const popover = await openLandingOverview(page)
    const row = landingRow(popover, "ABC-123")
    await expect(row).toHaveAttribute("data-kind", "needsFix")
    await expect(row.getByTestId("landing-row-reason")).toHaveText("bob requested changes on #761")
    await expect(row.getByTestId("pull-request-chip")).toHaveText("#761")
    await expect(landingRow(popover, "feature-auth").getByTestId("pull-request-chip")).toHaveCount(0)
    await expect(popover.getByTestId("pull-request-status-line")).toContainText("Pull requests checked just now")
  })

  test("should refresh from the overview", async ({ page, repo }) => {
    const calls = await repo.getPullRequestCalls()
    const popover = await openLandingOverview(page)
    await popover.getByTestId("pull-request-refresh").click()
    await expect.poll(() => repo.getPullRequestCalls()).toBe(calls + 1)
    await expect(popover.getByTestId("pull-request-refresh")).toBeEnabled()
  })
})

baseTest.describe("Pull requests without GitHub", () => {
  baseTest("should hint quietly when GitHub rejects the token", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("issue_links", { pullRequests: unavailablePullRequests({ status: "notAuthenticated", source: "branchDeck" }) })
    await syncAndWaitForBranches()
    const popover = await openLandingOverview(page)
    await expect(popover.getByTestId("pull-request-status-line")).toContainText("GitHub rejected the token from the Branch Deck sign-in")
    await expect(page.getByTestId("pull-request-chip")).toHaveCount(0)
    // never a toast
    await expect(page.locator("[data-slot=toast]")).toHaveCount(0)
  })

  baseTest("should say nothing for a repository that is not on GitHub", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("issue_links")
    await syncAndWaitForBranches()
    const popover = await openLandingOverview(page)
    await expect(popover.getByTestId("pull-request-status-line")).toHaveCount(0)
  })

  baseTest("should keep a pushed branch on the way to master while its pull request waits for its author", async ({ page, setupRepo, syncAndWaitForBranches }) => {
    await setupRepo("simple", { pullRequests: availablePullRequests(pullRequest("test-branch", 800, { reviewDecision: "changesRequested" })) })
    await syncAndWaitForBranches()
    await runAndWaitForAnswer(page, "execute", () => getPushButton(findBranchRow(page, "test-branch")).click())
    await expectPushedToast(page, "test-branch")

    // pushed is not landed: the changes requested are the move
    const indicator = page.getByTestId("landing-indicator")
    await expect(indicator).toHaveAccessibleName("On the way to master: 1 move is yours")
    const popover = await openLandingOverview(page)
    await expect(landingRow(popover, "test-branch").getByTestId("landing-row-reason")).toHaveText("Changes requested on #800")
    await expect(landingRow(popover, "test-branch").getByTestId("pull-request-chip")).toHaveText("#800")
  })
})
