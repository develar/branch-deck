// @spec openspec/specs/branch/next-step/spec.md
import { describe, expect, it } from "vite-plus/test"
import type { LandingRefusal, Reason, StepBlocker } from "@/lib/bindings"
import { FROM_MENU } from "@/lib/menu"
import { edgeActionItems, failureHelpOf, presentNextStep, startStepBlocker, startStepHold } from "@/presenters/next-step"
import { DECLARED_DOCS } from "@/test-support/landing-refusal"
import { missingGroup, testActions, testContext, testEdge, testStep } from "@/test-support/next-step"

/** The reasons of the catalog Rust writes (`reason_catalog_test.rs`) */
const CATALOG = Object.values(import.meta.glob<Reason[]>("/crates/domain-policy/reasons.json", { eager: true, import: "default" }))[0]!

function reasonOf(code: Reason["code"], index = 0): Reason {
  return CATALOG.filter(reason => reason.code === code)[index]!
}

function rule(reason: Reason): StepBlocker {
  return { code: "rule", reason }
}

const OWN: StepBlocker = { code: "step" }
const MISSING = [missingGroup("Code Insight")]
const ASKED = [missingGroup("Code Insight", ["Priya Shah"])]

describe("the words of the next step", () => {
  it("row 0: words the fact a step waits for and a read that failed, with what helps: a login to copy, a refresh, a restart disabled", () => {
    const pending = presentNextStep(testStep({ kind: "pending", fact: "pullRequests" }, { safePush: OWN }), testContext())
    expect(pending).toMatchObject({ kind: "pending", tone: "quiet", waitsFor: "pullRequests", safePushBlocker: "Waits for GitHub to list the pull requests" })
    expect(pending.item).toMatchObject({ label: "Checking…", disabled: true, running: true })
    expect(pending.notice).toEqual({ title: "Safe Push of auth waits for GitHub", description: "Waits for GitHub to list the pull requests" })
    const patronus = presentNextStep(testStep({ kind: "pending", fact: "patronus" }, { safePush: OWN, dryRun: OWN }), testContext())
    expect(patronus.dryRunBlocker).toBe("Waits for the answer of Patronus")
    const needs = presentNextStep(testStep({ kind: "pending", fact: "landingNeeds" }, { safePush: OWN }), testContext())
    expect(needs.safePushBlocker).toBe("Checking what auth needs to land…")

    const calls: string[] = []
    const login = presentNextStep(
      testStep({ kind: "unavailable", failure: { kind: "notLoggedIn" }, help: "copyLoginCommand", robotId: null }, { safePush: OWN, dryRun: OWN }),
      testContext({ actions: testActions(calls) }),
    )
    expect(login.item).toMatchObject({ id: "copy-safe-push-login", label: "Copy Login Command" })
    expect(login.item?.description).toBe("Run ./safePush.cmd once to log in to Patronus: the command goes to the clipboard, for a terminal")
    expect(login.safePushBlocker).toBe("Run ./safePush.cmd once to log in to Patronus")
    expect(login.dryRunBlocker).toBe("Run ./safePush.cmd once to log in to Patronus")
    login.item!.onSelect(FROM_MENU)
    expect(calls).toEqual(["copyLoginCommand"])
    const refresh = presentNextStep(
      testStep({ kind: "unavailable", failure: { kind: "patronusError", message: "502" }, help: "refreshPatronus", robotId: null }, { safePush: OWN }),
      testContext(),
    )
    expect(refresh.item).toMatchObject({ id: "refresh-patronus", label: "Refresh Patronus", description: "Patronus: 502" })
    expect(refresh.notice).toEqual({ title: "Safe Push of auth can't start", description: "Patronus: 502" })
    const restart = { id: "restart-robot", label: "Restart Safe Push", onSelect: () => {} }
    const problems = presentNextStep(
      testStep({ kind: "unavailable", failure: { kind: "problemsFailed", message: "timeout" }, help: null, robotId: "r" }, { safePush: OWN }),
      testContext({ actions: testActions([], { restart }) }),
    )
    expect(problems.item).toMatchObject({ id: "restart-robot", disabled: true })
    expect(problems.safePushBlocker).toBe("Patronus didn't tell why the Safe Push failed (timeout): Check Approvals Again asks again")
  })

  it("row 1: offers nothing, every surface says the reason of the subject: a sync, a failure, no commits, parked, landed", () => {
    const settled = (safePush: StepBlocker) => presentNextStep(testStep({ kind: "settled" }, { safePush, dryRun: safePush }), testContext())
    expect(settled({ code: "syncing" }).safePushBlocker).toBe("Wait for the sync to finish")
    expect(settled({ code: "syncFailed", problem: null }).safePushBlocker).toBe("The branch failed to sync")
    expect(settled({ code: "syncFailed", problem: "Its parent auth conflicts" }).dryRunBlocker).toBe("Its parent auth conflicts")
    expect(settled({ code: "noCommits" }).safePushBlocker).toBe("No commits to push")
    const parked = settled(rule(reasonOf("parked")))
    expect(parked).toMatchObject({
      kind: "none",
      item: null,
      safePushBlocker: "Built on parked auth: Unpark auth to push",
      dryRunBlocker: "Built on parked auth: Unpark auth to push",
    })
    expect(parked.notice).toEqual({ title: "Safe Push of auth can't start", description: "Built on parked auth: Unpark auth to push" })
    const landed = presentNextStep(
      testStep({ kind: "settled" }, { safePush: rule(reasonOf("landedIn")), landed: { by: { kind: "baseline", upstream: "origin/master" }, after: [] } }),
      testContext(),
    )
    expect(landed).toMatchObject({ safePushBlocker: "Landed in origin/master", landed: "Landed in origin/master" })
  })

  it("has no slot off Patronus and keeps the reasons of the subject, with no notice", () => {
    const hidden = presentNextStep(testStep({ kind: "hidden" }, { safePush: { code: "noCommits" } }), testContext())
    expect(hidden).toMatchObject({ kind: "hidden", item: null, safePushBlocker: "No commits to push", notice: null })
  })

  it("row 1′: names the branch the build needs and runs the fix, or opens the Safe Push", () => {
    const refused = reasonOf("landingRefused") as Extract<Reason, { code: "landingRefused" }>
    const calls: string[] = []
    const needs = (refusal: LandingRefusal, extra = {}) => testStep({ kind: "needsBranch", refusals: [refusal], edges: [testEdge(refusal, extra)] })
    const step = presentNextStep(needs(refused.refusal), testContext({ actions: testActions(calls) }))
    expect(step).toMatchObject({ kind: "needsBranch", safePushBlocker: null })
    expect(step.item).toMatchObject({ id: "landing-fix", label: "Needs util", description: "Uses parseFlow of util in Flow.kt. Stack flow on util to land it too." })
    // the actions of the edge, Rust's builder, for "⋯" and the popover
    expect(step.landingFixes.map(fix => fix.label)).toEqual(["Land Together", "Show util"])
    step.item!.onSelect(FROM_MENU)
    expect(calls).toEqual(["fixLanding restack"])
    step.landingFixes[1]!.onSelect(FROM_MENU)
    expect(calls).toEqual(["fixLanding restack", "showSubject util"])
    calls.length = 1
    // a lost binding is of no edge: the reason of the gate, the popover
    const lost: LandingRefusal = {
      kind: "lostBinding",
      branch: "auth",
      identifier: "Codec",
      binding: "import",
      file: "src/Use.kt",
      line: 4,
      removedBy: { id: "6a4e00db1", subject: "Drop the import", branch: "auth" },
    }
    const opens = presentNextStep(testStep({ kind: "needsBranch", refusals: [lost], edges: [] }), testContext({ actions: testActions(calls) }))
    expect(opens.item).toMatchObject({ id: "landing-needs", label: "Needs fix of 6a4e00db" })
    expect(opens.landingFixes).toEqual([])
  })

  it("row 1′: says one edge in one sentence, restarts a failed robot of the branch it needs and groups an unassigned commit", () => {
    const refused = (reasonOf("landingRefused") as Extract<Reason, { code: "landingRefused" }>).refusal
    const calls: string[] = []
    // fifteen refusals of five names, one edge
    const edge = testEdge(refused, { names: ["Effect", "Input", "ReplayRecord", "StepError", "step"], files: ["src/acp_load_replay.rs"], refusals: 15 })
    const merged = presentNextStep(testStep({ kind: "needsBranch", refusals: [refused, refused], edges: [edge] }), testContext({ actions: testActions(calls) }))
    expect(merged.item?.description).toBe("Uses 5 names of util in acp_load_replay.rs (Effect, Input +3). Stack flow on util to land it too.")
    expect(merged.item?.description).not.toContain("brd check")
    // the robot of util failed: its restart, of that robot
    const failed = testEdge(refused, { state: { kind: "neededFailed", robot: { branch: "util", robotId: "r9", wholeStack: false } } })
    const restarts = presentNextStep(testStep({ kind: "needsBranch", refusals: [refused], edges: [failed] }), testContext({ actions: testActions(calls) }))
    expect(restarts.item).toMatchObject({
      id: "restart-needed",
      label: "Restart util",
      description: "Uses parseFlow of util in Flow.kt: the Safe Push of util failed. Restart it first: a start beside a failing piece fails too.",
    })
    restarts.item!.onSelect(FROM_MENU)
    // an unassigned commit: its group into the branch that needs it, the only move
    const unassigned: LandingRefusal = {
      ...refused,
      declaredBy: { id: "1a2b3c4d5", subject: "Add parseFlow", branch: "" },
      fix: { kind: "moveCommit", commit: { id: "1a2b3c4d5", subject: "Add parseFlow", branch: "" }, into: "flow" },
    } as LandingRefusal
    const groups = presentNextStep(
      testStep({ kind: "needsBranch", refusals: [unassigned], edges: [testEdge(unassigned, { state: { kind: "unassigned" } })] }),
      testContext({ actions: testActions(calls) }),
    )
    expect(groups.item).toMatchObject({
      id: "landing-fix",
      label: "Group 1a2b3c4d into flow",
      description: "Uses parseFlow of 1a2b3c4d (unassigned) in Flow.kt. Group 1a2b3c4d into flow.",
    })
    groups.item!.onSelect(FROM_MENU)
    expect(calls).toEqual(["restartRobot r9", "groupCommit 1a2b3c4d5 flow"])
  })

  it("row 1′: lands after the running Safe Push of what every need is of, a wait its status says that opens its edge in the plan", () => {
    const refused = (reasonOf("landingRefused") as Extract<Reason, { code: "landingRefused" }>).refusal
    const robot = { branch: "util", robotId: "r9", wholeStack: false }
    const edge = testEdge(refused, { state: { kind: "waits", robot } })
    const calls: string[] = []
    const after = (restart: string | null) =>
      presentNextStep(testStep({ kind: "afterLanding", needed: "util", robot, edges: [edge], restart }, { wait: true }), testContext({ actions: testActions(calls) }))
    const waits = after(null)
    expect(waits).toMatchObject({ kind: "landsAfter", tone: "quiet", safePushBlocker: null })
    expect(waits.wait).toMatchObject({
      label: "Lands after util",
      description: "Uses parseFlow of util in Flow.kt: util is landing in its Safe Push, which tests it without this start: a start beside it fails too.",
    })
    waits.wait!.open(FROM_MENU)
    expect(calls).toEqual(["showLandingEdge util"])
    expect(after("r1").wait?.label).toBe("Restart after util")
  })

  it("row 11′: lands after the running Safe Push of an ancestor, a wait that shows that branch, its Safe Push enabled to start beside it", () => {
    const robot = { branch: "core", robotId: "r5", wholeStack: false }
    const reason = { code: "ancestor", landing: robot, mode: "rebaseAutosquash" } as const
    const calls: string[] = []
    const after = presentNextStep(testStep({ kind: "afterAncestor", robot, reason }, { wait: true }), testContext({ actions: testActions(calls) }))
    expect(after).toMatchObject({ kind: "landsAfter", tone: "quiet", safePushBlocker: null })
    expect(after.wait).toMatchObject({
      label: "Lands after core",
      description: "A Safe Push of core is running: wait until it merges, or Safe Push starts beside it",
    })
    after.wait!.open(FROM_MENU)
    expect(calls).toEqual(["showSubject core"])
  })

  it("row 1′: a branch built on what lands makes a state that shows its row, never a start of it: the click, ⋯ and the popover go there", () => {
    const cycle = (reasonOf("landingRefused", 1) as Extract<Reason, { code: "landingRefused" }>).refusal satisfies LandingRefusal
    const calls: string[] = []
    const edge = testEdge(cycle, { state: { kind: "cycle" } })
    const landsWith = testStep({ kind: "landsWith", with: { kind: "branch", name: "acp" }, needed: "acp", edges: [edge] }, { wait: true })
    const step = presentNextStep(landsWith, testContext({ actions: testActions(calls) }))
    expect(step).toMatchObject({ kind: "landsWith", tone: "quiet", safePushBlocker: null })
    expect(step.wait).toMatchObject({
      label: "Lands with acp",
      description: "Uses CONTROL_URL_ENV of acp in Host.kt: acp is built on what lands. The Safe Push of acp lands both.",
    })
    step.wait!.open(FROM_MENU)
    expect(step.landingFixes.map(fix => fix.label)).toEqual(["Show acp"])
    step.landingFixes[0]!.onSelect(FROM_MENU)
    // the popover of its own start shows the edge: the same way there
    const [shows] = edgeActionItems(edge, [cycle], "", testActions(calls))
    expect(shows).toMatchObject({ id: "show-subject", label: "Show acp" })
    shows!.onSelect(FROM_MENU)
    expect(calls).toEqual(["showSubject acp", "showSubject acp", "showSubject acp"])
  })

  it("row 1′: a branch of a stack whose root's row hosts its whole stack says a need of the unit as a state that shows the whole stack", () => {
    const refused = (reasonOf("landingRefused") as Extract<Reason, { code: "landingRefused" }>).refusal
    const calls: string[] = []
    const step = presentNextStep(
      testStep({ kind: "landsWith", with: { kind: "wholeStack", root: "lane-run" }, needed: "util", edges: [testEdge(refused)] }, { wait: true }),
      testContext({ actions: testActions(calls) }),
    )
    expect(step).toMatchObject({ kind: "landsWith", tone: "quiet" })
    expect(step.wait).toMatchObject({
      label: "Lands with whole stack",
      description: "Uses parseFlow of util in Flow.kt. Stack flow on util to land it too.\nIt lands with the whole lane-run stack, whose row fixes it",
    })
    step.wait!.open(FROM_MENU)
    expect(calls).toEqual(["showSubject stack:lane-run"])
    expect(step.landingFixes.map(fix => fix.label)).toEqual(["Show Whole Stack"])
  })

  it("row 1′: while the fix runs on the row, or waits in the session for the fresh needs, its item of the slot and of ⋯ are disabled", () => {
    const refused = reasonOf("landingRefused") as Extract<Reason, { code: "landingRefused" }>
    const busy = { id: "rewrite", label: "Stacking flow on util" }
    const calls: string[] = []
    const needs = testStep({ kind: "needsBranch", refusals: [refused.refusal], edges: [testEdge(refused.refusal)] })
    const step = presentNextStep(needs, testContext({ busy, actions: testActions(calls) }))
    expect(step.item).toMatchObject({ id: "landing-fix", label: "Needs util", disabled: true, description: "Stacking flow on util…" })
    expect(step.landingFixes[0]).toMatchObject({ label: "Land Together", disabled: true, description: "Stacking flow on util…" })
    // the fix names the refusal it fixes, which the engine checks against the fresh needs
    presentNextStep(needs, testContext({ actions: testActions(calls) })).item!.onSelect(FROM_MENU)
    expect(calls).toEqual(["fixLanding restack"])
  })

  it("row 1′: names the branch the user declared lands first, opens the Safe Push, and unstacks a branch that inherits the need", () => {
    const calls: string[] = []
    const own = presentNextStep(testStep({ kind: "needsBranch", refusals: [DECLARED_DOCS], edges: [testEdge(DECLARED_DOCS)] }), testContext({ actions: testActions(calls) }))
    expect(own).toMatchObject({ kind: "needsBranch", safePushBlocker: null })
    expect(own.landingFixes.map(fix => fix.label)).toEqual(["Show docs"])
    expect(own.item).toMatchObject({ id: "landing-needs", label: "Needs docs" })
    own.item!.onSelect(FROM_MENU)
    expect(calls).toEqual(["openSafePush"])
    const inherited: LandingRefusal = { ...DECLARED_DOCS, branch: "ui", inheritedFrom: "auth", fix: { kind: "unstack", branch: "ui", from: "auth" } }
    const unstacks = presentNextStep(
      testStep({ kind: "needsBranch", refusals: [inherited], edges: [testEdge(inherited, { from: "auth" })] }),
      testContext({ actions: testActions(calls) }),
    )
    expect(unstacks.item).toMatchObject({ id: "landing-fix", label: "Needs docs" })
    expect(unstacks.landingFixes[0]).toMatchObject({ label: "Unstack ui from auth" })
    unstacks.item!.onSelect(FROM_MENU)
    expect(calls).toEqual(["openSafePush", "fixLanding unstack"])
  })

  it("row 1″: takes in the commits someone else pushed to the remote branch, which a push would drop", () => {
    const calls: string[] = []
    const step = presentNextStep(testStep({ kind: "pickRemoteCommits", count: 1 }), testContext({ actions: testActions(calls) }))
    expect(step).toMatchObject({ kind: "pickRemoteCommits", safePushBlocker: null })
    expect(step.item).toMatchObject({
      id: "next-step-pick-remote",
      label: "Pick Remote Commits",
      description: "The remote has 1 commit of someone else that auth doesn't: a push drops it",
    })
    step.item!.onSelect(FROM_MENU)
    expect(calls).toEqual(["pickRemoteCommits"])
    expect(presentNextStep(testStep({ kind: "pickRemoteCommits", count: 2 }), testContext()).item?.description).toBe(
      "The remote has 2 commits of someone else that auth doesn't: a push drops them",
    )
    // nobody commits to a stack branch: they are shown with the push that replaces them, none is taken in
    const stack = presentNextStep(testStep({ kind: "pickRemoteCommits", count: 1 }), testContext({ subject: "the whole air stack", wholeStack: true, actions: testActions(calls) }))
    expect(stack.item).toMatchObject({ label: "Review Remote Commits…", description: "The remote branch of the whole air stack has 1 commit of someone else: a push drops it" })
    stack.item!.onSelect(FROM_MENU)
    expect(calls).toEqual(["pickRemoteCommits", "pickRemoteCommits"])
  })

  it("row push′: updates the project, whose fetched baseline has commits the copy is not built on, and Push to master says why it waits", () => {
    const calls: string[] = []
    const ahead = { code: "baselineAhead", upstream: "origin/master" } as const
    const step = presentNextStep(
      testStep({ kind: "updateProject", upstream: "origin/master" }, { safePush: { code: "rule", reason: ahead } }),
      testContext({ actions: testActions(calls) }),
    )
    expect(step).toMatchObject({ kind: "updateProject", safePushBlocker: "origin/master has new commits: Update Project rebuilds the copy on the new baseline" })
    expect(step.item).toMatchObject({
      id: "next-step-update-project",
      label: "Update Project",
      description: "origin/master has new commits: Update Project rebuilds auth on the new baseline before its push",
    })
    step.item!.onSelect(FROM_MENU)
    expect(calls).toEqual(["updateProject"])
  })

  it("rows 2 and 3: restarts the robot, or the pull request that collects the approvals, or a Safe Push where it can't restart", () => {
    const restart = { id: "push-and-restart-robot", label: "Restart Safe Push", onSelect: () => {} }
    expect(presentNextStep(testStep({ kind: "restart", robotId: "r" }), testContext({ actions: testActions([], { restart }) })).item).toBe(restart)
    expect(presentNextStep(testStep({ kind: "restart", robotId: "r" }), testContext()).kind).toBe("safePush")
    const open = presentNextStep(testStep({ kind: "robotPullRequest", number: 1078 }), testContext())
    expect(open).toMatchObject({ kind: "pullRequest", tone: "default" })
    expect(open.item).toMatchObject({ id: "open-pull-request", label: "Open Pull Request", description: "Open Pull Request #1078", kbds: ["o"] })
    expect(presentNextStep(testStep({ kind: "robotPullRequest", number: null }), testContext()).item).toMatchObject({ id: "create-pull-request" })
  })

  it("row 5: links the stack of GitHub of a layer GitHub lists in none, short in its column", () => {
    const calls: string[] = []
    const link = presentNextStep(testStep({ kind: "linkStack", number: 7 }), testContext({ actions: testActions(calls) }))
    expect(link).toMatchObject({ kind: "linkStack", safePushBlocker: null })
    expect(link.item).toMatchObject({ id: "link-github-stack", label: "Link GitHub Stack", compactLabel: "Link Stack" })
    expect(link.item?.description).toBe(
      "#7 goes into the branch below it outside a stack of GitHub: its merge would land nothing. Links the stack: each layer into the branch below it",
    )
    link.item!.onSelect(FROM_MENU)
    expect(calls).toEqual(["linkStack"])
  })

  it("row 5: retargets a pull request into a virtual branch, short in its column; 5′ opens one into another base, the retarget in the menu", () => {
    const retarget = { number: 7, base: "test-user/virtual/core", target: "master" }
    const calls: string[] = []
    const virtual = presentNextStep(testStep({ kind: "retarget", number: 7, base: retarget.base }, { retarget }), testContext({ actions: testActions(calls) }))
    expect(virtual).toMatchObject({ kind: "retarget", safePushBlocker: null })
    expect(virtual.item).toMatchObject({ label: "Retarget #7 to master", compactLabel: "Retarget #7" })
    expect(virtual.item?.description).toBe(
      "Approvals in #7 don't count: its base is test-user/virtual/core, a virtual branch. Changes the base of #7 from test-user/virtual/core to master on GitHub: Patronus merges a pull request into its base",
    )
    virtual.item!.onSelect(FROM_MENU)
    expect(calls).toEqual(["retarget"])
    const other = presentNextStep(testStep({ kind: "otherBase", number: 7, base: "release/253" }, { safePush: OWN, retarget: { ...retarget, base: "release/253" } }), testContext())
    expect(other).toMatchObject({ kind: "otherBase", tone: "quiet", safePushBlocker: "Approvals in #7 don't count: its base is release/253" })
    expect(other.item).toMatchObject({ id: "open-pull-request-other-base", label: "Open Pull Request" })
    expect(other.retarget).toMatchObject({ id: "retarget-pull-request", label: "Retarget #7 to master" })
    expect(other.notice).toEqual({ title: "Approvals in #7 of auth don't count", description: "Its base is release/253, not master" })
  })

  it("row 6: a draft is a quiet step that opens it; its Safe Push says why, a Dry Run runs", () => {
    const draft = presentNextStep(testStep({ kind: "draft", number: 7 }, { safePush: OWN }), testContext())
    expect(draft).toMatchObject({ kind: "draft", tone: "quiet", safePushBlocker: "#7 is a draft: Patronus merges it once it is ready for review", dryRunBlocker: null })
    expect(draft.item).toMatchObject({ id: "open-pull-request-draft", label: "Draft" })
    expect(draft.notice).toEqual({ title: "#7 of auth is a draft", description: "Patronus merges it once it is ready for review" })
  })

  it("row 7: Create Pull Request… naming the code owners, or In #12 of the whole stack, quietly", () => {
    const create = presentNextStep(
      testStep({ kind: "createPullRequest", groups: MISSING, stack: null, repository: true }, { safePush: OWN, withoutReview: { blocker: null } }),
      testContext(),
    )
    expect(create).toMatchObject({
      kind: "createPullRequest",
      tone: "default",
      safePushBlocker: "Code owners must approve in a pull request: Code Insight",
      withoutReview: { blocker: null },
    })
    expect(create.item).toMatchObject({ id: "create-pull-request", description: "Code owners must approve in a pull request: Code Insight" })
    expect(create.notice).toEqual({ title: "Safe Push of auth needs a pull request", description: "Code owners must approve in it: Code Insight" })
    const unknown = presentNextStep(testStep({ kind: "createPullRequest", groups: MISSING, stack: null, repository: false }, { safePush: OWN }), testContext())
    expect(unknown.item).toMatchObject({ disabled: true, description: "The GitHub repository of the branches is unknown" })
    const calls: string[] = []
    const inStack = presentNextStep(
      testStep({ kind: "createPullRequest", groups: MISSING, stack: { number: 12, root: "air" }, repository: true }, { safePush: OWN }),
      testContext({ actions: testActions(calls) }),
    )
    expect(inStack).toMatchObject({ tone: "quiet" })
    expect(inStack.item).toMatchObject({ id: "stack:open-pull-request", label: "In #12" })
    expect(inStack.item?.description).toBe(
      "Code owners must approve in a pull request: Code Insight\nApprovals in #12, the pull request of the whole air stack, count for its Safe Push only\nOpen Pull Request #12",
    )
    inStack.item!.onSelect(FROM_MENU)
    expect(calls).toEqual(["openStackPullRequest air"])
  })

  it("rows 8 to 10: changes requested, Request Review…, the wait naming the people asked", () => {
    const priya = { login: "pshah", fullName: "Priya Shah" }
    const changes = presentNextStep(
      testStep({ kind: "changesRequested", number: 1078, groups: [missingGroup("Code Insight", [], { changesRequestedBy: [priya] })] }, { safePush: OWN }),
      testContext(),
    )
    expect(changes).toMatchObject({ kind: "changesRequested", tone: "destructive", safePushBlocker: "Priya Shah requested changes on #1078" })
    expect(changes.notice).toEqual({ title: "Safe Push of auth waits for changes", description: "Priya Shah requested changes on #1078" })
    const request = { id: "request-review", label: "Request Review…", description: "Ask for a review of #1078", onSelect: () => {} }
    const review = presentNextStep(
      testStep({ kind: "requestReview", number: 1078, groups: MISSING, noEligible: false }, { safePush: OWN }),
      testContext({ actions: testActions([], { requestReview: request }) }),
    )
    expect(review.safePushBlocker).toBe("Waits for the approval of Code Insight: nobody of it is requested on #1078")
    expect(review.item?.description).toBe("Waits for the approval of Code Insight: nobody of it is requested on #1078. Ask for a review of #1078")
    expect(review.notice).toEqual({ title: "Safe Push of auth waits for a review request", description: "Code Insight · nobody is requested on #1078" })
    const nobody = presentNextStep(
      testStep({ kind: "requestReview", number: 1078, groups: MISSING, noEligible: true }, { safePush: OWN }),
      testContext({ actions: testActions([], { requestReview: request }) }),
    )
    expect(nobody.item).toMatchObject({ disabled: true, description: "Nobody of Code Insight can approve these changes" })
    const awaiting = presentNextStep(testStep({ kind: "awaiting", number: 1078, groups: ASKED }, { safePush: OWN }), testContext())
    expect(awaiting).toMatchObject({ kind: "awaiting", tone: "quiet", safePushBlocker: "Waits for the approval of Code Insight: Priya Shah is requested on #1078" })
    expect(awaiting.item).toMatchObject({
      label: "Awaiting Priya Shah",
      compactLabel: "Awaiting Review",
      description: "Awaiting Priya Shah · Code Insight\nOpen Pull Request #1078",
    })
    expect(awaiting.notice).toEqual({ title: "Safe Push of auth waits for Priya Shah", description: "Code Insight · requested on #1078" })
  })

  it("a wait is a state: the words its status says, in sentence case, the hover of its step, and the pull request it opens; a step of an action has none", () => {
    const calls: string[] = []
    const context = testContext({ actions: testActions(calls) })
    const wait = (kind: Parameters<typeof testStep>[0]) => presentNextStep(testStep(kind, { safePush: OWN, wait: true }), context).wait
    expect(wait({ kind: "awaiting", number: 1078, groups: ASKED })).toMatchObject({
      label: "Awaiting review",
      description: "Awaiting Priya Shah · Code Insight\nOpen Pull Request #1078",
      tone: "quiet",
    })
    expect(wait({ kind: "awaiting", number: 1078, groups: [missingGroup("Code Insight", ["Priya Shah"]), missingGroup("Air", ["Alice"])] })?.label).toBe("Awaiting 2 reviews")
    const priya = { login: "pshah", fullName: "Priya Shah" }
    expect(wait({ kind: "changesRequested", number: 1078, groups: [missingGroup("Code Insight", [], { changesRequestedBy: [priya] })] })).toMatchObject({
      label: "Changes requested",
      tone: "destructive",
    })
    expect(wait({ kind: "draft", number: 7 })?.label).toBe("Draft")
    expect(wait({ kind: "otherBase", number: 7, base: "release-253" })?.label).toBe("Into release-253")
    expect(wait({ kind: "autoMerging", number: 7, method: "squash" })?.label).toBe("Merges when checks pass")
    expect(wait({ kind: "awaitingUnjudged", number: 7, reviewers: ["pshah"] })?.label).toBe("Awaiting review")
    // a click opens the pull request it waits in
    wait({ kind: "draft", number: 7 })?.open(FROM_MENU)
    expect(calls).toEqual(["openPullRequest"])
    // a step of an action is no wait
    expect(presentNextStep(testStep({ kind: "safePush" }), context).wait).toBeNull()
  })

  it("rows 8′ and 10′: the wait GitHub tells while Patronus can't judge, the Safe Push enabled", () => {
    const waits = presentNextStep(testStep({ kind: "awaitingUnjudged", number: 1078, reviewers: ["pshah"] }), testContext())
    expect(waits).toMatchObject({ kind: "awaiting", tone: "quiet", safePushBlocker: null })
    expect(waits.item?.description).toBe("Waits for pshah on #1078 · Patronus can't tell yet whether the approvals there count: the start checks them\nOpen Pull Request #1078")
    expect(presentNextStep(testStep({ kind: "awaitingUnjudged", number: 1078, reviewers: ["a", "b"] }), testContext()).item?.label).toBe("Awaiting 2 Reviews")
    const changes = presentNextStep(testStep({ kind: "changesRequestedUnjudged", number: 1078, by: ["pshah"] }), testContext())
    expect(changes).toMatchObject({ kind: "changesRequested", tone: "destructive", safePushBlocker: null })
  })

  it("row 7″: Safe Push opens or marks the pull request and starts once the groups the user named approve; 10″ is the wait for it", () => {
    const opens = presentNextStep(testStep({ kind: "safePushWhenApproved", number: null, groups: ["Editor Core"] }), testContext())
    expect(opens.item).toMatchObject({
      id: "safe-push",
      label: "Safe Push",
      disabled: false,
      description: "Opens a pull request: the Safe Push starts by itself once Editor Core approves",
    })
    const marks = presentNextStep(testStep({ kind: "safePushWhenApproved", number: 7, groups: ["Editor Core", "Editor Release"] }), testContext())
    expect(marks.item?.description).toBe("Marks #7: the Safe Push starts by itself once Editor Core and Editor Release approve")
    const waits = presentNextStep(testStep({ kind: "startsWhenApproved", number: 7, groups: ["Editor Core"], state: "waiting" }, { wait: true }), testContext())
    expect(waits).toMatchObject({ kind: "awaiting", tone: "quiet", safePushBlocker: null })
    expect(waits.wait?.label).toBe("Starts once Editor Core approves")
    const starting = presentNextStep(testStep({ kind: "startsWhenApproved", number: 7, groups: [], state: "starting" }, { wait: true }), testContext())
    expect(starting.wait?.label).toBe("Starting Safe Push")
    // approved without the newest commits: their push, the user's move
    const pushes = presentNextStep(testStep({ kind: "startsWhenApproved", number: 7, groups: [], state: "needsPush" }), testContext())
    expect(pushes.item).toMatchObject({
      id: "push-for-review",
      label: "Push",
      description: "#7 was approved without the newest commits of auth: their push asks for their review, and the Safe Push starts once approved",
    })
  })

  it("row 9″: Request Review… names the review bot that asks for a person, and that the mark still starts the Safe Push", () => {
    const asked = presentNextStep(
      testStep({ kind: "personAsked", number: 7, by: "editor-ci-bot", url: "https://github.com/acme/monorepo/pull/7#c1", groups: ["Editor Core"], armed: true }),
      testContext(),
    )
    expect(asked.kind).toBe("requestReview")
    expect(asked.item?.description).toMatch(/^editor-ci-bot asks for a person to read #7: the Safe Push starts by itself once Editor Core approves\./)
  })

  it("row 11: Safe Push by the branches it lands, and what Patronus checks while GitHub lists no pull request", () => {
    const lone = presentNextStep(testStep({ kind: "safePush" }), testContext())
    expect(lone.item).toMatchObject({ id: "safe-push", label: "Safe Push", kbds: ["s"], disabled: false, description: "Lands auth into master once the checks pass" })
    const stacked = presentNextStep(testStep({ kind: "safePush" }, { lands: 3 }), testContext())
    expect(stacked.item).toMatchObject({ label: "Safe Push · 3", description: "Lands auth with the 2 branches it is built on into master in one Safe Push" })
    const unlisted = presentNextStep(testStep({ kind: "safePush" }, { unlisted: { status: "signedOut" }, withoutReview: { blocker: null } }), testContext())
    expect(unlisted.item?.description).toBe(
      "Lands auth into master once the checks pass · No GitHub token to see pull requests: Patronus checks the approvals when the robot starts",
    )
    expect(unlisted.withoutReview).toEqual({ blocker: null })
    const stack = presentNextStep(
      testStep({ kind: "safePush" }),
      testContext({ subject: "the whole air stack", startDescription: "Lands 2 branches, 3 commits into master in one Safe Push: air and ui" }),
    )
    expect(stack.item?.description).toBe("Lands 2 branches, 3 commits into master in one Safe Push: air and ui")
  })

  it("row push: Push to master by the branches it lands, its start disabled with the refusal of the gate of the route", () => {
    const lone = presentNextStep(testStep({ kind: "pushToBaseline", target: "master" }), testContext())
    expect(lone.item).toMatchObject({ id: "push-to-baseline", label: "Push to master", disabled: false })
    expect(lone.item?.description).toBe("Push the copy of auth into master: it lands without a robot and without the CI of a pull request")
    const stacked = presentNextStep(testStep({ kind: "pushToBaseline", target: "master" }, { lands: 3 }), testContext())
    expect(stacked.item?.label).toBe("Push to master · 3")
    const refused = presentNextStep(testStep({ kind: "pushToBaseline", target: "master" }, { safePush: rule(reasonOf("noWriteAccess")) }), testContext())
    expect(refused.item).toMatchObject({ disabled: true, description: "You have no write access to develar/branch-deck: someone who has lands it into master" })
  })

  it("rows of a merge: Merge #7 and Auto-Merge #7 by the method, merge′ merges by itself, merge″ says why the merge waits, pr creates the pull request", () => {
    const merge = presentNextStep(testStep({ kind: "mergePullRequest", number: 7, auto: false, method: "rebase" }), testContext())
    expect(merge.item).toMatchObject({ id: "merge-pull-request", label: "Merge #7", disabled: false, description: "GitHub merges #7 of auth into master by rebase" })
    const auto = presentNextStep(testStep({ kind: "mergePullRequest", number: 7, auto: true, method: "merge" }, { lands: 2 }), testContext())
    expect(auto.item).toMatchObject({
      label: "Auto-Merge #7",
      description: "GitHub merges #7 of auth with the branch it is built on into master by merge commit once its checks pass",
    })
    const merging = presentNextStep(testStep({ kind: "autoMerging", number: 7, method: "squash" }, { safePush: { code: "step" } }), testContext())
    expect(merging.item).toMatchObject({ label: "Merges when checks pass", description: "GitHub merges #7 by squash once its checks pass\nOpen Pull Request #7" })
    const held = presentNextStep(testStep({ kind: "mergeHeld", number: 7 }, { safePush: rule({ code: "mergeNeedsApprovals", number: 7 }) }), testContext())
    expect(held.item).toMatchObject({ label: "Awaiting Approval", description: "#7 waits for the approvals its base requires\nOpen Pull Request #7" })
    expect(held.tone).toBe("quiet")
    const conflict = presentNextStep(testStep({ kind: "mergeHeld", number: 7 }, { safePush: rule({ code: "mergeConflict", number: 7 }) }), testContext())
    expect([conflict.item?.label, conflict.tone]).toEqual(["Conflict", "destructive"])
    const none = presentNextStep(testStep({ kind: "openPullRequest" }, { safePush: rule({ code: "noPullRequestToMerge", branch: "auth" }) }), testContext())
    expect(none.item).toMatchObject({ id: "create-pull-request", description: "auth has no open pull request: GitHub merges it once you create one" })
  })
})

describe("the step's blocker of a start", () => {
  it("is the step's for a Safe Push, of a start that skips the approvals the reasons of the subject on every row, of a Dry Run its own", () => {
    const syncing: StepBlocker = { code: "syncing" }
    const steps = [
      // row 11 listed: no start without review is offered, a default start whose profile skips the review still waits
      // for the sync, which its decision doesn't read
      presentNextStep(testStep({ kind: "safePush" }, { safePush: syncing, dryRun: syncing }), testContext()),
      // row 7: a start without review is offered, held back by the reasons of the subject alone
      presentNextStep(
        testStep({ kind: "createPullRequest", groups: MISSING, stack: null, repository: true }, { safePush: syncing, dryRun: syncing, withoutReview: { blocker: syncing } }),
        testContext(),
      ),
      // row 8: the approvals hold it back, nothing else
      presentNextStep(
        testStep(
          { kind: "changesRequested", number: 1078, groups: [missingGroup("Code Insight", [], { changesRequestedBy: [{ login: "pshah", fullName: null }] })] },
          { safePush: OWN },
        ),
        testContext(),
      ),
      // row 6: a draft, which a start through the API never reads
      presentNextStep(testStep({ kind: "draft", number: 7 }, { safePush: OWN }), testContext()),
      // row 10 while a start of the row runs: what runs holds every start back
      presentNextStep(testStep({ kind: "awaiting", number: 1078, groups: ASKED }, { safePush: OWN }), testContext({ busy: { id: "", label: "Starting the Safe Push" } })),
    ]
    for (const step of steps) {
      expect(startStepBlocker(step, "rebaseAutosquash", false)).toBe(step.safePushBlocker)
      expect(startStepBlocker(step, "dryRun", true)).toBe(step.dryRunBlocker)
    }
    expect(steps.map(step => startStepBlocker(step, "rebaseAutosquash", true))).toEqual([
      "Wait for the sync to finish",
      "Wait for the sync to finish",
      null,
      null,
      "Starting the Safe Push…",
    ])
    // a start without review is held back as the menu item of it says
    expect(startStepBlocker(steps[1]!, "rebaseAutosquash", true)).toBe(steps[1]!.withoutReview?.blocker)
  })

  it("is a wait while the step waits for a fact with nothing of the subject over it, a refusal otherwise", () => {
    const syncing: StepBlocker = { code: "syncing" }
    const patronus = presentNextStep(testStep({ kind: "pending", fact: "patronus" }, { safePush: OWN, dryRun: OWN }), testContext())
    expect(startStepHold(patronus, "rebaseAutosquash", false)).toEqual({ refuses: null, waits: "Waits for the answer of Patronus" })
    // a Dry Run waits for Patronus too, a start without review for nothing of the step
    expect(startStepHold(patronus, "dryRun", false)).toEqual({ refuses: null, waits: "Waits for the answer of Patronus" })
    expect(startStepHold(patronus, "rebaseAutosquash", true)).toEqual({ refuses: null, waits: null })
    const needs = presentNextStep(testStep({ kind: "pending", fact: "landingNeeds" }, { safePush: OWN }), testContext())
    expect(startStepHold(needs, "rebaseAutosquash", false)).toEqual({ refuses: null, waits: "Checking what auth needs to land…" })
    // a reason of the subject, or what runs on the row, refuses whatever the step waits for
    const synced = presentNextStep(testStep({ kind: "pending", fact: "pullRequests" }, { safePush: syncing, dryRun: syncing }), testContext())
    expect(startStepHold(synced, "rebaseAutosquash", false)).toEqual({ refuses: "Wait for the sync to finish", waits: null })
    const running = presentNextStep(testStep({ kind: "pending", fact: "pullRequests" }, { safePush: OWN }), testContext({ busy: { id: "", label: "Starting the Safe Push" } }))
    expect(startStepHold(running, "rebaseAutosquash", false)).toEqual({ refuses: "Starting the Safe Push…", waits: null })
    // a step of an answer refuses with its reason
    const draft = presentNextStep(testStep({ kind: "draft", number: 7 }, { safePush: OWN }), testContext())
    expect(startStepHold(draft, "rebaseAutosquash", false)).toEqual({ refuses: "#7 is a draft: Patronus merges it once it is ready for review", waits: null })
  })

  it("offers the help of a read that failed beside the refusal of a start, nothing of another step", () => {
    const failed = (help: "copyLoginCommand" | "refreshPatronus" | null) =>
      presentNextStep(
        testStep({ kind: "unavailable", failure: { kind: "patronusError", message: "502" }, help, robotId: null }, { safePush: OWN, dryRun: OWN }),
        testContext({ actions: testActions([]) }),
      )
    const refresh = failed("refreshPatronus")
    // the failure refuses the start, never a wait of it
    expect(startStepHold(refresh, "rebaseAutosquash", false)).toEqual({ refuses: "Patronus: 502", waits: null })
    expect(failureHelpOf(refresh)).toMatchObject({ id: "refresh-patronus", label: "Refresh Patronus" })
    expect(failureHelpOf(failed("copyLoginCommand"))).toMatchObject({ id: "copy-safe-push-login" })
    // no help: the disabled start is no way out; nor is the action of another step
    expect(failureHelpOf(failed(null))).toBeNull()
    expect(failureHelpOf(presentNextStep(testStep({ kind: "draft", number: 7 }, { safePush: OWN }), testContext()))).toBeNull()
  })
})

describe("what lies over the next step", () => {
  it("keeps a stale answer, its action waiting for the new one, and a start reads only a fresh one", () => {
    const stale = presentNextStep(testStep({ kind: "safePush" }, { staleReadiness: true, safePush: { code: "staleReadiness" }, needsReadiness: true }), testContext())
    expect(stale).toMatchObject({ kind: "safePush", needsReadiness: true, safePushBlocker: "Waits for Patronus to check the approvals again" })
    expect(stale.item).toMatchObject({ disabled: true, description: "Waits for Patronus to check the approvals again" })
    expect(stale.notice).toEqual({ title: "Safe Push of auth waits for Patronus", description: "Waits for Patronus to check the approvals again" })
    const awaiting = presentNextStep(testStep({ kind: "awaiting", number: 1078, groups: ASKED }, { staleReadiness: true, safePush: OWN }), testContext())
    // a quiet step only opens the pull request: it stays
    expect(awaiting.item?.disabled).toBeUndefined()
    const start = testContext({ forStart: true })
    expect(presentNextStep(testStep({ kind: "awaiting", number: 1078, groups: ASKED }, { staleReadiness: true, safePush: OWN }), start).safePushBlocker).toBeNull()
    expect(presentNextStep(testStep({ kind: "pending", fact: "readiness" }, { safePush: OWN }), start).safePushBlocker).toBeNull()
    expect(presentNextStep(testStep({ kind: "pending", fact: "pullRequests" }, { safePush: OWN }), start).safePushBlocker).toBe("Waits for GitHub to list the pull requests")
    expect(presentNextStep(testStep({ kind: "draft", number: 7 }, { safePush: OWN }), start).safePushBlocker).toBe("#7 is a draft: Patronus merges it once it is ready for review")
  })

  it("lays what runs on the row over the step: its own action runs, the others wait, never a quiet step nor another field of the pull request", () => {
    const retargeting = { id: "retarget-pull-request", label: "Retargeting #7 to master", resources: ["pr:7:base"] }
    const retarget = { number: 7, base: "test-user/virtual/core", target: "master" }
    const own = presentNextStep(testStep({ kind: "retarget", number: 7, base: retarget.base }, { retarget }), testContext({ busy: retargeting }))
    expect(own.item).toMatchObject({ running: true, disabled: true, description: "Retargeting #7 to master…" })
    expect(own.retarget).toMatchObject({ running: true, disabled: true })
    expect(own.safePushBlocker).toBe("Retargeting #7 to master…")
    const start = presentNextStep(testStep({ kind: "safePush" }), testContext({ busy: { id: "", label: "Starting the Safe Push" } }))
    expect(start.item).toMatchObject({ disabled: true, description: "Starting the Safe Push…" })
    expect(start.dryRunBlocker).toBe("Starting the Safe Push…")
    const quiet = presentNextStep(testStep({ kind: "awaiting", number: 1078, groups: ASKED }, { safePush: OWN }), testContext({ busy: retargeting }))
    expect(quiet.item?.disabled).toBeUndefined()
    const request = { id: "request-review", label: "Request Review…", onSelect: () => {} }
    const review = presentNextStep(
      testStep({ kind: "requestReview", number: 7, groups: MISSING, noEligible: false }, { safePush: OWN }),
      testContext({ busy: retargeting, actions: testActions([], { requestReview: request }) }),
    )
    expect(review.item?.disabled).toBeUndefined()
    // a reason of the subject outranks what runs
    expect(presentNextStep(testStep({ kind: "settled" }, { safePush: { code: "syncing" } }), testContext({ busy: retargeting })).safePushBlocker).toBe(
      "Wait for the sync to finish",
    )
  })

  it("words the notice of S as a short title naming the subject, a reason of the subject first", () => {
    const held = presentNextStep(testStep({ kind: "awaiting", number: 1078, groups: ASKED }, { safePush: rule(reasonOf("held", 1)) }), testContext())
    expect(held.notice).toEqual({
      title: "Safe Push of auth can't start",
      description: "A Safe Push of auth is running: wait until it merges, or restart it on the current branch",
    })
    const stack = presentNextStep(testStep({ kind: "awaiting", number: 12, groups: ASKED }, { safePush: OWN }), testContext({ subject: "the whole air stack" }))
    expect(stack.notice?.title).toBe("Safe Push of the whole air stack waits for Priya Shah")
  })
})
