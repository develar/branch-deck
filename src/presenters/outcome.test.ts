// @spec openspec/specs/branch/patronus/spec.md
import { describe, expect, it } from "vite-plus/test"
import type { ApiError, EffectRecord, LandResult, Outcome, PatronusRobot, Plan, UpdateCheck } from "@/lib/bindings"
import { landingFixOf } from "@/presenters/landing"
import { describeFollowingUpdate, presentAlwaysFor, presentLandOutcome, presentLandRefusal } from "@/presenters/outcome"
import { MISSING_STILLS } from "@/test-support/landing-refusal"

/** A Safe Push of auth started now */
const ROBOT: PatronusRobot = {
  id: "started-1",
  name: "Safe Push of auth",
  status: "running",
  pushMode: "rebaseAutosquash",
  branchName: "auth",
  stackRoot: null,
  sourceRevision: "a1",
  targetBranch: "master",
  startTime: 1704189600,
  finishTime: null,
  cancellationReason: null,
  url: "https://patronus/robot/started-1",
  pullRequest: null,
  profile: null,
}

/** The plan of a Safe Push of auth that cancels `older`, pushes auth and starts with the profile Large Scale Change */
const PLAN: Plan = {
  intent: { kind: "land", subject: { kind: "branch", name: "auth" }, mode: "rebaseAutosquash", profile: { kind: "default" } },
  fingerprint: "f1",
  lands: ["auth"],
  effects: [
    { kind: "cancelRobot", robotId: "older" },
    { kind: "push", branches: ["auth"], force: false },
    {
      kind: "startRobot",
      route: { kind: "api", profile: { id: "lsc", name: "Large Scale Change", description: null, allowedPushModes: [], skipsReview: null } },
    },
  ],
  confirmations: [],
  blockers: [],
  waits: [],
  alternatives: null,
  pullRequest: null,
  approvalsSkippedBy: null,
}

function apiError(code: ApiError["code"], message: string, details: ApiError["details"] = null): ApiError {
  return { code, message, details, retry: "no", operation_id: null }
}

/** The outcome of `PLAN` with the statuses of its three effects and what they answered */
function outcome(statuses: EffectRecord["status"][], result: Partial<LandResult> = {}): Outcome {
  return {
    op: "op-1",
    effects: PLAN.effects.map((effect, index) => ({ effect, status: statuses[index] ?? { kind: "skipped", reason: null } })),
    newsKey: { kind: "robotSubject", subject: "auth", mode: "rebaseAutosquash" },
    versionAfter: null,
    undo: null,
    result: { kind: "land", robot: null, canceled: null, comment: null, notes: [], lost: null, ...result },
    stats: { gitProcesses: {}, httpRequests: 0, millis: 1 },
  }
}

const DONE = { kind: "done" } as const

describe("presentLandOutcome", () => {
  it("says the robot it started with the profile of its plan, and the checks that ran on the last fetched target", () => {
    const notes: LandResult["notes"] = [{ kind: "targetFetchFailed", target: "origin/master", error: "Could not resolve host" }]
    expect(presentLandOutcome(outcome([DONE, DONE, DONE], { robot: ROBOT, notes }), PLAN.intent, "auth")).toEqual({
      kind: "started",
      title: "Safe Push started",
      description: "auth → master · profile Large Scale Change. The fetch of origin/master failed, so the check used the last fetched origin/master: Could not resolve host",
      robot: ROBOT,
    })
  })

  it("says a comment Patronus accepted whose robot it lists not yet, and a comment it never answered as a start not known yet that opens it", () => {
    const comment = { number: 7, url: "https://github.com/acme/monorepo/pull/7#issuecomment-1", accepted: true }
    expect(presentLandOutcome(outcome([DONE, DONE, DONE], { comment }), PLAN.intent, "auth")).toEqual({
      kind: "commented",
      title: "Safe Push started",
      description: "Patronus accepted the comment on #7: the robot shows once Patronus lists it",
      number: 7,
      url: comment.url,
    })
    const silent = presentLandOutcome(outcome([DONE, DONE, { kind: "unknown" }], { comment: { ...comment, accepted: false } }), PLAN.intent, "auth")
    expect(silent).toEqual({
      kind: "unknown",
      title: "Cannot tell whether the Safe Push of auth started",
      description: "Patronus did not answer the comment on #7 within a minute. It holds auth until Patronus lists its robot, or until Forget This Start on the row",
      url: comment.url,
    })
  })

  it("says a start whose answer was lost as not known yet, with why", () => {
    const lost = apiError("patronus_error", "The connection to Patronus broke off before its answer")
    expect(presentLandOutcome(outcome([DONE, DONE, { kind: "unknown" }], { lost }), PLAN.intent, "auth")).toEqual({
      kind: "unknown",
      title: "Cannot tell whether the Safe Push of auth started",
      description: "The connection to Patronus broke off before its answer. It holds auth until Patronus lists its robot, or until Forget This Start on the row",
      url: null,
    })
  })

  it("offers the start again when the facts changed after the push, naming the robot it canceled; a failed effect says its error", () => {
    const changed = apiError("plan_changed", "auth changed after the push: no robot started")
    const older = { ...ROBOT, id: "older", status: "canceling" as const }
    expect(presentLandOutcome(outcome([DONE, DONE, { kind: "skipped", reason: changed }], { canceled: older }), PLAN.intent, "auth")).toEqual({
      kind: "failed",
      title: "Cannot start the Safe Push of auth",
      description: "auth changed after the push: no robot started; the Safe Push it replaced was canceled and the push stays",
      error: changed,
      again: true,
      canceled: older,
    })
    const refused = apiError("push_refused", "The remote refused the push: pre-receive hook declined")
    expect(presentLandOutcome(outcome([DONE, { kind: "failed", error: refused }]), PLAN.intent, "auth")).toMatchObject({
      kind: "failed",
      description: "The remote refused the push: pre-receive hook declined",
      error: refused,
      again: false,
    })
    const stopped = presentLandOutcome(outcome([DONE, DONE, { kind: "skipped", reason: apiError("canceled", "stopped") }]), PLAN.intent, "auth")
    expect(stopped).toEqual({ kind: "stopped", title: "Canceled the Safe Push of auth before its robot started", description: "The push stays" })
  })

  it("says what a canceled start did before it stopped: nothing, or the robot it replaced canceled and the push, of any plan", () => {
    const stop = { kind: "skipped", reason: apiError("canceled", "The start was stopped before this effect") } as const
    const title = "Canceled the Safe Push of auth before its robot started"
    expect(presentLandOutcome(outcome([stop, stop, stop]), PLAN.intent, "auth")).toEqual({ kind: "stopped", title, description: "Nothing was pushed or started" })
    const older = { ...ROBOT, id: "older", status: "canceling" as const }
    expect(presentLandOutcome(outcome([DONE, DONE, stop], { canceled: older }), PLAN.intent, "auth")).toEqual({
      kind: "stopped",
      title,
      description: "The Safe Push it replaced was canceled and the push stays",
    })
    // a start that opens the pull request instead of a robot (`createPullRequest`) has no startRobot to skip
    const opening: Outcome = {
      ...outcome([]),
      effects: [
        { effect: { kind: "push", branches: ["auth"], force: false }, status: DONE },
        { effect: { kind: "createPullRequest", base: null }, status: stop },
      ],
    }
    expect(presentLandOutcome(opening, PLAN.intent, "auth")).toMatchObject({ kind: "stopped", description: "The push stays" })
  })
})

describe("Safe Push When Approved", () => {
  /** The outcome of an opt-in mark of the pull request auth opens, with the groups "Always for" names (`alwaysFor`) */
  function marked(alwaysFor: { groups: string[]; value: string } | null): Outcome {
    const effects: Plan["effects"] = [
      { kind: "push", branches: ["auth"], force: false },
      { kind: "createPullRequest", base: null },
      { kind: "armPullRequest", scope: "any", ...(alwaysFor !== null && { alwaysFor }) },
    ]
    return { ...outcome([]), effects: effects.map(effect => ({ effect, status: DONE })) }
  }

  it("says the mark it made, and the groups an opt-in waits for that the user didn't name, which Always for names", () => {
    expect(presentLandOutcome(marked({ groups: ["Air Plugin"], value: "IJPL, Air Plugin" }), PLAN.intent, "auth")).toEqual({
      kind: "armed",
      title: "Safe Push When Approved",
      description: "Opened the pull request: the Safe Push of auth starts by itself once a new approval of its head arrives",
      alwaysFor: { groups: ["Air Plugin"], value: "IJPL, Air Plugin" },
    })
    expect(presentLandOutcome(marked(null), PLAN.intent, "auth")).toMatchObject({ kind: "armed", alwaysFor: null })
    expect(presentAlwaysFor(["Air Plugin"], "idea-1")).toEqual({
      label: "Always for Air Plugin",
      title: "Air Plugin starts Safe Push by itself",
      description: "In idea-1, a Safe Push that waits only for Air Plugin marks its pull request and starts once approved (Settings → Landing)",
    })
    expect(presentAlwaysFor(["Air Plugin", "IJPL"], "idea-1").title).toBe("Air Plugin and IJPL start Safe Push by itself")
  })
})

describe("presentLandRefusal", () => {
  const MISSING = MISSING_STILLS

  it("offers the fix and Start Anyway of the landing gate, Update Project of a conflict with the target, the start again of a changed plan", () => {
    const landing = apiError("missing_declaration", "Nothing was pushed or started: …", { type: "landing", refusals: [MISSING] })
    expect(presentLandRefusal(landing, "rebaseAutosquash", "the whole lane-run stack")).toEqual({
      kind: "landing",
      title: "Cannot start the Safe Push of the whole lane-run stack",
      reason:
        "“Show each scenario” of lane-run uses Stills (lane/src/BuildLog.kt:3), which “Name lossy stills” of stills-codec adds: git merges it, but the build of the whole lane-run stack fails. Stack lane-run on stills-codec to land it too.",
      fix: landingFixOf(MISSING),
      anyway: { allowDangling: false, allowMissing: true, allowUnlanded: false },
      refusals: [MISSING],
    })
    const conflict = apiError("target_conflict", "Nothing was pushed or started: auth conflicts with the newest target in a.txt")
    expect(presentLandRefusal(conflict, "dryRun", "auth")).toEqual({ kind: "target", title: "Cannot start the Dry Run of auth", error: conflict })
    const changed = apiError("plan_changed", "a.txt moved since the plan")
    expect(presentLandRefusal(changed, "rebaseAutosquash", "auth")).toMatchObject({ kind: "changed", error: changed })
    expect(presentLandRefusal(apiError("canceled", "stopped"), "rebaseAutosquash", "auth")).toEqual({
      kind: "stopped",
      title: "Canceled the Safe Push of auth before it started",
      description: "Nothing was pushed or started",
    })
    const parked = apiError("parked", "Nothing was pushed or started: auth is parked")
    expect(presentLandRefusal(parked, "rebaseAutosquash", "auth")).toEqual({ kind: "error", title: "Cannot start the Safe Push of auth", error: parked })
  })
})

describe("a push into the target", () => {
  const PUSH = { kind: "pushBaseline", subject: { kind: "branch", name: "auth" }, tip: "t1", remote: "origin", target: "master" } as const
  const pushed = (status: EffectRecord["status"]): Pick<Outcome, "effects" | "result"> => ({
    effects: [{ effect: PUSH, status }],
    result: { kind: "land", robot: null, canceled: null, comment: null, notes: [], lost: null },
  })

  it("says what GitHub merged, an auto-merge it waits with, and its refusal in its words", () => {
    const of = (kind: "mergePullRequest" | "enableAutoMerge", status: EffectRecord["status"]): Pick<Outcome, "effects" | "result"> => ({
      effects: [{ effect: { kind, subject: { kind: "branch", name: "auth" }, number: 7, method: "rebase", head: "a1", target: "master" }, status }],
      result: { kind: "land", robot: null, canceled: null, comment: null, notes: [], lost: null },
    })
    expect(presentLandOutcome(of("mergePullRequest", DONE), PLAN.intent, "auth", 3)).toEqual({
      kind: "pushed",
      title: "Merged #7 of auth into master · 3 commits",
      description: "GitHub merged it by rebase",
    })
    expect(presentLandOutcome(of("enableAutoMerge", DONE), PLAN.intent, "auth")).toEqual({
      kind: "autoMerge",
      title: "Auto-Merge of #7 is on",
      description: "GitHub merges it into master by rebase once its checks pass",
      number: 7,
    })
    const refused = apiError("not_mergeable", "Cannot merge #7: GitHub refused it for #7: Pull request is not mergeable")
    expect(presentLandOutcome(of("mergePullRequest", { kind: "failed", error: refused }), PLAN.intent, "auth")).toMatchObject({
      kind: "failed",
      title: "Cannot merge #7 of auth",
      description: refused.message,
    })
  })

  it("says what it pushed, a target that moved, the words of the server that refused it, and the push again of a plan that changed", () => {
    expect(presentLandOutcome(pushed(DONE), PLAN.intent, "auth", 3)).toEqual({
      kind: "pushed",
      title: "Pushed auth into master · 3 commits",
      description: "It landed without a robot and without the CI of a pull request",
    })
    const moved = apiError("baseline_moved", "master moved since the copy was built on it: nothing was pushed")
    expect(presentLandOutcome(pushed({ kind: "failed", error: moved }), PLAN.intent, "auth")).toEqual({
      kind: "moved",
      title: "master moved: auth is rebuilt on the new commits",
      description: moved.message,
    })
    const refused = apiError("baseline_refused", "The server refused the push into master: remote: master is protected")
    expect(presentLandOutcome(pushed({ kind: "failed", error: refused }), PLAN.intent, "auth")).toMatchObject({
      kind: "failed",
      title: "Cannot push auth into master",
      description: refused.message,
      again: false,
    })
    const changed = apiError("plan_changed", "auth moved since the plan")
    expect(presentLandOutcome(pushed({ kind: "skipped", reason: changed }), PLAN.intent, "auth")).toMatchObject({
      kind: "failed",
      title: "Cannot push auth into master",
      again: true,
    })
    expect(presentLandRefusal(changed, "rebaseAutosquash", "auth", {}, "master")).toEqual({ kind: "changed", title: "Cannot push auth into master", error: changed })
  })

  it("says the update that follows it: running, what it did, or Update Project where it did not move the branch", () => {
    const check: UpdateCheck = { branch: "main", upstream: "origin/master", head: "h1", upstreamHead: "u1", base: "b1", state: { status: "upToDate" }, fetchedAt: null }
    expect(describeFollowingUpdate({ kind: "running" })).toEqual({ description: "Rebuilding on the new master…", offersUpdate: false })
    expect(describeFollowingUpdate({ kind: "ended", result: { check, applied: null, landed: [] } })).toEqual({
      description: "main is up to date with origin/master",
      offersUpdate: false,
    })
    const blocked = { ...check, state: { status: "blocked" as const, paths: ["a.txt"], pathCount: 1 } }
    expect(describeFollowingUpdate({ kind: "ended", result: { check: blocked, applied: null, landed: [] } })).toEqual({
      description: "Local changes stand in the way of the update of main: Update Project names them",
      offersUpdate: true,
    })
    expect(describeFollowingUpdate({ kind: "failed", error: null })).toEqual({ description: "Update Project drops the pushed commits from the branch", offersUpdate: true })
    expect(describeFollowingUpdate({ kind: "failed", error: apiError("locked", "bd holds the lock") })).toEqual({
      description: "Cannot update the project: bd holds the lock",
      offersUpdate: true,
    })
  })
})
