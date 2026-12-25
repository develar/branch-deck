// @spec openspec/specs/branch/branch-row/spec.md
// @spec openspec/specs/branch/whole-stack/spec.md
// Every action Rust offers of a branch or of a whole stack is in the menu of that subject: an action the page forgets
// (Cancel Auto-Merge of a whole stack once was) fails here. Rust writes whose each action is (`ofBranch`, `ofStack` of
// the catalog, `owner_of` of its table test)
import { afterEach, describe, expect, it, vi } from "vite-plus/test"
import { getBranchContextMenuItems } from "@/hooks/useBranchContextActions"
import { getWholeStackMenu } from "@/hooks/useWholeStackActions"
import type { ActionId } from "@/lib/bindings"
import type { MenuItem, MenuItemGroups } from "@/lib/menu"
import { actingMenuItems, actionOfItem } from "@/lib/menu"
import type { StackBranch } from "@/stores/branch-sync"
import { branchSyncStore } from "@/stores/branch-sync"
import { placed, testBranch, testTip } from "@/stores/test-branch"
import { enabled, setActions } from "@/test-support/actions"
import { setNextSteps, testStep } from "@/test-support/next-step"
import { openPullRequest } from "@/test-support/pull-request"

vi.mock("@/stores/repository", () => import("@/test-support/selected-repository-mock"))
vi.mock("@/stores/pull-requests", async importOriginal => ({
  ...(await importOriginal<typeof import("@/stores/pull-requests")>()),
  getPullRequest: () => openPullRequest("login", {}),
  getStackPullRequest: () => openPullRequest("auth", { number: 12 }),
}))

const catalog = Object.values(import.meta.glob<{ ofBranch: ActionId[]; ofStack: ActionId[] }>("/crates/domain-policy/actions.json", { eager: true, import: "default" }))[0]!

/** The auth stack, which forks (login and session on auth) and whose stack branch the sync built */
function setForkingStack(stack: Partial<StackBranch> = {}): void {
  const branches = Object.fromEntries(
    [testBranch("auth", null), testBranch("login", "auth"), testBranch("session", "auth")].map(it => [it.name, { ...it, commits: [testTip(it.name)], commitCount: 1 }]),
  )
  const branchOrder = Object.keys(branches)
  const built: StackBranch = {
    root: "auth",
    branchName: "user/stack/auth",
    members: branchOrder,
    commitCount: 3,
    state: "Built",
    tip: "stack-tip",
    blockedBy: null,
    conflict: null,
    error: null,
    remoteStatus: null,
    ...stack,
  }
  const stackBranches = { auth: built }
  const pushes = { auth: { children: { order: branchOrder, offers: true } }, login: { children: { order: ["login"], offers: true } } }
  branchSyncStore.setState({ ...placed({ branches, branchOrder, stackBranches }), branchOrder, stackBranches, pushes })
  setNextSteps({ auth: testStep({ kind: "safePush" }), login: testStep({ kind: "safePush" }), "stack:auth": testStep({ kind: "safePush" }) })
}

/** What Rust offers `id` of login for: login parked, with a need it declared; nothing for the rest */
function setLoginState(id: ActionId): void {
  const { branches } = branchSyncStore.getState()
  const login = branches.login!
  const structure = { ...login.structure, needs: ["docs"], parked: id === "unpark" ? { note: "", with: null } : null }
  branchSyncStore.setState({ branches: { ...branches, login: { ...login, structure } } })
}

/** The actions of the items of `groups`, a submenu ("Stack On…") and its items too */
function actionsIn(groups: MenuItemGroups): (string | undefined)[] {
  const all = (item: MenuItem): MenuItem[] => [item, ...(item.children ?? []).flatMap(all)]
  return groups
    .flat()
    .flatMap(all)
    .map(item => actionOfItem(item.id))
}

afterEach(() => {
  branchSyncStore.setState({ branches: {}, branchOrder: [], nextSteps: {}, actions: {}, stackBranches: {}, pushes: {} })
})

describe("the menus of a branch and of a whole stack", () => {
  it("shows every action Rust offers of the branch", () => {
    setForkingStack()
    // the retarget is the item of the step, which says from where to where
    setNextSteps({ login: testStep({ kind: "retarget", number: 7, base: "auth" }) })
    for (const id of catalog.ofBranch) {
      setLoginState(id)
      setActions({ login: enabled(id) })
      const shown = actionsIn(getBranchContextMenuItems(branchSyncStore.getState().branches.login!, () => {}))
      expect(shown, id).toContain(id)
    }
  })

  it("shows every action Rust offers of the whole stack, each once", () => {
    // the main line starts alone only while the stack branch is not built
    for (const id of catalog.ofStack) {
      setForkingStack(id === "safe-push-main-line" ? { state: "Conflict" } : {})
      setActions({ "stack:auth": enabled(id) })
      const shown = actionsIn(getWholeStackMenu("auth", { withPush: true, landInPieces: true }))
      expect(
        shown.filter(it => it === id),
        id,
      ).toHaveLength(1)
    }
  })

  it("names the items of the whole stack as its own in the menu of a branch, so a key of the row never meets them, and copies its names", () => {
    setForkingStack()
    setActions({ login: enabled("safe-push", "review-changes"), "stack:auth": enabled("safe-push", "review-changes", "check-approvals") })
    const items = actingMenuItems(getBranchContextMenuItems(branchSyncStore.getState().branches.login!, () => {}))
    const ids = items.map(item => item.id)
    expect(ids.filter(id => id === "safe-push" || id === "copy-full-branch-name")).toHaveLength(2)
    expect(new Set(ids).size).toBe(ids.length)
    const own = items.filter((item: MenuItem) => item.id?.startsWith("stack:") === true)
    expect(own.map(item => item.id)).toEqual(expect.arrayContaining(["stack:safe-push", "stack:review-changes", "stack:check-approvals", "stack:copy-full-branch-name"]))
    expect(own.every(item => item.kbds === undefined)).toBe(true)
  })

  it("disables the copies of the names of a stack branch no sync built, with why", () => {
    setForkingStack({ state: "Conflict", tip: null })
    const copies = actingMenuItems(getWholeStackMenu("auth", { withPush: true })).filter(item => item.id?.startsWith("stack:copy-") === true)
    expect(copies.map(item => [item.id, item.disabled === true, item.description])).toEqual([
      ["stack:copy-full-branch-name", true, "No sync built the stack branch of the whole auth stack yet"],
      ["stack:copy-branch-name", true, "No sync built the stack branch of the whole auth stack yet"],
      ["stack:copy-pull-request-link", false, undefined],
    ])
  })
})
