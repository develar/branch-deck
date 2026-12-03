// The page's side of a session on the fake sessions of the backend (`src/test-support/fake-sessions.ts`): the store
// applies the patches of the session it subscribed to, and asks a sync of it
import { afterEach, beforeEach, describe, expect, it, vi } from "vite-plus/test"
import { internalError } from "@/lib/api-error"
import type { AuthStatus, AutosquashPlan, Fact, News, RepositoryLink, RunningOperation, StackBranchUpdate, TableChanges, Version } from "@/lib/bindings"
import { toRemoteStatus } from "@/lib/remote-status"
import { resetDemand } from "@/model/demand"
import { applyViewPatch } from "@/model/patch"
import {
  adoptCachedModel,
  closeSession,
  followUndo,
  onSessionFacts,
  openSession,
  requestSessionSync,
  resubscribeSession,
  setSessionWindowFocus,
  whenSessionReady,
  whenSessionViewAt,
} from "@/model/store"
import { authStore } from "@/stores/auth"
import { branchSyncStore, getBranch, getStackBranch, whenSynced } from "@/stores/branch-sync"
import { getSelectedBranches, selectBranches } from "@/stores/commit-move"
import { emptyView, fakeCommit, fakeHead, fakeRemoteStatus, fakeSessions, grouping, OCTOCAT_AUTH } from "@/test-support/fake-sessions"

const { toasts, archived, syncRecords, answers } = vi.hoisted(() => ({
  toasts: [] as { type?: string; title: string; description?: string }[],
  /** What the store told the repository store of each subscription (`setSessionAnswer`): its prefix, or its failure */
  answers: [] as { prefix: string | null; failure: { code: string } | null }[],
  /** Each `updateFromArchivedNames` of the archived branches: the names, and the ones marked new */
  archived: { names: [] as [readonly string[], readonly string[]][] },
  /** What each sync that ended recorded of its repository (`repositoryState`): the durations of a sync the window asked */
  syncRecords: [] as { path: string; record: unknown }[],
}))

vi.mock("@tauri-apps/api/core", () => import("@/test-support/channel-mock"))
vi.mock("@/lib/bindings", async () => ({ commands: (await import("@/test-support/fake-sessions")).sessionCommands() }))
vi.mock("@/lib/toast-message", () => ({ showToast: (toast: { type?: string; title: string; description?: string }) => toasts.push(toast) }))
vi.mock("@/stores/repository", () => ({
  getSelectedProject: () => ({ path: "/repo" }),
  getSelectedRepositoryPath: () => "/repo",
  setSessionAnswer: (prefix: string | null, failure: { code: string } | null) => {
    const last = answers.at(-1)
    if (last?.prefix !== prefix || last.failure !== failure) {
      answers.push({ prefix, failure })
    }
  },
}))
vi.mock("@/stores/settings/repositorySettings", () => ({ updateProject: () => {} }))
vi.mock("@/stores/settings/repositoryState", () => ({
  updateRepositoryState: (path: string, update: (state: object) => unknown) => syncRecords.push({ path, record: update({}) }),
  // the repository state is what the syncs of the test recorded
  getRepositoryState: (path: string) => syncRecords.findLast(it => it.path === path)?.record,
}))
vi.mock("@/stores/landed", () => ({ setLandedStatus: () => {} }))
vi.mock("@/stores/unapplied-branches", () => ({ setUnappliedBranches: () => {}, resetUnappliedBranches: () => {} }))
// the archived branches of the page as they are, each placement of their names recorded
vi.mock("@/stores/archived-branches", async importOriginal => {
  const actual = await importOriginal<typeof import("@/stores/archived-branches")>()
  return {
    ...actual,
    updateFromArchivedNames: (names: string[], marked: string[]) => {
      archived.names.push([names, marked])
      actual.updateFromArchivedNames(names, marked)
    },
  }
})

/** The window subscribed to the session of `repositoryPath`, its view in the store */
async function open(repositoryPath = "/repo"): Promise<void> {
  openSession(repositoryPath)
  await whenSessionReady()
}

/** Sends `changes` as a patch of the session of /repo and waits until the store holds its version */
async function send(changes: TableChanges, repositoryPath = "/repo"): Promise<Version> {
  const { next } = fakeSessions.send(repositoryPath, changes)
  await vi.waitFor(() => expect(branchSyncStore.getState().viewVersion).toEqual(next))
  return next
}

/** The sync request the session got last, once it reached it */
async function nextSync(count: number) {
  await vi.waitFor(() => expect(fakeSessions.syncs).toHaveLength(count))
  return fakeSessions.syncs[count - 1]!
}

const running: TableChanges = { sync: { kind: "running", step: "grouping" } }

/** The window subscribed to the session of /repo, whose news number under the line 7: the ids of the news it tells */
async function openTellingNews(): Promise<{ told: number[]; stop: () => void }> {
  const told: number[] = []
  const stop = onSessionFacts((_path, _view, _changes, news) => told.push(...news.map(item => item.id)))
  fakeSessions.reopen("/repo", { ...emptyView(), newsLine: 7 })
  await open()
  return { told, stop }
}

/** The news `id`: the robot `robotId` failed */
function failed(id: number, robotId: string): News {
  return { id, event: { kind: "robotFailed", robotId, needsReview: false } }
}
const idle: TableChanges = { sync: { kind: "idle" } }

beforeEach(() => {
  fakeSessions.reset()
  branchSyncStore.setState(branchSyncStore.getInitialState(), true)
  toasts.length = 0
  archived.names.length = 0
  syncRecords.length = 0
  answers.length = 0
  // what the page of a window keeps over a reload (the end of a run of its seed)
  sessionStorage.clear()
})

// a request left waiting would hold the tests after it
afterEach(async () => {
  for (const sync of fakeSessions.syncs) {
    sync.answer()
  }
  closeSession()
  resetDemand()
  await whenSynced()
})

describe("the view of the session", () => {
  it("names only the repository: the session resolves the prefix, and a sync waits for no load of the page", async () => {
    await open()
    const synced = requestSessionSync("manual")
    const sync = await nextSync(1)
    expect(fakeSessions.subscribeCalls).toEqual([{ repositoryPath: "/repo" }])
    expect(sync.params).toEqual({ repositoryPath: "/repo", reason: "manual" })
    await send(grouping("a", "b"))
    sync.answer()
    await synced
    expect(branchSyncStore.getState()).toMatchObject({ branchOrder: ["a", "b"], syncError: null, syncedRepositoryPath: "/repo" })
  })

  it("says the repository was synced before as its session does: by the view of one synced by the app or by brd, by the patch of the first table", async () => {
    // a session that never synced: the first sync is the user's (the Ready to Sync card)
    await open()
    expect(branchSyncStore.getState().syncedBefore).toBe(false)
    await send(grouping("a"))
    expect(branchSyncStore.getState().syncedBefore).toBe(true)
    closeSession()
    expect(branchSyncStore.getState().syncedBefore).toBe(false)

    // a worktree a sync of `brd` marked: its session syncs of itself from its first view, whatever the page recorded
    fakeSessions.views.set("/other", { ...emptyView(), synced: true })
    await open("/other")
    expect(branchSyncStore.getState().syncedBefore).toBe(true)
  })

  it("keeps the linked repositories of its header and reuses their list when they do not change", async () => {
    const link: RepositoryLink = { name: "ci", path: "/work/ci", role: "companion", problem: null }
    const view = emptyView()
    fakeSessions.views.set("/repo", { ...view, header: { ...view.header, companions: [link] } })
    await open()

    const shown = branchSyncStore.getState().companions
    expect(shown).toEqual([link])
    const nextHeader = { ...view.header, companions: [{ ...link }] }
    await send({ header: nextHeader })
    expect(branchSyncStore.getState().companions).toBe(shown)

    closeSession()
    expect(branchSyncStore.getState().companions).toEqual([])
  })

  it("puts the fact auth of its session into the status of the sign-ins of the window, from its first view and from each patch of it", async () => {
    const status = OCTOCAT_AUTH
    const auth: Fact<AuthStatus> = { value: status, state: { kind: "fresh" }, seq: 1, observedAt: 1 }
    authStore.setState({ status: null, readError: null })
    fakeSessions.views.set("/repo", { ...emptyView(), facts: { ...emptyView().facts, auth } })
    await open()
    expect(authStore.getState()).toMatchObject({ status, readError: null })
    // a patch of another fact leaves it; a failed read of it says why, the last status kept
    await send({ facts: { pullRequests: null } })
    expect(authStore.getState()).toMatchObject({ status, readError: null })
    await send({ facts: { auth: { ...auth, state: { kind: "stale", reason: internalError("the keychain is locked") }, seq: 2 } } })
    expect(authStore.getState()).toMatchObject({ status, readError: "the keychain is locked" })
  })

  it("takes the snapshot when a patch of another epoch comes: the session was opened again", async () => {
    await open()
    await send(grouping("a"))
    // the session went away while idle and opened again: its patches start on a new epoch
    fakeSessions.reopen("/repo", { ...emptyView({ epoch: 2, seq: 0 }), order: ["c"] })
    fakeSessions.send("/repo", grouping("c"))
    await vi.waitFor(() => expect(branchSyncStore.getState().viewVersion).toEqual({ epoch: 2, seq: 1 }))
    expect(fakeSessions.snapshotCalls).toEqual(["/repo"])
    expect(branchSyncStore.getState().branchOrder).toEqual(["c"])
    expect(getBranch("a")).toBeUndefined()
  })

  it("takes the view of a session opened anew by its snapshot, from the patch into its epoch, and forgets the rows it held: a branch of the same name is not selected", async () => {
    await open()
    const held = await send(grouping("a"))
    const record = getBranch("a")
    selectBranches("a", "only", ["a"])
    expect(getSelectedBranches()).toEqual(["a"])
    // a slot of a lease pool leased again: the session opened anew in a new epoch, and its patch goes from the version
    // the window holds into that epoch, with no change, as no view applies it
    const next: Version = { epoch: 2, seq: 1 }
    fakeSessions.reopen("/repo", applyViewPatch(emptyView({ epoch: 2, seq: 0 }), { base: { epoch: 2, seq: 0 }, next, changes: grouping("a") }))
    fakeSessions.deliver("/repo", { base: held, next, changes: {} })
    await vi.waitFor(() => expect(branchSyncStore.getState().viewVersion).toEqual(next))
    expect(fakeSessions.snapshotCalls).toEqual(["/repo"])
    expect(branchSyncStore.getState().branchOrder).toEqual(["a"])
    expect(getBranch("a")).not.toBe(record)
    expect(getSelectedBranches()).toEqual([])
  })

  it("tells the news of a session opened anew in place that came while it read its view: the session numbers them on under its line, so none is lost or told twice", async () => {
    const { told, stop } = await openTellingNews()
    const held = await send({ news: [failed(1, "a")] })
    // a slot of a lease pool leased again: the robot of the new lease failed before the window read its view
    const next: Version = { epoch: 2, seq: 1 }
    fakeSessions.reopen("/repo", { ...emptyView(next), newsLine: 7, news: [failed(2, "b")] })
    fakeSessions.deliver("/repo", { base: held, next: { epoch: 2, seq: 0 }, changes: {} })
    await vi.waitFor(() => expect(branchSyncStore.getState().viewVersion).toEqual(next))
    await send({ news: [failed(3, "c")] })
    stop()
    expect(told).toEqual([1, 2, 3])
  })

  it("tells none of the news of a view read anew that it told before, and none of a view of another numbering: the session of another prefix", async () => {
    const { told, stop } = await openTellingNews()
    await send({ news: [failed(1, "a")] })
    // a patch the window missed, which brought the news 2
    fakeSessions.views.set("/repo", { ...fakeSessions.view("/repo"), version: { epoch: 1, seq: 3 }, news: [failed(1, "a"), failed(2, "b")] })
    const gap = fakeSessions.send("/repo", {})
    await vi.waitFor(() => expect(branchSyncStore.getState().viewVersion).toEqual(gap.next))
    expect(told).toEqual([1, 2])
    // another session: its news were told before the window came
    const other: Version = { epoch: 5, seq: 9 }
    fakeSessions.reopen("/repo", { ...emptyView(other), newsLine: 3, news: [failed(1, "a"), failed(4, "d")] })
    fakeSessions.deliver("/repo", { base: gap.next, next: { epoch: 5, seq: 0 }, changes: {} })
    await vi.waitFor(() => expect(branchSyncStore.getState().viewVersion).toEqual(other))
    await send({ news: [failed(5, "e")] })
    stop()
    expect(told).toEqual([1, 2, 5])
  })

  it("takes the snapshot when the base of a patch is missing, and drops a patch the snapshot already has", async () => {
    await open()
    const first = fakeSessions.send("/repo", grouping("a"))
    await vi.waitFor(() => expect(branchSyncStore.getState().viewVersion).toEqual(first.next))
    // a patch the window missed: the next one is on a base it doesn't have
    fakeSessions.views.set("/repo", { ...fakeSessions.view("/repo"), version: { epoch: 1, seq: 2 } })
    const gap = fakeSessions.send("/repo", { ...grouping("a", "b"), sync: idle.sync })
    await vi.waitFor(() => expect(branchSyncStore.getState().viewVersion).toEqual(gap.next))
    expect(fakeSessions.snapshotCalls).toEqual(["/repo"])
    expect(branchSyncStore.getState().branchOrder).toEqual(["a", "b"])
    // delivered again (a late copy): the view already has it
    fakeSessions.deliver("/repo", first)
    expect(branchSyncStore.getState().viewVersion).toEqual(gap.next)
    expect(fakeSessions.snapshotCalls).toHaveLength(1)
  })

  it("keeps the patches that come before the subscription answered, and applies them on its view", async () => {
    fakeSessions.holdSubscriptions = true
    openSession("/repo")
    await vi.waitFor(() => expect(fakeSessions.subscriptions).toHaveLength(1))
    // the view at the subscription is before this patch: the channel delivers it before the answer
    const patch = fakeSessions.send("/repo", grouping("a"))
    expect(branchSyncStore.getState().viewVersion).toBeNull()
    fakeSessions.releaseSubscriptions()
    await whenSessionReady()
    expect(branchSyncStore.getState().viewVersion).toEqual(patch.next)
    expect(branchSyncStore.getState().branchOrder).toEqual(["a"])
    expect(fakeSessions.snapshotCalls).toEqual([])
  })

  it("subscribes again when the snapshot finds the session gone, keeping the table until the new view comes", async () => {
    await open()
    await send(grouping("a"))
    // the session closed (its worktree went away) and opened again
    fakeSessions.snapshotAnswer = null
    fakeSessions.reopen("/repo", { ...emptyView({ epoch: 2, seq: 0 }), order: ["c"] })
    fakeSessions.holdSubscriptions = true
    fakeSessions.deliver("/repo", { base: { epoch: 2, seq: 0 }, next: { epoch: 2, seq: 1 }, changes: idle })
    await vi.waitFor(() => expect(fakeSessions.subscribeCalls).toHaveLength(2))
    expect(branchSyncStore.getState().branchOrder).toEqual(["a"])
    fakeSessions.releaseSubscriptions()
    await whenSessionReady()
    expect(branchSyncStore.getState().branchOrder).toEqual(["c"])
  })

  it("forgets the table of the session it leaves: a late patch of it reaches nothing", async () => {
    await open()
    await send(grouping("a"))
    openSession("/other")
    await whenSessionReady()
    expect(branchSyncStore.getState().branchOrder).toEqual([])
    expect(fakeSessions.subscriptions.map(it => it.repositoryPath)).toEqual(["/other"])
    fakeSessions.send("/repo", grouping("a", "b"))
    expect(branchSyncStore.getState().branchOrder).toEqual([])
  })

  it("follows the Undo the session offers of a rewrite: withdrawn once a patch takes it back, by no view of another repository", async () => {
    await open()
    const shown = await send({ undo: "op1" })
    // the outcome of the rewrite answered the version of the view that has its offer
    const withdrawn = vi.fn()
    const stop = followUndo("/repo", { op: "op1", versionAfter: shown }, withdrawn)
    await send(grouping("a"))
    expect(withdrawn).not.toHaveBeenCalled()
    // the next rewrite offers its own: the first one's goes, once
    await send({ undo: "op2" })
    expect(withdrawn).toHaveBeenCalledTimes(1)
    await send({ undo: null })
    expect(withdrawn).toHaveBeenCalledTimes(1)
    stop()

    // an outcome without that version (a request that joined the rewrite) waits until the view showed its offer
    const joined = vi.fn()
    followUndo("/repo", { op: "op3", versionAfter: null }, joined)
    await send(grouping("a", "b"))
    expect(joined).not.toHaveBeenCalled()
    await send({ undo: "op3" })
    expect(joined).not.toHaveBeenCalled()
    await send({ undo: null })
    expect(joined).toHaveBeenCalledTimes(1)

    // the view of another repository says nothing of it
    const elsewhere = vi.fn()
    followUndo("/elsewhere", { op: "op9", versionAfter: shown }, elsewhere)
    await send({ undo: "op4" })
    expect(elsewhere).not.toHaveBeenCalled()
  })

  it("keeps the subscription of a second window independent of the first's: its own view, its own count of the runs", async () => {
    await open()
    await send(grouping("a"))
    // the review window of a branch loads the modules afresh: its own store and table, the same backend
    vi.resetModules()
    const second = await import("@/model/store")
    const secondTable = (await import("@/stores/branch-sync")).branchSyncStore
    second.openSession("/repo")
    await second.whenSessionReady()
    expect(fakeSessions.subscriptions.map(it => it.repositoryPath)).toEqual(["/repo", "/repo"])
    // the snapshot at its subscription
    expect(secondTable.getState().branchOrder).toEqual(["a"])
    // a run asked by the first window reaches both, and each counts it once it ended
    await send(running)
    await send(grouping("a", "b"))
    const ended = await send(idle)
    await vi.waitFor(() => expect(secondTable.getState().viewVersion).toEqual(ended))
    expect(secondTable.getState().branchOrder).toEqual(["a", "b"])
    expect([branchSyncStore.getState().syncCount, secondTable.getState().syncCount]).toEqual([1, 1])
    // the first window switches to another repository: the second keeps its subscription and the patches
    openSession("/other")
    await whenSessionReady()
    const { next } = fakeSessions.send("/repo", grouping("a", "b", "c"))
    await vi.waitFor(() => expect(secondTable.getState().viewVersion).toEqual(next))
    expect(secondTable.getState().branchOrder).toEqual(["a", "b", "c"])
    expect(branchSyncStore.getState().branchOrder).toEqual([])
    // the close of the second ends only its own subscription
    second.closeSession()
    expect(fakeSessions.subscriptions.map(it => it.repositoryPath)).toEqual(["/other"])
  })
})

describe("the warm start", () => {
  /** The seed of a session opened from a frame with the rows `names`, at the first version of epoch 3 */
  function seedOf(...names: string[]) {
    const empty = emptyView({ epoch: 3, seq: 0 })
    const grouped = applyViewPatch(empty, { base: empty.version, next: { epoch: 3, seq: 1 }, changes: grouping(...names) })
    return { ...grouped, version: empty.version, cached: true }
  }

  it("shows the rows of the seed before anything answers, and catches up by the patch from it, the patches before the answer after it", async () => {
    const seed = seedOf("a")
    fakeSessions.seed("/repo", seed)
    fakeSessions.holdSubscriptions = true
    adoptCachedModel({ repositoryPath: "/repo", view: seed })
    expect(branchSyncStore.getState()).toMatchObject({ branchOrder: ["a"], cached: true, syncedRepositoryPath: null, viewVersion: seed.version })
    expect(fakeSessions.subscribeCalls).toEqual([{ repositoryPath: "/repo", have: seed.version }])

    // the first sync commits before the subscription answers: its patch waits for the catch-up, which it is part of
    const committed = fakeSessions.send("/repo", { ...grouping("a", "b"), cached: false })
    expect(branchSyncStore.getState().branchOrder).toEqual(["a"])
    fakeSessions.releaseSubscriptions()
    await whenSessionReady()
    expect(branchSyncStore.getState()).toMatchObject({ branchOrder: ["a", "b"], cached: false, syncedRepositoryPath: "/repo", viewVersion: committed.next })
    expect(fakeSessions.snapshotCalls).toEqual([])
    // the window never saw the run, idle on both sides of the catch-up: it ended all the same, and the window handles its end
    expect(branchSyncStore.getState().syncCount).toBe(1)
    // the time of the sync and the count of its branches are the session's own record, of the lease it opened under
    // (`record_synced` of Rust): the window writes nothing of a run it did not ask
    expect(syncRecords).toEqual([])
  })

  it("ends the first sync once: a reload that installs the seed again after its end catches up from it and ends no run", async () => {
    const seed = seedOf("a")
    fakeSessions.seed("/repo", seed)
    adoptCachedModel({ repositoryPath: "/repo", view: seed })
    await whenSessionReady()
    // the first sync commits while the window holds the frame: its patch ends the run in the window
    await send({ ...grouping("a", "b"), cached: false })
    expect(branchSyncStore.getState().syncCount).toBe(1)

    // the window reloads: its page loads the modules afresh, and the init script hands it the same seed
    closeSession()
    vi.resetModules()
    const reloaded = await import("@/model/store")
    const table = (await import("@/stores/branch-sync")).branchSyncStore
    reloaded.adoptCachedModel({ repositoryPath: "/repo", view: seed })
    expect(table.getState()).toMatchObject({ branchOrder: ["a"], cached: true })
    const installed = table.getState().commitsRevision
    await reloaded.whenSessionReady()
    // the catch-up from the seed to the table of this run, whose end the page before the reload saw: none ends here
    expect(table.getState()).toMatchObject({ branchOrder: ["a", "b"], cached: false, syncedRepositoryPath: "/repo", syncCount: 0 })
    // but the commits of the table changed: the reads by their revision (the previews of a group and of a move) ask again
    expect(table.getState().commitsRevision).toBeGreaterThan(installed)
    expect(fakeSessions.snapshotCalls).toEqual([])
    reloaded.closeSession()
  })

  it("keeps the plan of the fixups of the table after a reload that ends no run: it comes with the catch-up from the seed", async () => {
    const seed = seedOf("a")
    fakeSessions.seed("/repo", seed)
    adoptCachedModel({ repositoryPath: "/repo", view: seed })
    await whenSessionReady()
    const target = fakeCommit("b")
    const fixups: AutosquashPlan = {
      groups: [
        {
          target: target.originalHash,
          targetSubject: target.strippedSubject,
          targetParts: target.subjectParts,
          branch: "b",
          folded: [{ commitId: "b-fixup", subject: `fixup! ${target.strippedSubject}`, subjectParts: { ...target.subjectParts, autosquash: "fixup! " }, kind: "Fixup" }],
        },
      ],
      orphans: [],
    }
    await send({ ...grouping("a", "b"), fixups, cached: false })
    expect(branchSyncStore.getState().fixups).toEqual(fixups)

    // a reload: the modules of the page afresh, the same seed, whose frame has no fixups
    closeSession()
    vi.resetModules()
    const [page, { branchSyncStore: reloadedTable }] = await Promise.all([import("@/model/store"), import("@/stores/branch-sync")])
    page.adoptCachedModel({ repositoryPath: "/repo", view: seed })
    expect(reloadedTable.getState().fixups).toEqual({ groups: [], orphans: [] })
    await page.whenSessionReady()
    expect(reloadedTable.getState()).toMatchObject({ branchOrder: ["a", "b"], cached: false, syncCount: 0, fixups })
    page.closeSession()
  })

  it("shows an archived branch whose detection did not report as not checked after a reload that ends no run: the section says it", async () => {
    const seed = seedOf("a")
    fakeSessions.seed("/repo", seed)
    adoptCachedModel({ repositoryPath: "/repo", view: seed })
    await whenSessionReady()
    const detected = "user/archived/2026-12-01/a"
    const failed = "user/archived/2026-12-01/b"
    const integration = { [detected]: { name: detected, summary: "", status: { kind: "partial" as const, missing: 1 } } }
    // the run ended with no result of `failed`: the session names it unchecked
    await send({ ...grouping("a"), archived: { names: [detected, failed], integration, unchecked: [failed] }, cached: false })
    const { archivedBranchesStore } = await import("@/stores/archived-branches")
    expect(archivedBranchesStore.getState().branches[failed]?.type).toBe("unknown")

    // a reload: the modules of the page afresh, the same seed, whose frame has no archived branch; the catch-up brings them
    closeSession()
    vi.resetModules()
    const [page, { archivedBranchesStore: reloaded }] = await Promise.all([import("@/model/store"), import("@/stores/archived-branches")])
    page.adoptCachedModel({ repositoryPath: "/repo", view: seed })
    await page.whenSessionReady()
    expect(reloaded.getState().branches[detected]?.type).toBe("not-integrated")
    // not a placeholder that spins until the next sync, its commits out of reach
    expect(reloaded.getState().branches[failed]?.type).toBe("unknown")
    page.closeSession()
  })

  it("ends the first sync in a reload of a window whose page went away as the table of that sync came", async () => {
    const seed = seedOf("a")
    fakeSessions.seed("/repo", seed)
    adoptCachedModel({ repositoryPath: "/repo", view: seed })
    await whenSessionReady()
    // the window reloads as the first sync commits: the patch of the table goes to the channel of the page that went
    // away, which takes it without a failure, and no page sees it; the page load ends that subscription after it
    const gone = fakeSessions.subscriptions.find(it => it.repositoryPath === "/repo")!
    gone.channel.onmessage = () => {}
    fakeSessions.send("/repo", { ...grouping("a", "b"), cached: false })
    await fakeSessions.commands.unsubscribeView({ id: gone.id })
    expect(branchSyncStore.getState().syncCount).toBe(0)

    vi.resetModules()
    const reloaded = await import("@/model/store")
    const table = (await import("@/stores/branch-sync")).branchSyncStore
    reloaded.adoptCachedModel({ repositoryPath: "/repo", view: seed })
    await reloaded.whenSessionReady()
    // the catch-up from the seed brings the end of that run, which no page of the window saw: it ends here, once
    expect(table.getState()).toMatchObject({ branchOrder: ["a", "b"], cached: false, syncCount: 1 })
    reloaded.closeSession()
  })

  it("keeps the seed when the session sent nothing since, and leaves a model of another project", async () => {
    const seed = seedOf("a")
    adoptCachedModel({ repositoryPath: "/other", view: seed })
    expect(fakeSessions.subscribeCalls).toEqual([])
    expect(branchSyncStore.getState().branchOrder).toEqual([])

    fakeSessions.seed("/repo", seed)
    adoptCachedModel({ repositoryPath: "/repo", view: seed })
    await whenSessionReady()
    expect(branchSyncStore.getState()).toMatchObject({ branchOrder: ["a"], cached: true, viewVersion: seed.version })
    await send({ ...grouping("a"), cached: false })
    expect(branchSyncStore.getState()).toMatchObject({ cached: false, syncedRepositoryPath: "/repo" })
    expect(fakeSessions.snapshotCalls).toEqual([])
  })
  it("names the branches by the prefix of the view, and none after a failed subscription, which forgets the rows of the seed", async () => {
    await open()
    expect(answers.at(-1)).toEqual({ prefix: "user", failure: null })
    closeSession()
    expect(answers.at(-1)).toEqual({ prefix: null, failure: null })

    // the frame of the start, whose repository git cannot read any more
    const seed = seedOf("a")
    fakeSessions.subscribeFailure = internalError("Repository not accessible: /repo")
    const logged = vi.spyOn(console, "error").mockImplementation(() => {})
    adoptCachedModel({ repositoryPath: "/repo", view: seed })
    expect(branchSyncStore.getState().branchOrder).toEqual(["a"])
    await whenSessionReady()
    logged.mockRestore()
    expect(answers.at(-1)).toEqual({ prefix: "", failure: expect.objectContaining({ code: "internal", message: "Repository not accessible: /repo" }) })
    expect(branchSyncStore.getState()).toMatchObject({ branchOrder: [], cached: false, viewVersion: null })
  })

  it("subscribes again holding its view: the same session answers nothing, another one's view replaces the rows", async () => {
    await open()
    const grouped = await send(grouping("a"))
    const record = getBranch("a")
    // the app's prefix changed to one that names the same session: nothing new, the rows stay the same records
    await resubscribeSession()
    expect(fakeSessions.subscribeCalls.at(-1)).toEqual({ repositoryPath: "/repo", have: grouped })
    expect(getBranch("a")).toBe(record)
    // the subscription it replaced ended once the new one answered: the session kept a window throughout
    expect(fakeSessions.subscriptions).toHaveLength(1)
    await send(grouping("a", "b"))
    expect(branchSyncStore.getState()).toMatchObject({ branchOrder: ["a", "b"], syncedRepositoryPath: "/repo" })

    // another prefix: the session of it answers its view, which replaces the rows, and no sync built its table yet
    fakeSessions.reopen("/repo", { ...emptyView({ epoch: 4, seq: 0 }), header: { ...emptyView().header, prefix: "team" } })
    await resubscribeSession()
    expect(branchSyncStore.getState()).toMatchObject({ branchOrder: [], viewVersion: { epoch: 4, seq: 0 }, syncedRepositoryPath: null })
    expect(answers.at(-1)).toEqual({ prefix: "team", failure: null })
    expect(fakeSessions.subscriptions).toHaveLength(1)
  })

  it("subscribes again on a gained focus after its subscription failed: the user may have fixed it meanwhile", async () => {
    fakeSessions.subscribeFailure = { ...internalError("Cannot sync without a branch prefix"), code: "no_branch_prefix" }
    await open()
    expect(await setSessionWindowFocus(false)).toBeNull()
    expect(fakeSessions.subscribeCalls).toHaveLength(1)
    fakeSessions.subscribeFailure = null
    expect(await setSessionWindowFocus(true)).toBeNull()
    await whenSessionReady()
    expect(fakeSessions.subscribeCalls).toHaveLength(2)
    expect(fakeSessions.focusCalls).toEqual([])
    expect(answers.at(-1)).toEqual({ prefix: "user", failure: null })
  })
})

describe("a sync of the session", () => {
  it("keeps Sync busy from the request to the last patch of the run that serves it, and counts the runs that ended", async () => {
    await open()
    const synced = requestSessionSync("manual")
    // busy from the click, before the run's first patch
    expect(branchSyncStore.getState().isSyncing).toBe(true)
    const sync = await nextSync(1)
    await send({ ...running, ...grouping("a") })
    // the answer comes before the run's last patch: the request waits for it
    fakeSessions.views.set("/repo", { ...fakeSessions.view("/repo"), version: { epoch: 1, seq: 2 } })
    sync.answer()
    let ended = false
    void synced.then(() => {
      ended = true
    })
    await new Promise(resolve => setTimeout(resolve, 0))
    expect(ended).toBe(false)
    expect(branchSyncStore.getState().isSyncing).toBe(true)
    fakeSessions.views.set("/repo", { ...fakeSessions.view("/repo"), version: { epoch: 1, seq: 1 } })
    await send(idle)
    expect(await synced).toEqual({ outcome: "synced", version: { epoch: 1, seq: 2 } })
    expect(branchSyncStore.getState()).toMatchObject({ isSyncing: false, syncCount: 1, syncedRepositoryPath: "/repo" })
    // every sync teaches the usual time of a sync, with the branch count
    expect(syncRecords).toEqual([{ path: "/repo", record: { updateTimings: { sync: [expect.any(Number)] } } }])
  })

  it("tells the session the focus of the window, and shows the check the session says found nothing changed", async () => {
    // no repository: the window names none
    expect(await setSessionWindowFocus(true)).toBeNull()
    expect(fakeSessions.focusCalls).toEqual([])
    await open()
    const checked = setSessionWindowFocus(true)
    const check = await nextSync(1)
    expect(check.params).toEqual({ repositoryPath: "/repo", reason: "focus" })
    // Sync is not busy for the check: a run it starts shows in the view
    expect(branchSyncStore.getState().isSyncing).toBe(false)
    // the session tells every window the time of the check (Unix seconds) before it answers with that version
    const version = await send({ inputsCheckedAt: 1_795_000_000 })
    expect(branchSyncStore.getState().inputsCheckedAt).toBe(1_795_000_000_000)
    check.answer("unchanged", version)
    expect(await checked).toEqual({ outcome: "unchanged", version })
    // a run after it takes it back, also in a window that asked nothing
    await send({ inputsCheckedAt: null })
    expect(branchSyncStore.getState().inputsCheckedAt).toBeNull()
    // a lost focus, and a gained one while the backend's Auto-sync on Focus is off: told, nothing to wait for
    expect(await setSessionWindowFocus(false)).toBeNull()
    fakeSessions.syncsOnFocus = false
    expect(await setSessionWindowFocus(true)).toBeNull()
    expect(fakeSessions.focusCalls.map(it => it.focused)).toEqual([true, false, true])
    expect(fakeSessions.syncs).toHaveLength(1)
    // a lost focus asks for no sync: its failure leaves Sync as it is, a gained one's names itself
    fakeSessions.focusFailure = { ...internalError("Cannot sync without a branch prefix"), code: "no_branch_prefix" }
    expect(await setSessionWindowFocus(false)).toBeNull()
    expect(branchSyncStore.getState().syncError).toBeNull()
    expect(await setSessionWindowFocus(true)).toBeNull()
    expect(branchSyncStore.getState().syncError).toBe("Cannot sync without a branch prefix")
  })

  it("tells its session what the window shows by its subscription, again to a new one, with the focus of the window", async () => {
    await open()
    const first = fakeSessions.subscriptions[0]!.id
    await vi.waitFor(() => expect(fakeSessions.demandCalls.at(-1)).toMatchObject({ subscription: first, demand: { focused: false } }))
    void setSessionWindowFocus(true)
    await vi.waitFor(() => expect(fakeSessions.demandCalls.at(-1)).toMatchObject({ subscription: first, demand: { focused: true } }))
    for (const sync of fakeSessions.syncs) {
      sync.answer("unchanged")
    }

    openSession("/repo")
    await whenSessionReady()
    const second = fakeSessions.subscriptions.at(-1)!.id
    expect(second).not.toBe(first)
    await vi.waitFor(() => expect(fakeSessions.demandCalls.at(-1)).toMatchObject({ subscription: second, demand: { focused: true } }))
  })

  it("records the sync a focus started, Sync busy from its answer to the run's last patch", async () => {
    await open()
    const focused = setSessionWindowFocus(true)
    const check = await nextSync(1)
    // the run's two patches are still on their way when the answer comes
    fakeSessions.views.set("/repo", { ...fakeSessions.view("/repo"), version: { epoch: 1, seq: 2 } })
    check.answer()
    await vi.waitFor(() => expect(branchSyncStore.getState().isSyncing).toBe(true))
    fakeSessions.views.set("/repo", { ...fakeSessions.view("/repo"), version: { epoch: 1, seq: 0 } })
    await send({ ...running, ...grouping("a") })
    await send(idle)
    expect(await focused).toEqual({ outcome: "synced", version: { epoch: 1, seq: 2 } })
    expect(branchSyncStore.getState()).toMatchObject({ isSyncing: false, syncCount: 1, syncedRepositoryPath: "/repo", inputsCheckedAt: null })
  })

  it("is no failure when deferred: no error, the table as it was, an info toast only for a sync the user asked for", async () => {
    await open()
    await send(grouping("a"))
    const deferred = { ...internalError("Not synced: a rebase is in progress"), code: "operation_in_progress" } as const
    const quiet = requestSessionSync("afterRewrite")
    ;(await nextSync(1)).fail(deferred)
    expect(await quiet).toBeNull()
    const manual = requestSessionSync("manual")
    ;(await nextSync(2)).fail(deferred)
    await manual
    expect(branchSyncStore.getState()).toMatchObject({ syncError: null, branchOrder: ["a"], isSyncing: false })
    expect(toasts).toEqual([{ type: "info", title: "Not synced: a rebase is in progress", description: "The branches sync once git finished it" }])

    // the view says why it waits, in the words of the toast, until the next run
    await send({ sync: { kind: "deferred", error: deferred } })
    expect(branchSyncStore.getState()).toMatchObject({
      syncError: null,
      syncDeferred: { title: "Not synced: a rebase is in progress", description: "The branches sync once git finished it", tone: "info" },
    })
    const shown = branchSyncStore.getState().syncDeferred
    await send({ branches: { a: { sync: { status: "Unchanged", processedCount: 1, hasError: false } } } })
    expect(branchSyncStore.getState().syncDeferred).toBe(shown)
    await send(running)
    expect(branchSyncStore.getState().syncDeferred).toBeNull()
    await send({ sync: { kind: "deferred", error: { ...deferred, code: "detached_head", message: "Not synced: HEAD is detached" } } })
    expect(branchSyncStore.getState().syncDeferred).toEqual({ title: "Not synced: HEAD is detached", description: "Check out a branch to sync its commits", tone: "info" })
  })

  it("is no failure on a checked out branch under the prefix: an info toast that names the branch and says to check out the main branch", async () => {
    await open()
    await send(grouping("a"))
    const managed = { ...internalError("Not synced: jane/virtual/a is a branch Branch Deck manages"), code: "managed_branch" } as const
    const words = { title: "Not synced: jane/virtual/a is a branch Branch Deck manages", description: "Check out your main branch to sync its commits" }
    const quiet = requestSessionSync("focus")
    ;(await nextSync(1)).fail(managed)
    expect(await quiet).toBeNull()
    expect(toasts).toEqual([])
    const manual = requestSessionSync("manual")
    ;(await nextSync(2)).fail(managed)
    await manual
    expect(branchSyncStore.getState()).toMatchObject({ syncError: null, branchOrder: ["a"], isSyncing: false })
    expect(toasts).toEqual([{ type: "info", ...words }])

    await send({ sync: { kind: "deferred", error: managed } })
    expect(branchSyncStore.getState()).toMatchObject({ syncError: null, syncDeferred: { ...words, tone: "info" } })
  })

  it("is no failure when the branch has history unrelated to the baseline: a warning toast that says which side lacks what for a sync the user asked for", async () => {
    await open()
    await send(grouping("a"))
    const unrelated = {
      ...internalError("Not synced: master has history unrelated to origin/master"),
      code: "unrelated_history",
      details: { type: "unrelatedHistory", head: "master", baseline: "origin/master", root: "41b940fd533a6fb7cdac7dd16052a3968da12f64", shallow: false },
    } as const
    const words = {
      title: "Not synced: master has history unrelated to origin/master",
      description: "origin/master lacks 41b940fd, a root commit of master: the branches sync once origin/master holds every root of master",
    }
    const quiet = requestSessionSync("focus")
    ;(await nextSync(1)).fail(unrelated)
    expect(await quiet).toBeNull()
    expect(toasts).toEqual([])
    const manual = requestSessionSync("manual")
    ;(await nextSync(2)).fail(unrelated)
    await manual
    expect(branchSyncStore.getState()).toMatchObject({ syncError: null, branchOrder: ["a"], isSyncing: false })
    expect(toasts).toEqual([{ type: "warning", ...words }])

    await send({ sync: { kind: "deferred", error: unrelated } })
    expect(branchSyncStore.getState()).toMatchObject({ syncError: null, syncDeferred: { ...words, tone: "warning" } })
  })

  it("names the step of the running sync, and none once it ended", async () => {
    await open()
    expect(branchSyncStore.getState().syncStep).toBeNull()
    await send(running)
    expect(branchSyncStore.getState().syncStep).toBe("grouping")
    await send({ sync: { kind: "running", step: "building" } })
    expect(branchSyncStore.getState().syncStep).toBe("building")
    await send(idle)
    expect(branchSyncStore.getState().syncStep).toBeNull()
  })

  it("subscribes again when the git config names another prefix than the session's, quietly", async () => {
    // a repository synced before: the session of the new prefix syncs as it opens
    await open()
    const first = requestSessionSync("manual")
    const grouped = await send(grouping("a"))
    ;(await nextSync(1)).answer()
    await first
    const changed = { ...internalError('The branch prefix of the repository is "team" now'), code: "prefix_changed" } as const
    const manual = requestSessionSync("manual")
    ;(await nextSync(2)).fail(changed)
    expect(await manual).toBeNull()
    // the window holds its view as it subscribes again: Rust resolves the prefix; nothing failed meanwhile, and nothing
    // asked again
    await vi.waitFor(() => expect(fakeSessions.subscribeCalls).toEqual([{ repositoryPath: "/repo" }, { repositoryPath: "/repo", have: grouped }]))
    expect(fakeSessions.subscriptions).toHaveLength(1)
    expect(fakeSessions.syncs).toHaveLength(2)
    expect(branchSyncStore.getState()).toMatchObject({ syncError: null, branchOrder: ["a"], isSyncing: false })
    expect(toasts).toEqual([])
  })

  it("asks the user's own sync of a repository never synced again once the window holds the session of the new prefix, Sync busy throughout", async () => {
    await open()
    const changed = { ...internalError('The branch prefix of the repository is "team" now'), code: "prefix_changed" } as const
    const manual = requestSessionSync("manual")
    // the run read the prefix again in Rust: the session of the new one answers the subscription made again
    fakeSessions.reopen("/repo", { ...emptyView({ epoch: 2, seq: 0 }), header: { ...emptyView().header, prefix: "team" } })
    ;(await nextSync(1)).fail(changed)
    // the request asked again reaches the session of the new one
    const again = await nextSync(2)
    expect(again.params).toEqual({ repositoryPath: "/repo", reason: "manual" })
    expect(fakeSessions.subscribeCalls).toHaveLength(2)
    expect(answers.at(-1)).toEqual({ prefix: "team", failure: null })
    expect(branchSyncStore.getState().isSyncing).toBe(true)
    await send(grouping("a"))
    again.answer()
    expect(await manual).toEqual({ outcome: "synced", version: { epoch: 2, seq: 1 } })
    expect(branchSyncStore.getState()).toMatchObject({ syncError: null, branchOrder: ["a"], isSyncing: false, syncedRepositoryPath: "/repo" })

    // a sync nobody asked of the window, and a repository left without a prefix, ask nothing again
    const quiet = requestSessionSync("afterRewrite")
    ;(await nextSync(3)).fail(changed)
    expect(await quiet).toBeNull()
    await vi.waitFor(() => expect(fakeSessions.subscribeCalls).toHaveLength(3))
    fakeSessions.subscribeFailure = { ...internalError("Cannot sync without a branch prefix"), code: "no_branch_prefix" }
    const unnamed = requestSessionSync("manual")
    ;(await nextSync(4)).fail(changed)
    expect(await unnamed).toBeNull()
    expect(fakeSessions.syncs).toHaveLength(4)
    expect(fakeSessions.subscribeCalls).toHaveLength(4)
    expect(answers.at(-1)).toEqual({ prefix: "", failure: expect.objectContaining({ code: "no_branch_prefix" }) })
  })

  it("subscribes again when a sync answers another epoch than its view's: the actor of the session died, and the sync opened it again", async () => {
    await open()
    await send(grouping("a"))
    // the subscription of the window went with the actor: no patch of the new session reaches it
    fakeSessions.dropSession("/repo", { ...emptyView({ epoch: 2, seq: 0 }), order: ["c"] })
    const synced = requestSessionSync("manual")
    const sync = await nextSync(1)
    fakeSessions.send("/repo", grouping("c"))
    expect(branchSyncStore.getState().branchOrder).toEqual(["a"])
    sync.answer()
    expect(await synced).toEqual({ outcome: "synced", version: { epoch: 2, seq: 1 } })
    // the session open now has another epoch than the view's: the window's subscription went with the actor
    expect(fakeSessions.snapshotCalls).toEqual(["/repo"])
    expect(fakeSessions.subscribeCalls).toHaveLength(2)
    expect(branchSyncStore.getState()).toMatchObject({ viewVersion: { epoch: 2, seq: 1 }, branchOrder: ["c"], isSyncing: false, syncedRepositoryPath: "/repo" })
    // the next run's patches reach the window on its new subscription
    await send({ ...running, ...grouping("c", "d") })
    expect(branchSyncStore.getState().branchOrder).toEqual(["c", "d"])
  })

  it("keeps Sync busy for the requests still in flight when it subscribes again: the subscription made again counts them", async () => {
    await open()
    await send(grouping("a"))
    const first = requestSessionSync("manual")
    const second = requestSessionSync("manual")
    const queued = await nextSync(2)
    const sync = fakeSessions.syncs[0]!
    fakeSessions.dropSession("/repo", { ...emptyView({ epoch: 2, seq: 0 }), order: ["c"] })
    fakeSessions.send("/repo", grouping("c"))
    sync.answer()
    expect(await first).toEqual({ outcome: "synced", version: { epoch: 2, seq: 1 } })
    expect(fakeSessions.subscribeCalls).toHaveLength(2)
    expect(branchSyncStore.getState()).toMatchObject({ viewVersion: { epoch: 2, seq: 1 }, branchOrder: ["c"], isSyncing: true })
    queued.answer()
    await second
    expect(branchSyncStore.getState().isSyncing).toBe(false)
  })

  it("drops the late answer of the session of the prefix it left: its subscription to the new one holds, Sync busy for the request of the new one", async () => {
    await open()
    await send(grouping("a"))
    const old = requestSessionSync("manual")
    const oldSync = await nextSync(1)
    const oldVersion = fakeSessions.view("/repo").version
    // a prefix written in Settings: the window opens the session of the new prefix, in its own epoch, and syncs it
    fakeSessions.reopen("/repo", { ...emptyView({ epoch: 2, seq: 0 }), order: ["c"] })
    openSession("/repo")
    await whenSessionReady()
    const opened = requestSessionSync("open")
    const openSync = await nextSync(2)
    // the run of the old prefix had passed its check: it ends under the old prefix and answers its epoch
    oldSync.answer("synced", oldVersion)
    expect(await old).toEqual({ outcome: "synced", version: oldVersion })
    expect(fakeSessions.snapshotCalls).toEqual(["/repo"])
    expect(fakeSessions.subscribeCalls).toHaveLength(2)
    expect(fakeSessions.subscriptions).toHaveLength(1)
    expect(branchSyncStore.getState()).toMatchObject({ viewVersion: { epoch: 2, seq: 0 }, isSyncing: true, syncedRepositoryPath: null })
    // the run of the new session ends: its answer is recorded, its patches reach the window on the subscription kept
    await send(grouping("c", "d"))
    openSync.answer()
    expect(await opened).toEqual({ outcome: "synced", version: { epoch: 2, seq: 1 } })
    expect(branchSyncStore.getState()).toMatchObject({ branchOrder: ["c", "d"], isSyncing: false, syncedRepositoryPath: "/repo" })
  })

  it("names the failure of a refused request, and of a run the failed state of the view", async () => {
    await open()
    const refused = requestSessionSync("manual")
    ;(await nextSync(1)).fail(internalError("boom"))
    await refused
    expect(branchSyncStore.getState().syncError).toBe("boom")
    // the next run clears it, and its own failure names itself, the table kept
    await send({ ...running, ...grouping("a") })
    expect(branchSyncStore.getState().syncError).toBeNull()
    await send({ sync: { kind: "failed", error: internalError("Cannot read HEAD") } })
    expect(branchSyncStore.getState()).toMatchObject({ syncError: "Cannot read HEAD", branchOrder: ["a"], syncCount: 1 })
  })

  it("keeps the failure the alerts show while the next sync runs, and drops it once a sync ended without one", async () => {
    await open()
    const refused = requestSessionSync("manual")
    ;(await nextSync(1)).fail(internalError("boom"))
    await refused
    expect(branchSyncStore.getState().syncFailure).toEqual({ message: "boom", code: null })
    // the next run: Sync is red no more, the alert stays as it was until the run ends
    await send({ ...running, ...grouping("a") })
    expect(branchSyncStore.getState()).toMatchObject({ syncError: null, syncFailure: { message: "boom", code: null } })
    // it failed on the identity: the git alert says it, also while the run after it runs
    const noIdentity = { ...internalError("Git user identity is not configured"), code: "no_identity" as const }
    await send({ sync: { kind: "failed", error: noIdentity } })
    expect(branchSyncStore.getState().syncFailure).toEqual({ message: "Git user identity is not configured", code: "no_identity" })
    await send(running)
    expect(branchSyncStore.getState().syncFailure).toEqual({ message: "Git user identity is not configured", code: "no_identity" })
    // a run that ended without a failure drops it
    await send(idle)
    expect(branchSyncStore.getState().syncFailure).toBeNull()
  })

  it("subscribes first when asked before the window subscribed, and again after a failed subscription, whose failure it names", async () => {
    // a click while the page still loads the prefix: no subscription yet
    const synced = requestSessionSync("manual")
    await vi.waitFor(() => expect(fakeSessions.subscribeCalls).toEqual([{ repositoryPath: "/repo" }]))
    ;(await nextSync(1)).answer()
    expect(await synced).not.toBeNull()
    // a repository without a prefix then: its subscription fails, the request says why and syncs nothing; the welcome
    // card's state, so nothing is logged as an error
    fakeSessions.subscribeFailure = { ...internalError("Cannot sync without a branch prefix"), code: "no_branch_prefix" }
    const logged = vi.spyOn(console, "error")
    openSession("/repo")
    await whenSessionReady()
    expect(logged).not.toHaveBeenCalled()
    logged.mockRestore()
    expect(await requestSessionSync("manual")).toBeNull()
    expect(fakeSessions.syncs).toHaveLength(1)
    expect(branchSyncStore.getState().syncError).toBe("Cannot sync without a branch prefix")
    // the prefix is set: the next request subscribes again and syncs
    fakeSessions.subscribeFailure = null
    const again = requestSessionSync("manual")
    ;(await nextSync(2)).answer()
    expect(await again).not.toBeNull()
    expect(fakeSessions.subscribeCalls).toHaveLength(4)
    expect(branchSyncStore.getState().syncError).toBeNull()
  })

  it("leaves a request of the session the window left to it: Sync of the next one is not busy, nothing of it is recorded", async () => {
    await open()
    const old = requestSessionSync("manual")
    const sync = await nextSync(1)
    openSession("/other")
    await whenSessionReady()
    expect(branchSyncStore.getState().isSyncing).toBe(false)
    fakeSessions.send("/repo", { ...running, ...grouping("a") })
    sync.answer()
    await old
    expect(branchSyncStore.getState()).toMatchObject({ isSyncing: false, branchOrder: [], syncedRepositoryPath: null })
  })
})

describe("the table of the view", () => {
  it("applies a patch as its channel delivers it, on no timer of the page: a window not shown yet, whose timers WebKit throttles, holds it at once", async () => {
    await open()
    const { next } = fakeSessions.send("/repo", grouping("a"))
    // no await: neither a timer nor a microtask lies between the message and the store
    expect(branchSyncStore.getState().viewVersion).toEqual(next)
    expect(branchSyncStore.getState().branchOrder).toEqual(["a"])
  })

  it("keeps the records of the branches a patch leaves alone, and of the commits of a branch whose state alone changed", async () => {
    await open()
    await send(grouping("a", "b"))
    const { branches, branchOrder } = branchSyncStore.getState()
    // a quiet resync: Rust keeps what the rows show, only the state of the run changes
    await send(running)
    expect(branchSyncStore.getState().branches).toBe(branches)
    expect(branchSyncStore.getState().branchOrder).toBe(branchOrder)
    // a's result: its record is new, its commits and what its row shows the same; b untouched
    await send({ branches: { a: { sync: { status: "Unchanged", processedCount: 1, hasError: false } } } })
    expect(getBranch("a")).toMatchObject({ status: "Unchanged", statusText: "", processedCount: 1 })
    expect(getBranch("a")!.commits).toBe(branches.a!.commits)
    expect(getBranch("a")!.row).toBe(branches.a!.row)
    expect(getBranch("b")).toBe(branches.b)
    // a copy of a's commit changes its commits
    await send({ branches: { a: { copies: [{ hash: "a1-new", status: "Created" }] } } })
    expect(getBranch("a")!.commits).toEqual([expect.objectContaining({ originalHash: "a1", hash: "a1-new", status: "Created" })])
  })

  it("keeps what the row of a branch shows as one object while a patch changes only its status, and builds it anew for a change the row shows", async () => {
    await open()
    await send(grouping("a", "b"))
    const shown = getBranch("a")!.row
    expect(shown).toMatchObject({ name: "a", commitCount: 1, summary: "subject", hasError: false, statusText: "", blocked: false, commitsHidden: false })
    // the statuses of a sync that changes nothing: the status of the row says them, the rest of the row is as it was
    for (const status of ["Syncing", "Created", "Unchanged", "Updated"] as const) {
      await send({ branches: { a: { sync: { status, processedCount: 1, hasError: false } } } })
      expect(getBranch("a")!.status).toBe(status)
      expect(getBranch("a")!.row).toBe(shown)
    }
    // a new summary is a row of its own
    await send({ branches: { a: { head: { ...fakeHead("a"), summary: "another subject" } } } })
    const renamed = getBranch("a")!.row
    expect(renamed).not.toBe(shown)
    expect(renamed.summary).toBe("another subject")
    // a failure: the row offers no push and hides the commits, and the push says why
    await send({ branches: { a: { sync: { status: "Error", processedCount: 1, hasError: true, errorDetails: { Generic: "cannot copy a1" } } } } })
    expect(getBranch("a")!.row).toMatchObject({ hasError: true, statusText: "cannot copy a1", commitsHidden: true })
    // a block by the parent: what the push and the menu of the row say
    await send({ branches: { a: { sync: { status: "Blocked", processedCount: 1, hasError: false, blockedReason: "blocked by b" } } } })
    expect(getBranch("a")!.row).toMatchObject({ hasError: false, statusText: "blocked by b", blocked: true, commitsHidden: false })
    expect(getBranch("b")!.row).toMatchObject({ blocked: false })
  })

  it("shows the remote status every patch brings, also while a push of the branch runs: Rust orders the push's outcome against the syncs", async () => {
    await open()
    await send({ ...grouping("a", "b"), branches: { ...grouping("a", "b").branches, a: { ...grouping("a").branches!.a!, remote: { status: fakeRemoteStatus("a", 1) } } } })
    const known = getBranch("a")!.remoteStatus
    expect(known).toEqual(toRemoteStatus(fakeRemoteStatus("a", 1)))
    // a patch without a remote part keeps the status the branch shows, the same object
    await send({ branches: { a: { sync: { status: "Unchanged", processedCount: 1, hasError: false } } } })
    expect(getBranch("a")!.remoteStatus).toBe(known)
    // a push is an operation of the session (one that waits for a sync too); the status is the session's
    await send({ branches: { a: { remote: { status: fakeRemoteStatus("a", 2, "moved") } }, b: { remote: { status: fakeRemoteStatus("b", 3) } } } })
    expect(getBranch("a")!.remoteStatus).toMatchObject({ remoteTip: "moved", commitsAhead: 2 })
    expect(getBranch("b")!.remoteStatus!.commitsAhead).toBe(3)
  })

  it("lets a command whose result the session applied wait for the patch of the version it answers", async () => {
    await open()
    await send(grouping("a"))
    const at = fakeSessions.view("/repo").version
    const next = { epoch: at.epoch, seq: at.seq + 1 }
    let reached = false
    const waiting = whenSessionViewAt("/repo", next).then(() => (reached = true))
    await Promise.resolve()
    expect(reached).toBe(false)
    await send({ branches: { a: { remote: { status: fakeRemoteStatus("a", 0, "pushed") } } } })
    await waiting
    expect(getBranch("a")!.remoteStatus!.remoteTip).toBe("pushed")
    // no version (no session was open) and another repository wait for nothing
    await whenSessionViewAt("/repo", null)
    await whenSessionViewAt("/other", { epoch: at.epoch, seq: at.seq + 5 })
  })

  it("keeps the stack branches the patches report until one changes or removes them", async () => {
    await open()
    const stack = (root: string, changes: Partial<StackBranchUpdate> = {}): StackBranchUpdate => ({
      root,
      branchName: `user/stack/${root}`,
      members: [root, "b"],
      commitCount: 2,
      myEmail: null,
      state: "Built",
      tip: `${root}-tip`,
      blockedBy: null,
      conflict: null,
      error: null,
      remote: fakeRemoteStatus(`user/stack/${root}`, 2),
      ...changes,
    })
    await send({ ...grouping("a", "b"), stacks: { a: stack("a"), x: stack("x", { members: [], state: "Stale", error: "Not rebuilt" }) } })
    expect(getStackBranch("a")).toMatchObject({ branchName: "user/stack/a", members: ["a", "b"], state: "Built", tip: "a-tip" })
    expect(getStackBranch("a")!.remoteStatus!.commitsAhead).toBe(2)
    expect(getStackBranch("x")).toMatchObject({ state: "Stale", members: [] })
    const before = branchSyncStore.getState().stackBranches
    await send({ branches: { a: { sync: { status: "Unchanged", processedCount: 1, hasError: false } } } })
    expect(branchSyncStore.getState().stackBranches).toBe(before)
    await send({ stacks: { a: stack("a", { state: "Blocked", blockedBy: { member: "b", reason: "Conflict" } }) }, removedStacks: ["x"] })
    expect(getStackBranch("a")).toMatchObject({ state: "Blocked", blockedBy: { member: "b", reason: "Conflict" }, tip: "a-tip" })
    expect(getStackBranch("x")).toBeUndefined()
    closeSession()
    expect(getStackBranch("a")).toBeUndefined()
  })

  it("keeps the operations of the session by id, the ones a patch leaves alone the same objects, and no table change counts them", async () => {
    await open()
    await send(grouping("a"))
    const revision = branchSyncStore.getState().tableRevision
    const operation = (id: string, step: RunningOperation["step"]): RunningOperation => ({
      id,
      intent: { kind: "retarget", number: 12 },
      resources: [{ kind: "pullRequest", number: 12, field: "base" }],
      step,
      origin: { kind: "thisProcess" },
      moves: [],
    })
    await send({ operations: { x: operation("x", { kind: "checking" }), y: operation("y", { kind: "queued", behind: "x" }) } })
    const before = branchSyncStore.getState().operations
    expect(Object.keys(before)).toEqual(["x", "y"])
    await send({ operations: { y: operation("y", { kind: "writing" }) }, removedOperations: ["x"] })
    const after = branchSyncStore.getState().operations
    expect(after).toEqual({ y: operation("y", { kind: "writing" }) })
    await send({ branches: { a: { sync: { status: "Unchanged", processedCount: 1, hasError: false } } } })
    expect(branchSyncStore.getState().operations).toBe(after)
    expect(branchSyncStore.getState().tableRevision).toBe(revision)
  })

  it("splits the order into the rows of each section by the section of each branch's structure, the view sends no second list", async () => {
    await open()
    await send(grouping("a", "b", "c"))
    const { rows, branchOrder } = branchSyncStore.getState()
    // nothing parked: the main rows are the order itself
    expect(rows).toEqual({ main: ["a", "b", "c"], parked: [] })
    expect(rows.main).toBe(branchOrder)
    // a patch of no structure keeps the rows, the same object
    await send({ branches: { a: { sync: { status: "Unchanged", processedCount: 1, hasError: false } } } })
    expect(branchSyncStore.getState().rows).toBe(rows)
    await send({ branches: { b: { structure: { parked: { note: "", with: null }, section: "parked" } } } })
    expect(branchSyncStore.getState().rows).toEqual({ main: ["a", "c"], parked: ["b"] })
    await send({ branches: { b: { structure: {} } } })
    expect(branchSyncStore.getState().rows).toEqual({ main: ["a", "b", "c"], parked: [] })
  })

  it("counts a change of what the table of the backend is made of, not of the state of a run, of a build or of a copy", async () => {
    await open()
    await send({ ...grouping("a"), branches: { a: { ...grouping("a").branches!.a!, copies: [{ hash: "a1-new", status: "Created" }] } } })
    const revision = () => branchSyncStore.getState().tableRevision
    const commits = () => branchSyncStore.getState().commitsRevision
    const [before, commitsBefore] = [revision(), commits()]
    // a sync that changes nothing: the run, the branch and its copy say Unchanged
    await send(running)
    await send({ branches: { a: { sync: { status: "Unchanged", processedCount: 1, hasError: false }, copies: [{ hash: "a1-new", status: "Unchanged" }] } } })
    await send(idle)
    expect([revision(), commits()]).toEqual([before, commitsBefore])
    // a new copy, a moved remote branch: another table; only the copy changed the commits the conflict fix is for
    await send({ branches: { a: { copies: [{ hash: "a1-newer", status: "Created" }] } } })
    expect([revision(), commits()]).toEqual([before + 1, commitsBefore + 1])
    await send({ branches: { a: { remote: { status: fakeRemoteStatus("a", 1) } } } })
    expect([revision(), commits()]).toEqual([before + 2, commitsBefore + 1])
    // a pushed stack branch and a deleted archived branch: their sections, not the commits
    const stack: StackBranchUpdate = {
      root: "a",
      branchName: "user/stack/a",
      members: ["a"],
      commitCount: 1,
      myEmail: null,
      state: "Built",
      tip: "a-tip",
      blockedBy: null,
      conflict: null,
      error: null,
      remote: null,
    }
    await send({ stacks: { a: stack } })
    expect(commits()).toBe(commitsBefore + 2)
    await send({ stacks: { a: { ...stack, remote: fakeRemoteStatus("user/stack/a", 0) } }, archived: { names: [] } })
    expect([revision(), commits()]).toEqual([before + 4, commitsBefore + 2])
  })

  it("marks new only the branches a patch archived: a mark the user dismissed stays dismissed", async () => {
    await open()
    await send({ archived: { names: ["x"], newlyArchived: ["x"] } })
    await send({ archived: { names: ["x", "y"], newlyArchived: ["x", "y"] } })
    expect(archived.names.slice(-2)).toEqual([
      [["x"], ["x"]],
      [["x", "y"], ["y"]],
    ])
  })
})
