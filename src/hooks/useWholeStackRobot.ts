import type { PatronusRobot } from "@/lib/bindings"
import { stackReadinessKey } from "@/lib/whole-stack"
import { useRowPart } from "@/model/store"
import { useWholeStack } from "@/stores/branch-sync"
import { useBranchRobot, useStackRobot } from "@/stores/patronus"

/** The robot that lands the whole stack of a root while it runs: of its stack branch, else of the last branch of its chain */
export type WholeStackRobot = { readonly kind: "stack"; readonly robot: PatronusRobot } | { readonly kind: "branch"; readonly name: string; readonly robot: PatronusRobot }

/**
 * The robot of the whole stack of `root` while it runs, canceling included, as the ring of its node says it (Rust's
 * `LandingNode.ring`): of a stack that forks the robot of its stack branch; of a straight chain the own robot of its
 * last branch, whose one robot lands it all. Null while none runs.
 */
export function useWholeStackRobot(root: string): WholeStackRobot | null {
  const whole = useWholeStack(root)
  const leaf = whole?.kind === "chain" ? whole.leaf : null
  const stackRobot = useStackRobot(root)
  const leafRobot = useBranchRobot(leaf ?? "")
  const ring = useRowPart(leaf ?? stackReadinessKey(root), "landing", step => step?.node.ring === true)
  if (!ring || whole === null) {
    return null
  }
  if (leaf !== null) {
    return leafRobot === undefined ? null : { kind: "branch", name: leaf, robot: leafRobot }
  }
  return stackRobot === undefined ? null : { kind: "stack", robot: stackRobot }
}
