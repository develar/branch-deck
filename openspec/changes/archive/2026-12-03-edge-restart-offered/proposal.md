# Proposal

## Why

The row of a branch that needs another one offered "Restart <branch>" while the robot of that branch had failed, and
the click said "Cannot restart the Safe Push: Patronus offers no restart of <branch> now". The edge decided the
restart by the status of the robot alone. The restart itself, and the row of the needed branch, read the restart the
session offers (`PatronusView.restarts`), which a branch the sync did not build (a conflict) has none of.

## What Changes

- An edge is `NeededFailed` only while the session offers the restart of the failed robot of the branch it needs
  (`StepSources::failed_robot_of` reads `view.restarts`); otherwise it is `Open`, with the actions of an open edge, and
  the start of that branch says what holds it. The row, the plan and `brd plan` read the same edges.

Capabilities: `branch/landing-plan`.
