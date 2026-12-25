// The ways out of a refusal as items: a button of the popover of a start, the action of its toast, an item under the
// disabled one of a menu. Rust decides which (`domain_policy::exits`), `presentExit` words them, this runs them.
import { unparkBranch } from "@/hooks/useParkBranch"
import type { Exit, LandFact } from "@/lib/bindings"
import type { PatronusRobot } from "@/lib/bindings"
import type { PullRequest } from "@/lib/bindings"
import type { MenuItem, MenuItemGroups } from "@/lib/menu"
import { actionOfItem } from "@/lib/menu"
import { openRobot } from "@/lib/patronus"
import { openPullRequest } from "@/lib/pull-request"
import { stackReadinessKey, stackRootOfReadinessKey } from "@/lib/whole-stack"
import { refreshSessionFacts } from "@/model/store"
import { presentExit, retriedFamily } from "@/presenters/exits"
import { subjectKeyOf } from "@/presenters/remote-commits"
import { branchSyncStore, syncBranches } from "@/stores/branch-sync"
import { getRobot } from "@/stores/patronus"
import { getPullRequest, getStackPullRequest } from "@/stores/pull-requests"
import { requestRemoteCommits } from "@/stores/remote-commits"
import { getSelectedRepositoryPath } from "@/stores/repository"
import { revealSubject } from "@/stores/reveal-subject"
import { runUpdateProject } from "@/stores/update-project"

/** The ways out that are starts of their own, which the module of the starts runs (`useSafePush.ts`) */
export interface ExitStarts {
  readonly landInPieces: (root: string) => void
  readonly pushAlone: (key: string) => void
  readonly showReview: (key: string) => void
}

/** The pull request `number` among those of the rows and of the whole stacks */
function findPullRequest(number: number): PullRequest | undefined {
  const { branches, stackBranches } = branchSyncStore.getState()
  for (const name of Object.keys(branches)) {
    const found = getPullRequest(name)
    if (found?.number === number) {
      return found
    }
  }
  for (const root of Object.keys(stackBranches)) {
    const found = getStackPullRequest(root)
    if (found?.number === number) {
      return found
    }
  }
  return undefined
}

/** What `exit` of a refusal of `key` runs; null when the object it opens is not listed any more */
function runOf(exit: Exit, key: string, starts: ExitStarts): (() => void) | null {
  switch (exit.kind) {
    case "showBranch":
      return () => revealSubject({ kind: "branch", name: exit.branch })
    case "unpark":
      return () => void unparkBranch(exit.branch)
    case "openPullRequest": {
      const pullRequest = findPullRequest(exit.number)
      return pullRequest === undefined ? null : () => openPullRequest(pullRequest)
    }
    case "openRobot": {
      const robot = getRobot(exit.robotId)
      return robot === undefined ? null : () => openRobot(robot)
    }
    case "reviewRemoteCommits":
      return () => requestRemoteCommits({ key: subjectKeyOf(exit.subject) })
    case "landInPieces":
      return () => starts.landInPieces(exit.root)
    case "pushAlone":
      return () => starts.pushAlone(key)
    case "showReview":
      return () => starts.showReview(key)
    case "updateProject":
      return () => void runUpdateProject()
    case "sync":
      return () => void syncBranches("manual")
  }
}

/** The items of `exits`, the ways out of a refusal of `key` (a branch, `stack:<root>` a whole stack), in their order */
export function exitItems(exits: readonly Exit[], key: string, starts: ExitStarts): MenuItem[] {
  return exits.flatMap(exit => {
    const run = runOf(exit, key, starts)
    const { id, label, icon } = presentExit(exit)
    return run === null ? [] : [{ id, label, icon, onSelect: run }]
  })
}

/** The robot is of `key` itself, whose menu opens it with its own item */
function isRobotOf(robot: PatronusRobot | undefined, key: string): boolean {
  return robot !== undefined && (robot.stackRoot == null ? robot.branchName : stackReadinessKey(robot.stackRoot)) === key
}

/** The menu of `key` has what `exit` does as an item of its own: `offered`, the actions of its items that can run */
function isOffered(exit: Exit, key: string, offered: ReadonlySet<string>): boolean {
  switch (exit.kind) {
    case "showBranch":
      // its own row, or the root whose menu this is
      return exit.branch === key || exit.branch === stackRootOfReadinessKey(key)
    case "unpark":
      return offered.has("unpark")
    case "openPullRequest":
      return offered.has("open-pull-request")
    case "openRobot":
      return offered.has("open-robot") && isRobotOf(getRobot(exit.robotId), key)
    case "reviewRemoteCommits":
      return offered.has("review-remote-commits") || offered.has("pick-remote-commits")
    case "landInPieces":
      return offered.has("safe-push-main-line")
    case "pushAlone":
    case "showReview":
      // "Push Branch" and the approvals have their items in every menu that says so
      return true
    case "updateProject":
    case "sync":
      return false
  }
}

function collectOffered(items: readonly MenuItem[], into: Set<string>): void {
  for (const item of items) {
    const action = actionOfItem(item.id)
    if (action !== undefined && item.disabled !== true) {
      into.add(action)
    }
    collectOffered(item.children ?? [], into)
  }
}

/**
 * `groups`, the menu of `key`, with the ways out of its disabled items: each under the first item it helps, once, and
 * none the menu offers itself
 */
export function withExits(groups: MenuItemGroups, key: string, starts: ExitStarts): MenuItemGroups {
  const offered = new Set<string>()
  for (const group of groups) {
    collectOffered(group, offered)
  }
  const shown = new Set<string>()
  const expand = (item: MenuItem): MenuItem[] => {
    const { exits, ...rest } = item
    const own = rest.children === undefined ? rest : { ...rest, children: rest.children.flatMap(expand) }
    const missing = exits === undefined ? [] : exits.filter(exit => !isOffered(exit, key, offered) && !shown.has(presentExit(exit).id))
    const ways = exitItems(missing, key, starts)
    for (const way of ways) {
      shown.add(way.id!)
    }
    // a menu that groups its items by sections keeps them where the disabled one stands
    return [own, ...ways.map(way => (rest.section === undefined ? way : { ...way, section: rest.section }))]
  }
  return groups.map(group => group.flatMap(expand))
}

/** Reads `fact` of a start of `key` again after its read failed: the popover follows the answer */
export async function retryLandFact(fact: LandFact, key: string): Promise<void> {
  const repositoryPath = getSelectedRepositoryPath()
  const family = retriedFamily(fact)
  if (family === null) {
    await syncBranches("manual")
  } else {
    await refreshSessionFacts(repositoryPath, family, "manual", family === "readiness" ? key : undefined)
  }
}
