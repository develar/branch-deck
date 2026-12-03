// @spec openspec/specs/branch/branch-review/spec.md
// @spec openspec/specs/branch/stacked-branches/spec.md
// @spec openspec/specs/branch/branch-row/spec.md
// The branch menu presents the actions Rust decides (`RepositoryView.actions`, `domain_policy::actions`, its table test):
// these tests set what Rust answers, the operations of the session laid over it, and check how the menu lays it out and
// names it
import { afterEach, describe, expect, it, vi } from "vite-plus/test"
import { getBranchContextMenuItems, getBranchReviewItems } from "@/hooks/useBranchContextActions"
import { NO_FIXUP_PLAN } from "@/lib/autosquash"
import type { ActionId, ActionState, BranchPush, ChildrenPush, WayBack } from "@/lib/bindings"
import type { MenuItem, MenuItemGroups } from "@/lib/menu"
import { findMenuItem } from "@/lib/menu"
import { ROOT_STRUCTURE } from "@/model/structure"
import type { Branch, RemoteStatus, StackBranch, SyncedCommit } from "@/stores/branch-sync"
import { branchSyncStore } from "@/stores/branch-sync"
import { CREATE, forcePush, PUSH, placed, testBranch, testRemoteStatus, testTip } from "@/stores/test-branch"
import { disabled, enabled, LANDING_BRANCH, setActions, withActions } from "@/test-support/actions"
import { missingGroup, pendingStep, setNextSteps, testStep, testView } from "@/test-support/next-step"
import { testSubject } from "@/test-support/subject-parts"

vi.mock("@/stores/repository", () => import("@/test-support/selected-repository-mock"))

const unpushed = testRemoteStatus({ exists: false, commitsAhead: 1, myCommitsAhead: 1, unpushedCommits: ["c"], action: CREATE })

/** A synced branch of one commit that the menu can change */
function synced(name: string, parent: string | null, remoteStatus: RemoteStatus, overrides: Partial<Branch> = {}): Branch {
  const tip = testTip(name)
  return testBranch(name, parent, { commits: [tip], remoteStatus, ...overrides })
}

/** The branches of the table, each with the actions of a branch that lands, as Rust offers them on Space */
function setBranches(...branches: Branch[]): void {
  const branchOrder = branches.map(branch => branch.name)
  branchSyncStore.setState({
    ...placed({ branches: Object.fromEntries(branches.map(branch => [branch.name, branch])), branchOrder }),
    branchOrder,
    pushes: {},
    actions: Object.fromEntries(branches.map(branch => [branch.name, enabled(...LANDING_BRANCH)])),
  })
}

/** The actions of the branch `name` as Rust offers them: those `setBranches` set, with `changes` */
function setBranchActions(name: string, ...changes: ActionState[]): void {
  const actions = branchSyncStore.getState().actions
  setActions({ ...actions, [name]: withActions(actions[name] ?? [], ...changes) })
}

/** The actions of the subject `key` as Rust offers them: exactly `ids` */
function offerOnly(key: string, ...ids: ActionId[]): void {
  setActions({ ...branchSyncStore.getState().actions, [key]: enabled(...ids) })
}

/** What the pushes of the branches send, as Rust orders them over the table the test set (`RepositoryView.pushes`) */
function setPushes(pushes: Record<string, BranchPush>): void {
  branchSyncStore.setState({ pushes })
}

/** Push with Children as Rust orders it: what it pushes (`order`), whether it pushes more than the branch, the rest */
function withChildren(order: readonly string[], offers: boolean, more: Omit<ChildrenPush, "order" | "offers"> = {}): BranchPush {
  return { children: { order: [...order], offers, ...more } }
}

/** The groups of the menu of `name` */
function groupsOf(name: string): MenuItemGroups {
  return getBranchContextMenuItems(branchSyncStore.getState().branches[name]!, () => {})
}

/** The items of the menu of `name`, the actions of the branch in "Patronus ›", "Stack ›" and "Copy ›" too, after their submenu */
function menuOf(name: string): MenuItem[] {
  return groupsOf(name)
    .flat()
    .flatMap(item => (item.id === "patronus" || item.id === "stack" || item.id === "copy" ? [item, ...item.children!] : [item]))
}

/** The items of "Stack ›" of `name`; undefined without it */
function stackOf(name: string): MenuItem[] | undefined {
  return groupsOf(name)
    .flat()
    .find(item => item.id === "stack")?.children
}

/** The ids of the section "Whole Stack" of "Stack ›" of `name` */
function wholeStackOf(name: string): (string | undefined)[] | undefined {
  return stackOf(name)
    ?.filter(item => item.section === "Whole Stack")
    .map(item => item.id)
}

function itemOf(name: string, id: string): MenuItem | undefined {
  return menuOf(name).find(item => item.id === id)
}

afterEach(() => {
  branchSyncStore.setState({ branches: {}, branchOrder: [], nextSteps: {}, actions: {}, isSyncing: false, operations: {}, stackBranches: {}, pushes: {} })
})

/** The push of the stack started from `startedFrom` of the branches `names` runs, an operation of the session */
function setStackPush(startedFrom: string, names: readonly string[]): void {
  const intent = {
    kind: "push",
    subject: { kind: "branch", name: startedFrom },
    scope: { kind: "withAncestors" },
    expectRemote: null,
    force: false,
    restartRunning: false,
  } as const
  const resources = names.map(name => ({ kind: "ref" as const, name: `user/virtual/${name}` }))
  branchSyncStore.setState({ operations: { push: { id: "push", intent, resources, step: { kind: "pushing" }, origin: { kind: "thisProcess" }, moves: [] } } })
}

describe("Safe Push of the branch menu", () => {
  it("says why a branch can't start a Safe Push in the words of its next step, and what runs on the row over it", () => {
    setBranches(synced("login", null, unpushed))
    const step = disabled("safe-push", { code: "step", blocker: { code: "step" } })
    // what the start decides on is not known yet (Rust's row 0): Patronus, then GitHub, then the readiness
    for (const [fact, reason] of [
      ["patronus", "Waits for the answer of Patronus"],
      ["pullRequests", "Waits for GitHub to list the pull requests"],
      ["readiness", "Waits for Patronus to check the approvals"],
    ] as const) {
      setNextSteps({ login: pendingStep(fact) })
      setBranchActions("login", step)
      expect(itemOf("login", "safe-push")).toMatchObject({ disabled: true, description: reason })
    }
    setNextSteps({ login: testStep({ kind: "settled" }, { safePush: { code: "syncFailed", problem: null } }) })
    setBranchActions("login", disabled("safe-push", { code: "step", blocker: { code: "syncFailed", problem: null } }))
    expect(itemOf("login", "safe-push")).toMatchObject({ disabled: true, description: "The branch failed to sync" })
    setNextSteps({ login: testStep({ kind: "safePush" }) })
    setBranchActions("login", enabled("safe-push")[0]!)
    expect(itemOf("login", "safe-push")?.disabled).toBeUndefined()
    const witness = { head: "h", storeTips: { issueGroups: null, stackParents: null, parked: null } }
    branchSyncStore.setState({
      operations: {
        rename: {
          id: "rename",
          intent: { kind: "rewrite", rewrite: "rename", branchName: "login", newName: "auth", witness },
          resources: [{ kind: "head" }],
          step: { kind: "rewriting" },
          origin: { kind: "thisProcess" },
          moves: [],
        },
      },
    })
    // a rewrite of the row in the session: the step waits for it
    expect(itemOf("login", "safe-push")).toMatchObject({ disabled: true, description: "Renaming login to auth…" })
  })
})

describe("the count of the branch menu", () => {
  it("names as many branches as the next step of the branch counts of the table as it is, never its own count of what landed", () => {
    setBranches(synced("base", null, unpushed), synced("top", "base", unpushed))
    setBranchActions("top", ...enabled("safe-push", "dry-run"))
    setNextSteps({ top: testStep({ kind: "safePush" }, { lands: 2 }) })
    expect(itemOf("top", "safe-push")?.label).toBe("Safe Push · 2")
    expect(findMenuItem(groupsOf("top"), "dry-run")?.description).toContain("with the branch it is built on")
    // base landed whole as Rust says it: top lands alone
    setNextSteps({ top: testStep({ kind: "safePush" }, { lands: 1 }) })
    expect(itemOf("top", "safe-push")?.label).toBe("Safe Push")
    expect(findMenuItem(groupsOf("top"), "dry-run")?.description).not.toContain("with the branch it is built on")
  })
})

describe("the items of the branch menu", () => {
  it("says why an item doesn't apply in its description, never in its name, and names every item by a stable id", () => {
    setBranches(synced("auth", null, unpushed, { allCommitsHaveIssueReferences: true }), synced("login", "auth", unpushed))
    setBranchActions("auth", disabled("add-issue-reference", { code: "allReferenced" }))
    const items = menuOf("auth")
    expect(items.filter(item => item.id === undefined).map(item => item.label)).toEqual([])
    expect(items.find(item => item.id === "add-issue-reference")).toMatchObject({
      label: "Add Issue Reference…",
      disabled: true,
      description: "Every commit of the branch has an issue reference",
    })
    // login is stacked on auth: no other branch is left for auth
    expect(items.find(item => item.id === "stack-on")).toMatchObject({ disabled: true, description: "No other branch to stack on" })
    const docs = synced("docs", null, unpushed)
    setBranches(branchSyncStore.getState().branches.auth!, branchSyncStore.getState().branches.login!, docs)
    expect(menuOf("auth").find(item => item.id === "stack-on")).toMatchObject({ children: [{ label: "docs" }] })
    expect(menuOf("auth").find(item => item.id === "stack-on")?.disabled).toBeUndefined()
  })

  it("offers only what Rust offers: no item of an action it doesn't offer, none hidden it does", () => {
    setBranches(synced("auth", null, unpushed))
    offerOnly("auth", "push", "review-changes")
    expect(groupsOf("auth").map(group => group.map(item => item.id))).toEqual([["push"], ["review-changes"], ["copy"]])
  })
})

describe("Stack › of the branch menu", () => {
  it("has the section of the root's whole stack on every branch of the stack, none on a branch of no stack", () => {
    setBranches(synced("auth", null, unpushed), synced("login", "auth", unpushed), synced("oauth", "login", unpushed), synced("docs", null, unpushed))
    offerOnly("stack:auth", "review-whole-stack")
    for (const name of ["auth", "login", "oauth"]) {
      expect(stackOf(name)?.find(item => item.id === "review-whole-stack")).toMatchObject({ label: "Review Whole Stack", section: "Whole Stack" })
    }
    expect(stackOf("docs")).toBeUndefined()
  })

  it("gathers Take Out of Stack, Unstack, Push with Children and the collapse before the whole stack, as Rust offers them", () => {
    setBranches(synced("auth", null, unpushed), synced("login", "auth", unpushed), synced("oauth", "login", unpushed), synced("docs", null, unpushed))
    offerOnly("stack:auth", "review-whole-stack")
    setPushes({ auth: withChildren(["login", "oauth"], true), login: withChildren(["oauth"], true) })
    setBranchActions("auth", ...enabled("take-out", "push-with-children"))
    setBranchActions("login", ...enabled("take-out", "unstack", "push-with-children"))
    setBranchActions("oauth", ...enabled("unstack"))
    const ids = (name: string) => stackOf(name)?.map(item => item.id)
    // the root: only its take out; the middle: both, Take Out first; the leaf: its unstack
    expect(ids("auth")).toEqual(["take-out", "push-with-children", "collapse-stack", "review-whole-stack"])
    expect(ids("login")).toEqual(["take-out", "unstack", "push-with-children", "collapse-stack", "review-whole-stack"])
    expect(ids("oauth")).toEqual(["unstack", "collapse-stack", "review-whole-stack"])
    // the hover says where the branches stacked on it go
    expect(itemOf("auth", "take-out")).toMatchObject({ label: "Take Out of Stack", description: "auth becomes a root of its own, login becomes a root" })
    expect(itemOf("login", "take-out")).toMatchObject({ description: "login becomes a root of its own, oauth is stacked on auth" })
    expect(itemOf("login", "unstack")?.label).toBe("Unstack from auth")
    // the shape group ends with it, Stack On… stays on top
    expect(
      groupsOf("login")
        .find(group => group.some(item => item.id === "rename"))
        ?.map(item => item.id),
    ).toEqual(["rename", "move-to", "stack-on", "stack"])
  })
})

/**
 * The stack of auth that forks (login and session on it), built as its stack branch, each branch with the actions of a
 * branch that lands, the whole stack with its Safe Push and Dry Run, as Rust offers them
 */
function setForkingAuthStack(): void {
  const branches = [synced("auth", null, unpushed), synced("login", "auth", unpushed), synced("session", "auth", unpushed)]
  const branchOrder = branches.map(branch => branch.name)
  const stack: StackBranch = {
    root: "auth",
    branchName: "user/stack/auth",
    members: ["auth", "login", "session"],
    commitCount: 3,
    state: "Built",
    tip: "stack-tip",
    blockedBy: null,
    conflict: null,
    error: null,
    remoteStatus: null,
  }
  const stackBranches = { auth: stack }
  branchSyncStore.setState({
    ...placed({ branches: Object.fromEntries(branches.map(branch => [branch.name, branch])), branchOrder, stackBranches }),
    branchOrder,
    stackBranches,
    pushes: {},
    actions: Object.fromEntries(branches.map(branch => [branch.name, enabled(...LANDING_BRANCH)])),
  })
  offerOnly("stack:auth", "safe-push-whole-stack", "dry-run-whole-stack")
}

describe("the Safe Push of the whole stack in the branch menu", () => {
  it("says what is left of the whole stack as Rust decides it of the table as it is, never what the view of the robots names", () => {
    setForkingAuthStack()
    const rest = { members: ["session"], commitCount: 1, landed: ["auth", "login"], by: [{ branch: "login", robotId: "r1", wholeStack: false }], byOwnRobot: false }
    branchSyncStore.setState({ nextSteps: { "stack:auth": { ...testView(testStep({ kind: "safePush" }, { lands: 1 })), rest } } })
    const item = stackOf("auth")?.find(item => item.id === "safe-push-whole-stack")
    // the target is the readiness's, none in this test
    expect(item?.description).toMatch(/^Lands 1 branch · 1 commit into .* in one Safe Push: session; auth and login landed with login$/)
  })
})

describe("the menu of a root whose row hosts its whole stack", () => {
  it("leads with Safe Push Whole Stack (S), as its slot, once, and offers the root's own start as Safe Push Root Only and Dry Run Root Only, without a key", () => {
    setForkingAuthStack()
    const steps = (hosts: boolean) =>
      branchSyncStore.setState({
        nextSteps: {
          auth: {
            ...testView(testStep({ kind: "safePush" })),
            ...(hosts && { hosted: { node: testView(testStep({ kind: "safePush" }, { lands: 3 })).node, status: { main: null, also: [] } } }),
          },
          "stack:auth": testView(testStep({ kind: "safePush" }, { lands: 3 })),
        },
      })
    steps(true)
    const landing = groupsOf("auth")[0]!
    expect(landing.slice(0, 2).map(item => [item.label, item.kbds])).toEqual([
      ["Safe Push Whole Stack", ["s"]],
      ["Safe Push Root Only", undefined],
    ])
    expect(landing[1]?.description).toMatch(/^Lands only auth into .*, without the branches stacked on it, which the Safe Push of the whole auth stack lands$/)
    expect(itemOf("auth", "dry-run")?.label).toBe("Dry Run Root Only")
    // the start it leads with is not repeated in its section "Whole Stack", which every other branch of the stack has whole
    expect(wholeStackOf("auth")).toEqual(["dry-run-whole-stack"])
    expect(wholeStackOf("login")).toEqual(["safe-push-whole-stack", "dry-run-whole-stack"])
    // the review window of the root names its own start alike
    expect(getBranchReviewItems(branchSyncStore.getState().branches.auth!).find(item => item.id === "safe-push")?.label).toBe("Safe Push Root Only")
    // a root that lands in pieces (a parked branch of its stack) keeps its own Safe Push
    steps(false)
    expect(groupsOf("auth")[0]!.map(item => item.label)[0]).toBe("Safe Push")
    expect(itemOf("auth", "dry-run")?.label).toBe("Dry Run")
  })
})

describe("the branch menu during a sync", () => {
  it("keeps every item during a sync, the rewrites enabled: the session admits them at once; the rest stays as it is", () => {
    setBranches(synced("auth", null, unpushed), synced("docs", null, unpushed))
    const before = menuOf("auth")
    branchSyncStore.setState({ isSyncing: true })
    const items = menuOf("auth")
    expect(items.map(item => [item.id, item.disabled])).toEqual(before.map(item => [item.id, item.disabled]))
    for (const id of ["rename", "move-to", "stack-on", "add-issue-reference", "amend-changes", "unapply", "park", "review-changes", "push"]) {
      expect(items.find(item => item.id === id)?.disabled, id).toBeUndefined()
    }
  })

  it("shows the rewrite that runs in the session running, and says what the start of every other rewrite waits behind", () => {
    setBranches(synced("auth", null, unpushed), synced("docs", null, unpushed))
    const witness = { head: "h", storeTips: { issueGroups: null, stackParents: null, parked: null } }
    branchSyncStore.setState({
      operations: {
        u1: {
          id: "u1",
          intent: { kind: "rewrite", rewrite: "unstack", branchName: "docs", witness },
          resources: [{ kind: "head" }],
          step: { kind: "rewriting" },
          origin: { kind: "thisProcess" },
          moves: [],
        },
      },
    })
    setBranchActions("auth", { id: "rename", availability: { kind: "waits", op: "u1" } }, { id: "park", availability: { kind: "running", op: "u1" } })
    expect(itemOf("auth", "rename")).toMatchObject({ description: "Waits for Unstacking docs…" })
    expect(itemOf("auth", "rename")?.disabled).toBeUndefined()
    expect(itemOf("auth", "park")).toMatchObject({ running: true, disabled: true, description: "Unstacking docs…" })
  })
})

describe("the push of the branch menu", () => {
  /** The items of the menu of `name` that push the branch, or its ancestors with it */
  function pushItems(name: string): MenuItem[] {
    return menuOf(name).filter(item => item.id === "push" || item.label.startsWith("Push Stack"))
  }

  it("is one item named as the push button, pushing the stack as far as the button does", () => {
    setBranches(synced("auth", null, unpushed), synced("login", "auth", unpushed))
    setPushes({ login: { button: true }, auth: { children: { offers: true } } })
    expect(pushItems("login")).toEqual([expect.objectContaining({ id: "push", label: "Push Stack (2 branches)", description: "Pushes auth and login, parents first" })])
    expect(pushItems("auth")).toEqual([expect.objectContaining({ id: "push", label: "Push Branch (1)" })])
    expect(pushItems("auth")[0]?.disabled).toBeUndefined()
  })

  it("offers the push of the branch alone after the push of the stack, as the description of the button does", () => {
    setBranches(synced("auth", null, unpushed), synced("login", "auth", unpushed))
    setPushes({ login: { button: true }, auth: { children: { offers: true } } })
    const items = menuOf("login")
    const push = items.findIndex(item => item.id === "push")
    expect(items[push + 1]).toMatchObject({ id: "push-branch-only", label: "Push login Only", disabled: false })
    expect(items[push + 1]?.kbds).toBeUndefined()
    // a branch whose button pushes it alone has no second way in the menu
    expect(menuOf("auth").some(item => item.id === "push-branch-only")).toBe(false)
  })

  it("pushes the branch alone above an ancestor whose push drops remote commits: that one asks first in its own row", () => {
    const dropping = testRemoteStatus({ commitsAhead: 1, myCommitsAhead: 1, commitsBehind: 1, fastForward: false, unpushedCommits: ["c"], action: forcePush({ drops: true }) })
    setBranches(synced("auth", null, dropping), synced("login", "auth", unpushed))
    setPushes({ login: { action: [] } })
    expect(pushItems("login")).toEqual([expect.objectContaining({ id: "push", label: "Push Branch (1)" })])
    expect(pushItems("auth")).toEqual([expect.objectContaining({ id: "push", label: "Force Push Branch (1)" })])
  })

  it("runs while its push of the stack runs in the session, and waits for another push that holds the branch", () => {
    setBranches(synced("auth", null, unpushed), synced("login", "auth", unpushed))
    setStackPush("login", ["auth", "login"])
    setBranchActions("login", { id: "push", availability: { kind: "running", op: "push" } })
    expect(pushItems("login")).toEqual([expect.objectContaining({ id: "push", running: true, disabled: true, description: "Pushing branch login…" })])
    setBranchActions("auth", disabled("push", { code: "busy", op: "push" }))
    expect(pushItems("auth")).toEqual([expect.objectContaining({ id: "push", disabled: true, description: "Pushing branch login…" })])
  })

  it("is Push Rebased Branch of a branch only rebuilt on a newer baseline, saying what it moves onto the current master", () => {
    const rebuilt = testRemoteStatus({ remoteTip: "tip", fastForward: false, olderBase: true })
    setBranches(synced("auth", null, rebuilt), synced("login", "auth", rebuilt))
    branchSyncStore.setState({ baselineBranch: "origin/master" })
    setPushes({ auth: { rebased: ["auth"] }, login: { rebased: ["auth", "login"] } })
    expect(pushItems("auth")).toEqual([
      expect.objectContaining({
        id: "push",
        label: "Push Rebased Branch",
        description: "The remote has these commits on an older master: the push replaces them with their copies on the current one. Nothing is dropped.",
      }),
    ])
    expect(pushItems("auth")[0]?.disabled).toBeUndefined()
    expect(pushItems("login")).toEqual([
      expect.objectContaining({ id: "push", label: "Push Rebased Branch", description: "Pushes auth and login, parents first: the remote has their commits on an older master." }),
    ])
    // pushed: up to date on the current baseline, as Rust says it
    setPushes({})
    setBranchActions("auth", disabled("push", { code: "upToDate" }))
    expect(pushItems("auth")).toEqual([expect.objectContaining({ id: "push", label: "Push Branch", disabled: true, description: "The remote branch is up to date" })])
    branchSyncStore.setState({ baselineBranch: null })
  })

  it("is disabled with the reason Rust gives: a branch the last sync did not build names the status of its row, not up to date", () => {
    setBranches({ ...synced("auth", null, unpushed), status: "MergeConflict", hasError: true, statusText: "merge conflict" })
    setBranchActions("auth", disabled("push", { code: "syncFailed", problem: null }))
    expect(pushItems("auth")).toEqual([expect.objectContaining({ id: "push", disabled: true, description: "The branch failed to sync: merge conflict" })])
    setBranchActions("auth", disabled("push", { code: "upToDate" }))
    expect(pushItems("auth")).toEqual([expect.objectContaining({ id: "push", disabled: true, description: "The remote branch is up to date" })])
  })
})

describe("Push with Children in the branch menu", () => {
  const pushed = testRemoteStatus({ remoteTip: "tip" })

  function pushWithChildren(name: string): MenuItem | undefined {
    return itemOf(name, "push-with-children")
  }

  it("takes the stack branch of the whole stack of a root along, counted and named, and says why it doesn't in Rust's words", () => {
    const stackBranch = (remoteStatus: RemoteStatus): StackBranch => ({
      root: "auth",
      branchName: "user/stack/auth",
      members: ["auth", "login", "session"],
      commitCount: 3,
      state: "Built",
      tip: "stack-tip",
      blockedBy: null,
      conflict: null,
      error: null,
      remoteStatus,
    })
    setBranches(synced("auth", null, pushed), synced("login", "auth", pushed), synced("session", "auth", pushed))
    branchSyncStore.setState({ stackBranches: { auth: stackBranch(testRemoteStatus({ exists: false, commitsAhead: 3, remoteTip: null, action: CREATE })) } })
    setPushes({ auth: withChildren([], false, { stackBranch: { kind: "unpublished" } }) })
    setBranchActions("auth", disabled("push-with-children", { code: "nothingBeyond", why: { kind: "stackBranch", along: { kind: "unpublished" } } }))
    // not on the remote and no pull request: the branches are, and "Nothing to push" would not be true
    expect(pushWithChildren("auth")).toMatchObject({
      label: "Push with Children",
      disabled: true,
      description: "The branches of the stack are on the remote. Its stack branch goes there with the pull request or the Safe Push of the whole stack",
    })
    branchSyncStore.setState({ stackBranches: { auth: stackBranch(testRemoteStatus({ commitsAhead: 1, unpushedCommits: ["c"], remoteTip: "old", action: PUSH })) } })
    setPushes({ auth: withChildren([], true, { stackBranch: { kind: "along" } }) })
    setBranchActions("auth", enabled("push-with-children")[0]!)
    expect(pushWithChildren("auth")).toMatchObject({ label: "Push with Children (the whole stack branch)", description: "Also pushes the whole stack branch user/stack/auth" })
    setPushes({ auth: withChildren(["login"], true, { stackBranch: { kind: "along" } }) })
    expect(pushWithChildren("auth")).toMatchObject({ label: "Push with Children (2 branches)" })
    expect(pushWithChildren("auth")?.disabled).toBeUndefined()
  })

  it("is offered in Stack › where Rust offers it, with its label of what it pushes, and the stack push over it", () => {
    setBranches(synced("auth", null, pushed), synced("login", "auth", unpushed), synced("docs", null, unpushed))
    setPushes({ auth: withChildren(["login"], true) })
    setBranchActions("auth", enabled("push-with-children")[0]!)
    // the stack of the branch gathers it: the landing group keeps only the push of the branch
    expect(stackOf("auth")?.[0]).toMatchObject({ id: "push-with-children", label: "Push with Children (login)" })
    expect(groupsOf("auth")[0]!.some(item => item.id === "push-with-children")).toBe(false)
    // a branch without children has nothing to push with them
    expect(menuOf("login").some(item => item.id === "push-with-children")).toBe(false)
    setStackPush("login", ["login"])
    setBranchActions("auth", disabled("push-with-children", { code: "busy", op: "push" }))
    expect(pushWithChildren("auth")).toMatchObject({ disabled: true, description: "Pushing branch login…" })
  })
})

describe("Ungroup of the branch menu", () => {
  /** A synced commit `id` whose subject Rust split into `prefix` and the issue key of the rest */
  function commitOf(id: string, prefix: string | null, issueKey: string | null): SyncedCommit {
    return { ...testTip(id), subjectParts: testSubject(id, { prefix, issueKey }) }
  }

  /** The structure of a branch whose commits a move back takes into the branches of `waysBack`, as Rust names them */
  function goingBack(waysBack: Record<string, WayBack>): Partial<Branch> {
    return { structure: { ...ROOT_STRUCTURE, waysBack } }
  }

  it("is offered where Rust offers it, named by where a move back takes the commits, as Rust names it", () => {
    const into = (to: string, leavesIssueGroup = false): WayBack => ({ to, leavesIssueGroup })
    setBranches(
      // an issue branch: its commits are where their key groups them
      synced("ABC-1", null, unpushed, { origin: "Issue", commits: [commitOf("issue", null, "ABC-1")] }),
      // a prefix branch whose commits all go to the unassigned commits, and one whose commits go to several branches
      synced("lexer", null, unpushed, { commits: [commitOf("lexer-a", "lexer", null), commitOf("lexer-b", "lexer", null)] }),
      synced("tokens", null, unpushed, {
        commits: [commitOf("tokens-a", "tokens", "ABC-2"), commitOf("tokens-b", "tokens", "ABC-3")],
        ...goingBack({ "tokens-a-original": into("ABC-2"), "tokens-b-original": into("ABC-3") }),
      }),
      // a prefix branch whose commit goes to the issue group of its key
      synced("cache", null, unpushed, { commits: [commitOf("cache-a", "cache", "ABC-4")], ...goingBack({ "cache-a-original": into("parser") }) }),
      // issue groups: of two issues, and of one
      synced("grammar", null, unpushed, {
        origin: "IssueGroup",
        commits: [commitOf("grammar-a", null, "ABC-5"), commitOf("grammar-b", null, "ABC-6")],
        ...goingBack({ "grammar-a-original": into("ABC-5", true), "grammar-b-original": into("ABC-6", true) }),
      }),
      synced("maps", null, unpushed, { origin: "IssueGroup", commits: [commitOf("maps-a", null, "ABC-7")], ...goingBack({ "maps-a-original": into("ABC-7", true) }) }),
      // a branch nothing moves back: no prefix, and no issue group puts its key into it
      synced("docs", null, unpushed, { origin: "IssueGroup", commits: [commitOf("docs-a", null, "ABC-8")] }),
    )
    // Rust offers Ungroup of every branch but the issue branch and the branch nothing moves back
    for (const name of ["lexer", "tokens", "cache", "grammar", "maps"]) {
      setBranchActions(name, ...enabled("ungroup"))
    }
    expect(itemOf("ABC-1", "ungroup")).toBeUndefined()
    expect(itemOf("lexer", "ungroup")?.label).toBe("Ungroup: Move to Unassigned")
    expect(itemOf("tokens", "ungroup")?.label).toBe("Ungroup")
    expect(itemOf("cache", "ungroup")?.label).toBe("Ungroup: Move Back to parser")
    expect(itemOf("grammar", "ungroup")?.label).toBe("Ungroup")
    expect(itemOf("maps", "ungroup")?.label).toBe("Ungroup: Move Back to ABC-7")
    expect(itemOf("docs", "ungroup")).toBeUndefined()
  })
})

describe("the order of the branch menu", () => {
  /** The ids of each group, a submenu as its id */
  function idsOf(name: string): (string | undefined)[][] {
    return groupsOf(name).map(group => group.map(item => item.id))
  }

  it("leads with Safe Push, keeps every keyed item on top and puts the rarer starts and the copies into submenus", () => {
    setBranches(synced("auth", null, unpushed), synced("docs", null, unpushed))
    expect(idsOf("auth")).toEqual([
      ["safe-push", "patronus", "push"],
      ["review-changes", "create-pull-request"],
      ["rename", "move-to", "stack-on"],
      ["amend-changes", "add-issue-reference"],
      ["park", "unapply"],
      ["copy"],
    ])
    const patronus = groupsOf("auth")
      .flat()
      .find(item => item.id === "patronus")
    expect(patronus?.children?.map(item => item.id)).toEqual(["safe-push-with-profile", "dry-run", "check-approvals"])
    const copy = groupsOf("auth")
      .flat()
      .find(item => item.id === "copy")
    expect(copy?.children?.map(item => item.id)).toEqual(["copy-full-branch-name", "copy-branch-name"])
    // the keys of the row run what the menu lists, a submenu's item too
    for (const id of ["safe-push", "push", "review-changes", "move-to", "copy-full-branch-name", "dry-run"]) {
      expect(findMenuItem(groupsOf("auth"), id)?.id).toBe(id)
    }
    expect(findMenuItem(groupsOf("auth"), "patronus")).toBeUndefined()
  })

  it("offers Safe Push Without Review… in Patronus › below the disabled Safe Push With Profile… where the approvals count only in a pull request the branch lacks", () => {
    setBranches(synced("auth", null, unpushed))
    const own = { code: "step" } as const
    setNextSteps({
      auth: testStep(
        { kind: "createPullRequest", groups: [missingGroup("IJPL Code Platform")], stack: null, repository: true },
        { safePush: own, withoutReview: { blocker: null } },
      ),
    })
    const blocker = { code: "step", blocker: own } as const
    setBranchActions("auth", disabled("safe-push", blocker), disabled("safe-push-with-profile", blocker), ...enabled("safe-push-without-review"))
    expect(itemOf("auth", "patronus")?.children?.map(item => item.id)).toEqual(["safe-push-with-profile", "safe-push-without-review", "dry-run", "check-approvals"])
    expect(itemOf("auth", "safe-push-with-profile")).toMatchObject({ disabled: true, description: "Code owners must approve in a pull request: IJPL Code Platform" })
    expect(itemOf("auth", "safe-push-without-review")?.disabled).not.toBe(true)
  })

  it("lists Squash N Fixups… after the rewrites of the commits where Rust offers it, counted by the plan of the table", () => {
    setBranches(synced("auth", null, unpushed))
    const fixup = (commitId: string) => ({ commitId, subject: "fixup! Add login", subjectParts: testSubject("Add login", { autosquash: "fixup! " }), kind: "Fixup" as const })
    const group = { target: "t1", targetSubject: "(auth) Add login", targetParts: testSubject("Add login", { prefix: "auth" }), branch: "auth", folded: [fixup("f1"), fixup("f2")] }
    branchSyncStore.setState({ fixups: { groups: [group], orphans: [] } })
    setBranchActions("auth", ...enabled("squash-fixups"))
    expect(idsOf("auth")[3]).toEqual(["amend-changes", "add-issue-reference", "squash-fixups"])
    expect(itemOf("auth", "squash-fixups")?.label).toBe("Squash 2 Fixups…")
    branchSyncStore.setState({ fixups: NO_FIXUP_PLAN })
  })

  it("starts with the push off Patronus, where Rust offers no start of Patronus", () => {
    setBranches(synced("auth", null, unpushed))
    offerOnly("auth", ...LANDING_BRANCH.filter(id => !["safe-push", "safe-push-with-profile", "dry-run", "check-approvals"].includes(id)))
    expect(idsOf("auth")[0]).toEqual(["push"])
    expect(menuOf("auth").some(item => item.id === "patronus" || item.id === "safe-push")).toBe(false)
  })

  it("offers Safe Push disabled until Patronus answers, and Create Pull Request… until GitHub lists the pull requests, as the review window does", () => {
    setBranches(synced("auth", null, unpushed))
    setNextSteps({ auth: pendingStep("patronus") })
    setBranchActions("auth", disabled("safe-push", { code: "step", blocker: { code: "step" } }), disabled("create-pull-request", { code: "pending", fact: "pullRequests" }))
    expect(itemOf("auth", "safe-push")).toMatchObject({ disabled: true, description: "Waits for the answer of Patronus" })
    expect(getBranchReviewItems(branchSyncStore.getState().branches["auth"]!).find(item => item.id === "safe-push")).toMatchObject({
      disabled: true,
      description: "Waits for the answer of Patronus",
    })
    expect(itemOf("auth", "create-pull-request")).toMatchObject({ disabled: true, description: "Waits for GitHub to list the pull requests" })
  })

  it("moves a branch with Move to… alone: the form offers the existing branches", () => {
    setBranches(synced("auth", null, unpushed), synced("docs", null, unpushed))
    expect(itemOf("auth", "move-to")).toMatchObject({ label: "Move to…", kbds: ["m"] })
    expect(menuOf("auth").some(item => item.id === "move-to-existing")).toBe(false)
  })
})
