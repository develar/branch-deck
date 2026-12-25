// @spec openspec/specs/branch/patronus/spec.md
import { describe, expect, it } from "vite-plus/test"
import { internalError } from "@/lib/api-error"
import type { Exit, LandingRefusal, Plan, Reason } from "@/lib/bindings"
import type { LandAsk } from "@/presenters/land"
import { acceptedOf, presentLand } from "@/presenters/land"
import { MISSING_STILLS } from "@/test-support/landing-refusal"

/** The plan of a Safe Push of auth through the API with the default checks: nothing in its way */
function decision(patch: Partial<Plan> = {}): Plan {
  return {
    intent: { kind: "land", subject: { kind: "branch", name: "auth" }, mode: "rebaseAutosquash", profile: { kind: "default" }, withoutApprovals: false },
    fingerprint: "f1",
    alternatives: null,
    blockers: [],
    confirmations: [],
    waits: [],
    effects: [
      { kind: "push", branches: ["auth"], force: false },
      { kind: "startRobot", route: { kind: "api", profile: null } },
    ],
    lands: ["auth"],
    pullRequest: null,
    approvalsSkippedBy: null,
    ...patch,
  }
}

const CLICK: LandAsk = { subject: "auth", via: "click", stepBlocker: null, stepWait: null, withoutReview: false }

const MISSING: LandingRefusal = MISSING_STILLS

describe("presentLand", () => {
  it("starts at once when Rust decided there is nothing to say, and waits for its decision before it", () => {
    expect(presentLand(decision(), CLICK)).toEqual({ kind: "start" })
    expect(presentLand(null, CLICK)).toEqual({ kind: "wait", what: "Reading auth…" })
  })

  it("opens the popover for a key and for each confirmation of the decision: a stack, a profile, a running Safe Push it cancels, one of another subject it keeps running, a review Patronus judges only at the start, a piece of a stack whose pull request is open", () => {
    expect(presentLand(decision(), { ...CLICK, via: "key" })).toEqual({ kind: "confirm", reasons: ["key"] })
    const confirmed = decision({
      confirmations: [
        { kind: "landsMoreThanRow", count: 2 },
        { kind: "nonDefaultProfile", id: "broad" },
        { kind: "cancelsRobot", robotId: "older" },
        { kind: "keepsRobotRunning", reason: { code: "ancestor", landing: { branch: "core", robotId: "r5", wholeStack: false }, mode: "rebaseAutosquash" } },
        { kind: "approvalsJudgedAtStart" },
        { kind: "reviewUnknown", message: "Patronus answered 500" },
        { kind: "dismissesApprovals", number: 7 },
        { kind: "rulesUnknown", number: 7 },
        { kind: "stackPullRequestApprovalsDontCount", number: 12 },
      ],
    })
    expect(presentLand(confirmed, CLICK)).toEqual({ kind: "confirm", reasons: ["stack", "profile", "replaces", "keeps", "review", "dismisses", "rulesUnknown", "wholeStack"] })
  })

  it("lets Start Anyway accept only the confirmations its popover or toast showed: one the plan asks now asks again", () => {
    const cancels = { kind: "cancelsRobot", robotId: "older" } as const
    const profile = { kind: "nonDefaultProfile", id: "broad" } as const
    // planned again, the start asks what was shown, or less: it runs on what was shown
    expect(acceptedOf(decision({ confirmations: [profile] }), [profile, cancels])).toEqual([profile, cancels])
    expect(acceptedOf(decision(), [])).toEqual([])
    // a robot of the branch started meanwhile: the start would cancel it, which nobody saw
    expect(acceptedOf(decision({ confirmations: [profile, cancels] }), [profile])).toBeNull()
    expect(acceptedOf(decision({ confirmations: [{ kind: "cancelsRobot", robotId: "newer" }] }), [cancels])).toBeNull()
  })

  it("opens the popover when the build of what it lands needs a branch outside it: the reason, the fix and Start Anyway before the start", () => {
    const needs = decision({ blockers: [{ code: "landingRefused", refusal: MISSING }] })
    expect(presentLand(needs, CLICK)).toEqual({ kind: "confirm", reasons: ["landing"] })
  })

  it("refuses with the reason of the next step first, the reason every surface says", () => {
    expect(presentLand(decision(), { ...CLICK, stepBlocker: "Wait for the sync to finish" })).toEqual({ kind: "refuse", reason: "Wait for the sync to finish", exits: [] })
    // with the ways out the action of the subject has
    const stepExits: Exit[] = [{ kind: "showBranch", branch: "login" }]
    expect(presentLand(decision(), { ...CLICK, stepBlocker: "Blocked by login", stepExits })).toMatchObject({ kind: "refuse", exits: stepExits })
  })

  it("waits for the fact the next step waits for in its words after what Rust refuses, before its own waits, never refusing with it", () => {
    const step = { ...CLICK, stepWait: "Waits for the answer of Patronus" }
    const waits = { kind: "wait", what: "Waits for the answer of Patronus" }
    expect(presentLand(decision(), step)).toEqual(waits)
    expect(presentLand(decision(), { ...step, via: "key" })).toEqual(waits)
    // no plan yet (it waits for the Patronus view), or a wait of its own: the words of the step, which its slot says too
    expect(presentLand(null, step)).toEqual(waits)
    expect(presentLand(decision({ waits: [{ fact: { kind: "profiles" }, failed: null }] }), step)).toEqual(waits)
    // what the plan refuses, a failed read too, first
    expect(presentLand(decision({ blockers: [{ code: "draft", number: 7 }] }), step)).toMatchObject({
      kind: "refuse",
      reason: "#7 is a draft: Patronus merges it once it is ready for review",
    })
    expect(presentLand(decision({ waits: [{ fact: { kind: "profiles" }, failed: internalError("Patronus is down") }] }), step)).toMatchObject({
      kind: "refuse",
      reason: "Patronus is down",
    })
  })

  it("waits for the facts Rust waits for, each saying what it waits for, and refuses with why a read failed", () => {
    const waiting = (fact: Plan["waits"][number]["fact"]) => presentLand(decision({ waits: [{ fact, failed: null }] }), CLICK)
    expect(waiting({ kind: "remote" })).toEqual({ kind: "wait", what: "Checking auth…" })
    expect(waiting({ kind: "profiles" })).toEqual({ kind: "wait", what: "Asking Patronus for the merge profiles…" })
    expect(waiting({ kind: "pullRequests" })).toEqual({ kind: "wait", what: "Checking the code-owner review…" })
    expect(waiting({ kind: "readiness" })).toEqual({ kind: "wait", what: "Checking the code-owner review…" })
    expect(waiting({ kind: "rules", number: 7 })).toEqual({ kind: "wait", what: "Checking whether the push keeps the approvals of #7…" })
    expect(waiting({ kind: "landingNeeds" })).toEqual({ kind: "wait", what: "Checking what auth needs to land…" })
    // the subject first, then the profiles
    expect(
      presentLand(
        decision({
          waits: [
            { fact: { kind: "profiles" }, failed: null },
            { fact: { kind: "remote" }, failed: null },
          ],
        }),
        CLICK,
      ),
    ).toEqual({
      kind: "wait",
      what: "Checking auth…",
    })
    const failed = decision({ waits: [{ fact: { kind: "profiles" }, failed: { ...internalError("Patronus answered 502"), code: "patronus_error" } }] })
    expect(presentLand(failed, CLICK)).toEqual({ kind: "refuse", reason: "Patronus answered 502", exits: [], retries: { kind: "profiles" } })
  })

  it("refuses with the words of the first blocker and the ways out Rust names for it, none where nothing here helps", () => {
    const refused = (reason: Reason, exits: Exit[]) => presentLand(decision({ blockers: [reason], exits: [exits], waits: [{ fact: { kind: "readiness" }, failed: null }] }), CLICK)
    expect(refused({ code: "unprotected", target: "master" }, [])).toEqual({ kind: "refuse", reason: "Patronus does not push into master", exits: [] })
    expect(refused({ code: "draft", number: 7 }, [{ kind: "openPullRequest", number: 7 }])).toEqual({
      kind: "refuse",
      reason: "#7 is a draft: Patronus merges it once it is ready for review",
      exits: [{ kind: "openPullRequest", number: 7 }],
    })
    expect(refused({ code: "dismissesApprovals", number: 7, target: "master" }, [{ kind: "pushAlone" }])).toEqual({
      kind: "refuse",
      reason: "The push dismisses the approvals of #7: push first, then ask for the review again",
      exits: [{ kind: "pushAlone" }],
    })
    // the ways out are of the blocker it says, not of the first one
    const needs: Reason = { code: "landingRefused", refusal: MISSING }
    const second = decision({ blockers: [needs, { code: "draft", number: 7 }], exits: [[], [{ kind: "openPullRequest", number: 7 }]] })
    expect(presentLand(second, CLICK)).toMatchObject({ exits: [{ kind: "openPullRequest", number: 7 }] })
    // a refusal of the landing gate beside another blocker: the other refuses
    expect(
      presentLand(
        decision({
          blockers: [
            { code: "landingRefused", refusal: MISSING },
            { code: "unprotected", target: "master" },
          ],
        }),
        CLICK,
      ),
    ).toMatchObject({ kind: "refuse" })
  })

  it("offers the replace of the remote commits its push drops when nothing else refuses it, each remote branch named, and says first what a replace would not lift", () => {
    const stack: Reason = { code: "dropsRemote", subject: { kind: "wholeStack", root: "air" }, behind: 3 }
    const branch: Reason = { code: "dropsRemote", subject: { kind: "branch", name: "auth" }, behind: 1 }
    expect(presentLand(decision({ blockers: [stack] }), CLICK)).toEqual({
      kind: "refuse",
      reason: "The remote branch of the whole air stack has 3 commits that the stack lacks: a push drops them",
      exits: [],
      replaces: [{ key: "stack:air", commits: 3 }],
    })
    // the landing gate beside it: Replace and Start Anyway lifts both
    expect(presentLand(decision({ blockers: [branch, { code: "landingRefused", refusal: MISSING }] }), CLICK)).toMatchObject({ replaces: [{ key: "auth", commits: 1 }] })
    expect(presentLand(decision({ blockers: [branch, { code: "unprotected", target: "master" }] }), CLICK)).toEqual({
      kind: "refuse",
      reason: "Patronus does not push into master",
      exits: [],
    })
  })

  it("lets a start without review wait for its profile, and confirm the one that skips the review", () => {
    const without = { ...CLICK, withoutReview: true }
    const route = (profile: Extract<Plan["effects"][number], { kind: "startRobot" }>["route"]) =>
      decision({ confirmations: [{ kind: "withoutApprovals" }], effects: [{ kind: "startRobot", route: profile }], approvalsSkippedBy: "withoutApprovals" })
    expect(presentLand(route({ kind: "api", profile: null }), without)).toEqual({ kind: "choose", reason: "Choose the profile that skips the code-owner review" })
    const chosen = route({ kind: "api", profile: { id: "broad", name: "BROAD", description: null, allowedPushModes: [], skipsReview: true } })
    expect(presentLand(chosen, without)).toEqual({ kind: "confirm", reasons: ["bypass"] })
    // the approvals not known yet (GitHub doesn't list the pull requests): it is still the start without review
    expect(presentLand(decision({ confirmations: [{ kind: "approvalsJudgedAtStart" }] }), without)).toEqual({
      kind: "choose",
      reason: "Choose the profile that skips the code-owner review",
    })
  })
})
