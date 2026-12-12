# Proposal

## Why

A branch that the running Safe Push of a branch built on it, or of its whole stack, lands said its push state first
("restacked", "2↑", "not pushed"), though that robot holds its push, and "lands with the whole air stack" only as a
muted label in the third column, with no way to that robot: the rows of a stack whose whole stack lands said nothing of
the landing but a label, and nothing of the commits the robot lacks.

## What Changes

- A new fact of the Status cell, `RowFact::LandsWith` (`lands_with` of `brd status`): work in flight of another
  subject, after a failed sync (the user's fix) and before parked and a block. Its words: "lands with oauth", "lands
  with the whole air stack", " · 2 commits not in it" in `warning` (the commits of the branch its commit lacks, as its
  content told), " · failing" in `destructive`. Its hover is that robot, with what it does to the branch below its name
  and its actions; a click opens it in Patronus.
- The root of a small stack, whose row hosts its whole stack, shows the robot of the whole stack whole, as the header of
  an island does.
- The third item of the cell keeps only "Landed with oauth" and "on master".

Capabilities: `branch/branch-row`, `cli/agent-cli`.
