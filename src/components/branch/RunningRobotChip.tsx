import type { RunningRowRobotProps } from "@/components/branch/BranchRowStatus"
import { RunningRowRobot } from "@/components/branch/BranchRowStatus"
import { useRobotChip } from "@/hooks/useRowRobot"
import type { PatronusRobot } from "@/lib/bindings"
import { useBranch, useStackBranch } from "@/stores/branch-sync"

/** How the chip shares the room of a title bar (`RunningRowRobotProps.titleBar`); undefined outside one */
type Room = RunningRowRobotProps["titleBar"]

/**
 * The running robot of the branch `name` away from its row (the header of an island, the title bar of a review): the
 * ring, the time, the line under it, its details with its actions on hover, a click opens it in Patronus. No path in the
 * stack graph: its row's chip draws that.
 */
export function BranchRunningRobot({ name, robot, room }: { name: string; robot: PatronusRobot; room?: Room }) {
  const branch = useBranch(name)
  const chip = useRobotChip(robot, branch?.commits[0]?.hash, branch?.remoteStatus ?? null)
  return <RunningRowRobot branchName={name} robot={robot} chip={chip} stackPath={false} {...(room !== undefined && { titleBar: room })} />
}

/**
 * The running robot of the whole stack of `root`, on its stack branch, whose tip and remote its chip reads: the same
 * ring, time, line and details with its actions as the robot of a branch row
 */
export function StackRunningRobot({ root, robot, room }: { root: string; robot: PatronusRobot; room?: Room }) {
  const stack = useStackBranch(root)
  const chip = useRobotChip(robot, stack?.tip ?? undefined, stack?.remoteStatus ?? null)
  return <RunningRowRobot branchName={root} robot={robot} chip={chip} stackPath={false} stackRoot={root} {...(room !== undefined && { titleBar: room })} />
}
