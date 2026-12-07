// Next steps as Rust gives them (`NextStep` of the view's `nextSteps`) and the context the page presents them in, for
// the tests of the presenters: a step is data, so a test writes the one row it asks about
import type { EdgeAction, LandingEdge, LandingRefusal, MissingReviewGroup, NextStep, NextStepView, StepFact, StepKind, StepRow } from "@/lib/bindings"
import { landingFixOf } from "@/presenters/landing"
import type { NextStepActions, StepContext } from "@/presenters/next-step"
import { branchSyncStore } from "@/stores/branch-sync"

/** The row of the table each kind is decided in, as Rust names it */
const ROWS: Readonly<Record<StepKind["kind"], StepRow>> = {
  hidden: "noSlot",
  settled: "1",
  pending: "0",
  unavailable: "0",
  needsBranch: "1′",
  afterLanding: "1′",
  withStack: "1′",
  pickRemoteCommits: "1″",
  updateProject: "push′",
  restart: "2",
  robotPullRequest: "3",
  retarget: "5",
  linkStack: "5",
  otherBase: "5′",
  draft: "6",
  createPullRequest: "7",
  changesRequested: "8",
  requestReview: "9",
  awaiting: "10",
  changesRequestedUnjudged: "8′",
  awaitingUnjudged: "10′",
  safePushWhenApproved: "7″",
  personAsked: "9″",
  startsWhenApproved: "10″",
  safePush: "11",
  afterAncestor: "11′",
  pushToBaseline: "push",
  openPullRequest: "pr",
  mergePullRequest: "merge",
  autoMerging: "merge′",
  mergeHeld: "merge″",
}

/**
 * The edge Rust derives of one refusal of the start of its branch (`landing_edges::edges_of`), `extra` over it: of the
 * branch it needs, open, its name and file the evidence
 */
export function testEdge(refusal: LandingRefusal, extra: Partial<LandingEdge> = {}): LandingEdge {
  const needed = refusal.kind === "missingDeclaration" ? refusal.declaredBy : refusal.kind === "danglingReference" ? refusal.fixedBy : null
  const evidence = refusal.kind === "missingDeclaration" || refusal.kind === "danglingReference" ? { names: [refusal.identifier], files: [refusal.file] } : { names: [], files: [] }
  return {
    from: refusal.branch,
    needed: needed === null ? (refusal.kind === "unlandedNeed" ? refusal.needs : "") : needed.branch === "" ? needed.id : needed.branch,
    kind: refusal.kind === "unlandedNeed" ? "declared" : "build",
    state: { kind: "open" },
    ...evidence,
    refusals: 1,
    refuses: [refusal.branch],
    fix: refusal.kind === "lostBinding" ? null : (refusal.fix ?? null),
    ...extra,
    actions: extra.actions ?? testEdgeActions(refusal, extra),
  }
}

/**
 * The actions Rust's builder gives the edge of `refusal` in the state of `extra` (`domain_policy::actions::edge_actions`),
 * as a fixture: none while it waits, the restart of a failed robot, the group of an unassigned commit, the start of a
 * cycle, Land Together and the landing first of a need nothing lands, the unstack of an inherited declared need
 */
function testEdgeActions(refusal: LandingRefusal, extra: Partial<LandingEdge>): EdgeAction[] {
  const state = extra.state ?? { kind: "open" }
  const fix = refusal.kind === "lostBinding" ? null : (refusal.fix ?? null)
  const needed =
    refusal.kind === "unlandedNeed"
      ? refusal.needs
      : refusal.kind === "missingDeclaration"
        ? refusal.declaredBy.branch
        : refusal.kind === "danglingReference"
          ? refusal.fixedBy.branch
          : ""
  switch (state.kind) {
    case "waits":
      return []
    case "neededFailed":
      return [{ kind: "restart", robot: state.robot }]
    case "unassigned":
      return fix?.kind === "moveCommit" ? [{ kind: "group", commit: fix.commit.id, into: fix.into }] : []
    case "cycle":
      return fix?.kind === "start" ? [{ kind: "start", subject: fix.subject }] : []
    case "open":
      if (fix?.kind === "restack") {
        return [
          { kind: "landTogether", branch: fix.branch, onto: fix.onto, forks: false },
          { kind: "landFirst", branch: needed },
        ]
      }
      return fix?.kind === "unstack"
        ? [
            { kind: "unstack", branch: fix.branch, from: fix.from },
            { kind: "landFirst", branch: needed },
          ]
        : [{ kind: "landFirst", branch: needed }]
  }
}

/** The step of `kind`, nothing against its starts, of a lone branch, `extra` over it */
export function testStep(kind: StepKind, extra: Partial<NextStep> = {}): NextStep {
  return {
    row: ROWS[kind.kind],
    kind,
    safePush: null,
    dryRun: null,
    needsReadiness: false,
    staleReadiness: false,
    landed: null,
    retarget: null,
    withoutReview: null,
    lands: 1,
    unlisted: null,
    ...extra,
  }
}

/** The actions of a context: each records its name in `calls` */
export function testActions(calls: string[] = [], extra: Partial<NextStepActions> = {}): NextStepActions {
  const record = (name: string) => () => {
    calls.push(name)
  }
  return {
    openSafePush: record("openSafePush"),
    openPullRequest: record("openPullRequest"),
    retarget: record("retarget"),
    linkStack: record("linkStack"),
    openStackPullRequest: root => calls.push(`openStackPullRequest ${root}`),
    fixLanding: refusal => calls.push(`fixLanding ${landingFixOf(refusal)?.kind ?? "none"}`),
    startSubject: subject => calls.push(`startSubject ${subject.kind === "branch" ? subject.name : `stack:${subject.root}`}`),
    groupCommit: (commitId, into) => calls.push(`groupCommit ${commitId} ${into}`),
    restartRobot: robotId => calls.push(`restartRobot ${robotId}`),
    showLandingEdge: needed => calls.push(`showLandingEdge ${needed}`),
    showBranch: name => calls.push(`showBranch ${name}`),
    copyLoginCommand: record("copyLoginCommand"),
    refreshPatronus: record("refreshPatronus"),
    pickRemoteCommits: record("pickRemoteCommits"),
    push: record("push"),
    updateProject: record("updateProject"),
    restart: null,
    createPullRequest: { id: "create-pull-request", label: "Create Pull Request…", onSelect: record("createPullRequest") },
    requestReview: null,
    ...extra,
  }
}

/** The context of the branch auth, whose robots push into master, nothing running on its row */
export function testContext(extra: Partial<StepContext> = {}): StepContext {
  return { subject: "auth", target: "master", startDescription: null, busy: null, forStart: false, actions: testActions(), ...extra }
}

/** A missing group of code owners: `requested` asked, `needed` approvals still to come */
export function missingGroup(name: string, requested: readonly string[] = [], extra: Partial<MissingReviewGroup> = {}): MissingReviewGroup {
  return {
    name,
    needed: 1,
    approvedBy: [],
    requested: requested.map(fullName => ({ login: fullName.toLowerCase().replace(" ", "."), fullName })),
    suggested: [],
    changesRequestedBy: [],
    ...extra,
  }
}

/** The part of the view of a subject with `step`, its node ready to land, its Status cell the push state */
export function testView(step: NextStep): NextStepView {
  return {
    step,
    node: { kind: "ready", label: { kind: "ready", lands: step.lands }, pending: false, robot: false, shows: null, moveShows: true, ring: false },
    status: { main: null, also: [] },
  }
}

/** The next steps of the view, by subject, as the session sends them (`RepositoryView.nextSteps`) */
export function setNextSteps(steps: Readonly<Record<string, NextStep>>): void {
  branchSyncStore.setState({ nextSteps: Object.fromEntries(Object.entries(steps).map(([subject, step]) => [subject, testView(step)])) })
}

/** "Checking…" of row 0, waiting for `fact`, every Safe Push saying it */
export function pendingStep(fact: StepFact): NextStep {
  return testStep({ kind: "pending", fact }, { safePush: { code: "step" }, ...(fact === "patronus" && { dryRun: { code: "step" } }) })
}
