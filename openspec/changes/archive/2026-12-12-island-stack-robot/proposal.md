# Proposal

## Why

While the Safe Push of a whole stack ran, its island said only "7 landing" with a ring and "Safe Push of the whole stack
lands 7 branches · ~50m left": no progress line, no failing check, no way to its restart, its cancel or Patronus but the
"⋯" and the hover of an 8px node. The robot of a branch shows all of it in its row; the robot of the whole stack, no
branch's, had no row to show it in.

## What Changes

- The header of the island shows the running robot of the whole stack as a row shows the robot of its branch
  (`RunningRowRobot`): its ring, its time, the line under it, "Failing", its details with its actions on hover, a click
  opens it in Patronus; of a straight chain the robot of its last branch. It takes the place of the "7 landing" count,
  whose ring it was, and shows in a collapsed island too.
- The line below the name says what it lands without the time, which the chip has, and "Safe Push of the whole stack is
  canceling" while it stops.
- The review window shows it by the same component.

Capabilities: `branch/stack-island`, `branch/whole-stack`.
