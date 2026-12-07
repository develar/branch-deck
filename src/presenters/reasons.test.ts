import { describe, expect, it } from "vite-plus/test"
import type { Landed, Reason } from "@/lib/bindings"
import { testRobot } from "@/lib/test-robot"
import { describeKeptRobot, formatLanded, formatLandedWhole, formatPushHoldReason, formatReason, formatStackHold, startCheck } from "@/presenters/reasons"

/** Every code Rust gives, with an example (`reason_catalog_test.rs` writes it) */
const CATALOG = Object.values(import.meta.glob<Reason[]>("/crates/domain-policy/reasons.json", { eager: true, import: "default" }))[0]!

describe("formatReason", () => {
  it("words every reason of the catalog Rust writes as the page says it", () => {
    expect(CATALOG.map(reason => formatReason(reason))).toEqual([
      "Blocked by auth: fix it first, then sync",
      "Blocked: fix the parent branch first",
      "A Dry Run of the last commit is running",
      "A Safe Push of the last commit is still canceling",
      "A Safe Push of oauth is running: it lands 2 commits of auth with it",
      "A Safe Push of the whole air stack is running: it lands auth with it",
      "A Safe Push of auth is running: wait until it merges",
      "Landed in master with oauth",
      "Merged by Patronus",
      "A Safe Push of session is running: it lands 1 commit of login with it",
      "A Safe Push of auth is running: wait until it merges, or restart it on the current branch",
      "The auth stack has no stack branch: only a stack that forks builds one",
      "The stack branch conflicts at 01234567 in a.kt: the stack lands in pieces",
      "Blocked by login: fix it first, then sync",
      "Holds parked login: land the stack in pieces",
      "Landed in master with deploy and the whole auth stack",
      "A Safe Push of the whole auth stack is running: wait until it merges, or restart it on the current stack",
      "auth can't be pushed: it failed to sync",
      "The remote branch of auth has 2 commits that auth lacks: push it from its row, which shows them",
      "auth was rewritten since its push: it pushes whole",
      "Built on parked auth: Unpark auth to push",
      "Parked: Unpark it to push",
      "Patronus does not push into master",
      "auth has commits the remote lacks: the review request pushes them first",
      "Patronus names no code owner with a GitHub login of Code Insight: choose the reviewers",
      "#7 is a draft: Patronus merges it once it is ready for review",
      "Fast Checks doesn't skip the code-owner review, and a start with it goes through the API, where the approvals of #7 don't count",
      "Pull request #7 is open: Open Pull Request shows it",
      "The code owners of Editor Release Team must approve it before it lands: ask for the review in a pull request",
      "A review after landing opens with a Safe Push of Patronus: the repository lands without one",
      "The Safe Push lands auth and login: a review after landing reviews one branch",
      "alice has not approved the review after landing #12",
      "Its review after landing #12 is open: a fix lands by Safe Push and goes into it",
      "Nothing tells the commit that landed auth: its robot and its pull request are not listed",
      "Approvals in #7 don't count: its base is release/253",
      "Patronus checks the approvals when the robot starts and fails without them",
      "The push dismisses the approvals of #7: push first, then ask for the review again",
      "“Use parseFlow” of flow uses parseFlow (flow/Flow.kt:3), which “Add parseFlow” of util adds: git merges it, but the build of flow fails. Stack flow on util to land it too.",
      "“Remove the env” of fake-agent removes CONTROL_URL_ENV, which acp/Host.kt:7 still uses, and “Read the url” of acp changes that use: the build of fake-agent fails. The Safe Push of acp lands both.",
      "01234567 conflicts in a.kt with the newest target: Patronus would fail the robot at once",
      "Landed in origin/master",
      "Pull request #7 is merged",
      "origin is neither on Space nor on GitHub: no Patronus robot lands it",
      "You have no write access to develar/branch-deck: someone who has lands it into master",
      "master takes changes only through a pull request",
      "master takes changes only through the merge queue",
      "master takes updates only from the users its rules let bypass them",
      "master takes only signed commits, and the copies Branch Deck writes are unsigned",
      "master requires status checks: a push lands without them",
      "The baseline master is a local branch: no remote branch takes the push",
      "Northwind/community is a mirror origin doesn't push to: a merge there lands nothing",
      "The pull requests of the branches are not on GitHub",
      "A Dry Run is a robot of Patronus: the repository lands without one",
      "The server refused a push into master before: remote: master is protected",
      "origin/master has new commits: Update Project rebuilds the copy on the new baseline",
      "auth has no open pull request: create one, GitHub merges it",
      "#7 is a draft: mark it ready for review on GitHub first",
      "#7 conflicts with its base: GitHub can't merge it",
      "master requires #7 to be up to date with it: Update Project, then Push Branch",
      "#7 waits for the approvals its base requires",
      "alice requested changes on #7",
      "Changes are requested on #7",
      "Required checks of #7 fail",
      "Required checks of #7 still run, and the repository allows no auto-merge",
      "The rules of its base hold the merge of #7 back",
      "#7 shows an older commit, and the repository allows no auto-merge: Push Branch first",
      "GitHub moved #9 of oauth onto master after the layers below it merged: Update Project first",
      "#9 goes into login outside a stack of GitHub: its merge would land nothing, link the stack first",
      "Not in master: Reapply it to land it",
      "A worktree has docs checked out",
      "#126 was merged into jane/virtual/auth, not master: create a pull request into master to land it",
    ])
    // every code of the bindings has an example: the formatter's table is typed by the codes
    expect(new Set(CATALOG.map(reason => reason.code)).size).toBe(62)
  })

  it("names why the sync did not build a branch by its status text, as its row says it", () => {
    const cantPush = CATALOG.find(reason => reason.code === "cantPush")!
    expect(formatReason(cantPush, () => "merge conflict")).toBe("auth can't be pushed: merge conflict")
  })

  it("says that nothing is left to push of a stack branch merged Safe Pushes landed, and nothing for no hold", () => {
    const landed = CATALOG.find(reason => reason.code === "stackLanded")!
    expect(formatStackHold(landed)).toBe("Landed in master with deploy and the whole auth stack: nothing of it is left to push")
    expect(formatStackHold(CATALOG.find(reason => reason.code === "stackParked"))).toBe("Holds parked login: land the stack in pieces")
    expect(formatStackHold(null)).toBeNull()
  })

  it("starts without a reason and refuses with its words", () => {
    expect(startCheck(null)).toEqual({ ok: true })
    expect(startCheck(CATALOG[2])).toEqual({ ok: false, reason: "A Dry Run of the last commit is running" })
  })
})

describe("formatPushHoldReason", () => {
  it("says why a held branch offers no push: its own Safe Push, one that lands it with the commits it counts", () => {
    const running = testRobot("r1", "IJPL-1")
    expect(formatPushHoldReason("IJPL-1", { kind: "own", branch: "IJPL-1", robot: running })).toBe(
      "A Safe Push of IJPL-1 is running: wait until it merges, or restart it on the current branch",
    )
    const oauth = testRobot("oauth", "oauth")
    expect(formatPushHoldReason("auth", { kind: "span", branch: "oauth", robot: oauth })).toBe("A Safe Push of oauth is running: it lands auth with it")
    // once the number of its commits the robot lands is told, the reason names it, as `bd` does
    expect(formatPushHoldReason("auth", { kind: "span", branch: "oauth", robot: oauth, commits: 2 })).toBe("A Safe Push of oauth is running: it lands 2 commits of auth with it")
  })

  it("names who started a Safe Push of someone else that holds the branch, as Rust's refusal of a push does", () => {
    const reviewers = testRobot("r1", "auth", { startedBy: "Jane Doe" })
    expect(formatPushHoldReason("auth", { kind: "own", branch: "auth", robot: reviewers })).toBe(
      "A Safe Push of auth that Jane Doe started is running: wait until it merges, or restart it on the current branch",
    )
    const oauth = testRobot("oauth", "oauth", { startedBy: "Jane Doe" })
    expect(formatPushHoldReason("auth", { kind: "span", branch: "oauth", robot: oauth })).toBe("A Safe Push of oauth that Jane Doe started is running: it lands auth with it")
    const held: Reason = {
      code: "held",
      branch: "auth",
      hold: { kind: "own", by: { branch: "auth", robotId: "r1", wholeStack: false }, carried: null, startedBy: "Jane Doe" },
      mode: "rebaseAutosquash",
      target: "master",
    }
    expect(formatReason(held)).toBe("A Safe Push of auth that Jane Doe started is running: wait until it merges, or restart it on the current branch")
  })

  it("says why a branch a merged Safe Push landed offers no push: who landed it, its own robot as the merge", () => {
    const oauth = testRobot("oauth", "oauth", { status: "success", finishTime: 200 })
    expect(formatPushHoldReason("auth", { kind: "landed", branch: "oauth", robot: oauth })).toBe("Landed in master with oauth: nothing of it is left to push")
    const whole = testRobot("whole", null, { stackRoot: "air", status: "success" })
    expect(formatPushHoldReason("bazel", { kind: "landed", branch: "air", robot: whole, wholeStack: true })).toBe(
      "Landed in master with the whole air stack: nothing of it is left to push",
    )
    expect(formatPushHoldReason("oauth", { kind: "landed", branch: "oauth", robot: oauth })).toBe("Merged by Patronus: nothing of it is left to push")
  })
})

describe("formatLanded", () => {
  it("words what landed a subject: the baseline, merged Safe Pushes, its own robot, its pull request", () => {
    const of = (branch: string, wholeStack = false) => ({ branch, robotId: `${branch}-robot`, wholeStack })
    const robots = (by: ReturnType<typeof of>[], own = false): Landed => ({ by: { kind: "robots", by, own, target: "master" }, after: [] })
    expect(formatLanded({ by: { kind: "baseline", upstream: "origin/master" }, after: [] })).toBe("Landed in origin/master")
    expect(formatLanded(robots([of("oauth")]))).toBe("Landed in master with oauth")
    expect(formatLanded(robots([of("login"), of("air", true), of("login")]))).toBe("Landed in master with login and the whole air stack")
    expect(formatLanded(robots([of("auth")], true))).toBe("Merged by Patronus")
    expect(formatLanded({ by: { kind: "pullRequest", number: 7 }, after: [] })).toBe("Pull request #7 is merged")
    // a part of it landed: the commits after it are left to land
    expect(formatLandedWhole({ ...robots([of("oauth")]), after: ["o2"] })).toBeNull()
    expect(formatLandedWhole(undefined)).toBeNull()
  })
})

describe("describeKeptRobot", () => {
  it("says the start runs beside a robot that lands the same commits: what it lands of the subject, of a branch built on it or an ancestor", () => {
    const descendant: Reason = {
      code: "descendant",
      branch: "auth",
      by: { branch: "oauth", robotId: "r9", wholeStack: false },
      mode: "rebaseAutosquash",
      carried: { commits: ["a1", "a2"], amended: [] },
    }
    expect(describeKeptRobot(descendant, "auth")).toBe(
      "Runs beside the Safe Push of oauth, which lands 2 commits of auth too: the one that merges second rebases onto the first or fails.",
    )
    const whole: Reason = { ...descendant, by: { branch: "auth", robotId: "w", wholeStack: true }, carried: null }
    expect(describeKeptRobot(whole, "auth")).toBe(
      "Runs beside the Safe Push of the whole auth stack, which lands auth too: the one that merges second rebases onto the first or fails.",
    )
    const ancestor: Reason = { code: "ancestor", landing: { branch: "core", robotId: "r5", wholeStack: false }, mode: "rebaseAutosquash" }
    expect(describeKeptRobot(ancestor, "auth")).toBe("Runs beside the Safe Push of core, which lands core too: the one that merges second rebases onto the first or fails.")
  })
})
