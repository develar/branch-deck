/**
 * What a drag of whole branches does where it is dropped, beside the move of their commits onto another branch
 * ([Move Commits](../../openspec/specs/branch/move-commits/spec.md#drag-and-drop)): the Parked card and the park zone of the drag
 * bar park them, the unpark zone unparks them, the "Stack on" chip of a row stacks the branch there, the stack-off zone
 * takes it out of its stack (Take Out of Stack of a branch others are stacked on, else Unstack). Each answer takes the branches or refuses them with the reason the target shows, the reason the menu
 * gives for the same action (Rust's, with the operations of the session laid over it). A drop during a sync or while a
 * rewrite of the repository runs is taken: its rewrite goes to the session at once and waits there in the queue.
 */
import type { ActionId } from "@/lib/bindings"
import type { ParkedState } from "@/lib/parked"
import type { Branch } from "@/stores/branch-sync"

/** What a drop decides by: the branches as the last sync left them, and their actions as Rust decides them */
export interface BranchDropFacts {
  branch: (name: string) => Branch | undefined
  parked: (name: string) => ParkedState | null
  /**
   * Why the action `id` of the branch `name` can't start now, as its menu says it (`domain_policy::actions`: its
   * reason, or that it runs); null while its start goes to the session, undefined while the branch doesn't offer it
   */
  blocker: (name: string, id: ActionId) => string | null | undefined
  /** The branches stacked on `name`, directly or further down */
  descendants: (name: string) => readonly string[]
}

/** A drop target's answer: the branches it acts on, or why it refuses the drag ("Cannot park auth: …") */
export type BranchDrop = { readonly names: readonly string[] } | { readonly refusal: string }

/**
 * The move of the dragged commits into the branch `target` of a row, or back out of the branches (`target` null):
 * a row of the Parked card leaves a drag of branches that land to the card, which parks them (null). Refused for a drag
 * of whole branches while one of them can't be rewritten, as Move to… of their menu says (`blocker`); a drag of commit
 * rows moves during a sync, as Move to… of a commit
 */
export function moveDrop(branches: readonly string[], target: string | null, facts: BranchDropFacts): BranchDrop | null {
  if (target !== null && branches.length > 0 && facts.parked(target) !== null && showsParkDrop(branches, facts)) {
    return null
  }
  for (const name of branches) {
    const branch = facts.branch(name)
    const blocker = branch === undefined ? "The branch is gone" : facts.blocker(name, "move-to")
    if (blocker != null) {
      return { refusal: `Cannot move ${name} ${target === null ? "back" : `to ${target}`}: ${blocker}` }
    }
  }
  return { names: branches }
}

/** Whether the Parked card takes a drag of `names`: some of them land, not all are parked already */
export function showsParkDrop(names: readonly string[], facts: BranchDropFacts): boolean {
  return names.some(name => facts.parked(name) === null)
}

/**
 * The park of the dragged branches that land; those parked already stay as they are. Refused when all of them are
 * parked, or when one that lands can't be parked now, as Park Branch… of its menu says (`blocker`)
 */
export function parkDrop(names: readonly string[], facts: BranchDropFacts): BranchDrop {
  const landing = names.filter(name => facts.parked(name) === null)
  const [only] = names
  if (landing.length === 0) {
    return { refusal: names.length === 1 && only !== undefined ? `Cannot park ${only}: It is parked already` : "Cannot park: They are parked already" }
  }
  for (const name of landing) {
    const branch = facts.branch(name)
    const blocker = branch === undefined ? "The branch is gone" : facts.blocker(name, "park")
    if (blocker != null) {
      return { refusal: `Cannot park ${name}: ${blocker}` }
    }
  }
  return { names: landing }
}

/** Whether the unpark zone takes a drag of `names`: some of them are parked */
export function showsUnparkDrop(names: readonly string[], facts: BranchDropFacts): boolean {
  return names.some(name => facts.parked(name) !== null)
}

/**
 * The unpark of the dragged parked branches that have a line of their own; those that land stay as they are. A branch
 * parked with its parent goes along when the parent is dragged too, else the drag is refused: it carries the commits of
 * its parent, which only an unpark of the parent lets land
 */
export function unparkDrop(names: readonly string[], facts: BranchDropFacts): BranchDrop {
  const own: string[] = []
  for (const name of names) {
    const parked = facts.parked(name)
    if (parked === null) {
      continue
    }
    if (parked.with === null) {
      own.push(name)
    } else if (!names.includes(parked.with)) {
      return { refusal: `Cannot unpark ${name}: It carries the commits of parked ${parked.with}, drag ${parked.with} here` }
    }
  }
  return own.length === 0 ? { refusal: "Cannot unpark: None of them is parked" } : { names: own }
}

/** The Stack On blocker common to a stack drop and Stack Together; undefined means its action is not available */
function stackBlocker(names: readonly string[], facts: BranchDropFacts): { readonly name: string; readonly reason: string } | null | undefined {
  for (const name of names) {
    if (facts.branch(name) === undefined) {
      return undefined
    }
    const blocker = facts.blocker(name, "stack-on")
    if (blocker === undefined) {
      return undefined
    }
    if (blocker !== null) {
      return { name, reason: blocker }
    }
  }
  return null
}

/**
 * The stack of the one dragged branch `name` on `target`, as "Stack On…" of its menu: null where the chip doesn't show
 * (more than one branch dragged, the row of the branch itself); refused on a branch stacked on it
 * (a cycle), on its parent already, or while Stack On… of its menu can't run (`blocker`: a stack problem lets its fixes
 * run)
 */
export function stackOnDrop(names: readonly string[], target: string, facts: BranchDropFacts): BranchDrop | null {
  const [name] = names
  if (names.length !== 1 || name === undefined || name === target) {
    return null
  }
  const branch = facts.branch(name)
  if (branch === undefined) {
    return null
  }
  if (branch.stack?.declaredParent === target) {
    return { refusal: `Cannot stack ${name} on ${target}: It is stacked on ${target} already` }
  }
  if (facts.descendants(name).includes(target)) {
    return { refusal: `Cannot stack ${name} on ${target}: ${target} is stacked on it` }
  }
  const blocker = stackBlocker(names, facts)
  if (blocker === undefined) {
    return null
  }
  return blocker === null ? { names } : { refusal: `Cannot stack ${name} on ${target}: ${blocker.reason}` }
}

/** Stack the selected branches together; stack availability and blockers are the same as Stack On… */
export function stackTogetherDrop(names: readonly string[], facts: BranchDropFacts): BranchDrop | null {
  if (names.length < 2) {
    return null
  }
  const blocker = stackBlocker(names, facts)
  if (blocker === undefined) {
    return null
  }
  return blocker === null ? { names } : { refusal: `Cannot stack ${blocker.name}: ${blocker.reason}` }
}

/**
 * What the drop of the one dragged branch on the stack-off zone runs, as its menu offers it: "take-out" of a branch
 * others are stacked on (it alone leaves the stack), else "unstack" of a stacked one or of one a stack problem offers it
 * to; null where the zone doesn't show (more than one branch dragged, a branch whose menu offers neither)
 */
export function stackOffAction(names: readonly string[], facts: BranchDropFacts): "take-out" | "unstack" | null {
  const [name] = names
  if (names.length !== 1 || name === undefined || facts.branch(name) === undefined) {
    return null
  }
  if (facts.blocker(name, "take-out") !== undefined) {
    return "take-out"
  }
  return facts.blocker(name, "unstack") === undefined ? null : "unstack"
}

/**
 * The drop of the one dragged branch on the stack-off zone (`stackOffAction`): null where the zone doesn't show;
 * refused while its action can't run, as its menu says (`blocker`)
 */
export function stackOffDrop(names: readonly string[], facts: BranchDropFacts): BranchDrop | null {
  const action = stackOffAction(names, facts)
  const [name] = names
  const branch = name === undefined ? undefined : facts.branch(name)
  if (action === null || name === undefined || branch === undefined) {
    return null
  }
  const blocker = facts.blocker(name, action)
  return blocker == null ? { names } : { refusal: `${formatStackOffCannot(action, branch)}: ${blocker}` }
}

/** "Take auth Out of Stack", "Unstack auth from core", "Unstack auth": what the drop on the stack-off zone does */
export function formatStackOff(action: "take-out" | "unstack", branch: Branch): string {
  const parent = branch.stack?.declaredParent ?? null
  return action === "take-out" ? `Take ${branch.name} Out of Stack` : parent === null ? `Unstack ${branch.name}` : `Unstack ${branch.name} from ${parent}`
}

function formatStackOffCannot(action: "take-out" | "unstack", branch: Branch): string {
  const parent = branch.stack?.declaredParent ?? null
  return action === "take-out" ? `Cannot take ${branch.name} out of the stack` : parent === null ? `Cannot unstack ${branch.name}` : `Cannot unstack ${branch.name} from ${parent}`
}
