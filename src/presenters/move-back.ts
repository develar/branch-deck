// The page's words of a move back of commits (openspec/specs/branch/move-commits/spec.md, "Context menus: The branch menu
// offers Ungroup", "Context menus: The commit menu offers Move to…, Move to Existing and the way back"): Ungroup of a
// branch, the way back of a selection, a drop on the unassigned commits. Rust decides where each commit goes
// (`domain_policy::move_back`, `BranchStructure.waysBack`) and whether Ungroup is offered; these only word it.
import type { Commit, WayBack } from "@/lib/bindings"

/** The branch a move back takes a commit into, by its id (the ways back of its branches, `BranchStructure.waysBack`) */
export type WaysBack = Readonly<Record<string, WayBack>>

/**
 * Where a move back takes `commit` as Rust names it: the branch of its way back, else, of a commit with a prefix, the
 * unassigned commits (`null`), which the view does not list; `undefined` for a commit without a way back
 */
function destinationOf(commit: Commit, waysBack: WaysBack): WayBack | { to: null; leavesIssueGroup: false } | undefined {
  return waysBack[commit.originalHash] ?? (commit.subjectParts.prefix === null ? undefined : { to: null, leavesIssueGroup: false })
}

/**
 * What a move back of `commits` does: "Move Back to ‹branch›" or "Move to Unassigned" where they all go to one place,
 * else "Move Back" when one of them leaves an issue group and "Remove Prefix" when only prefixes go; null when none has
 * a way back
 */
export function formatMoveBack(commits: readonly Commit[], waysBack: WaysBack): string | null {
  const places = new Set<string | null>()
  let leavesIssueGroup = false
  for (const commit of commits) {
    const way = destinationOf(commit, waysBack)
    if (way !== undefined) {
      places.add(way.to)
      leavesIssueGroup ||= way.leavesIssueGroup
    }
  }
  if (places.size === 0) {
    return null
  }
  if (places.size > 1) {
    return leavesIssueGroup ? "Move Back" : "Remove Prefix"
  }
  const [place] = places
  return place == null ? "Move to Unassigned" : `Move Back to ${place}`
}

/**
 * "Ungroup" of a branch whose commits go back to several places, "Ungroup: Move Back to ‹branch›" or "Ungroup: Move to
 * Unassigned" of one whose commits all go to one; Rust offers it only where its commits have a way back
 */
export function formatUngroupLabel(commits: readonly Commit[], waysBack: WaysBack): string {
  const what = formatMoveBack(commits, waysBack)
  return what === null || what === "Remove Prefix" || what === "Move Back" ? "Ungroup" : `Ungroup: ${what}`
}
