# Proposal

## Why

A Safe Push of a branch was refused while a running Safe Push of a branch built on it lands its commits ("A Safe Push
of air-test-graph is running: it lands 2 commits of bt-affected with it"), and while one of an ancestor runs. The app
said it as an error, and only `brd safe-push --keep-running` could start beside such a robot. Starting beside it is
safe: both robots run, and the one that merges second rebases onto the first or fails in Patronus. It is a warning the
user decides on, not an error.

## What Changes

- `domain_policy::land::start_refusal` keeps the hard reasons only (a block, a robot on the last commit, the hold of a
  Dry Run's push). The running Safe Pushes of other subjects that land the same commits are `start_beside`
  (`Descendant`, `Ancestor`), the view's `landing.beside`.
- The plan of a Safe Push asks `Confirmation::KeepsRobotRunning` for each, in place of the blocker. The popover shows it
  as a warning line ("Runs beside the Safe Push of air-test-graph, which lands 2 commits of bt-affected too: the one
  that merges second rebases onto the first or fails."), its start enabled. `brd` accepts it by `--keep-running` only,
  refused with the same words and steps as before.
- A start that opens a pull request, a restart, a push into the target and a merge on GitHub still wait for that robot
  (`start_or_beside`).
- The next step: a branch held only by the span hold of such a robot stays in row 1, its Safe Push enabled, held back by
  the rows past 1 only; a branch an ancestor's robot lands a part of is row 11′, "Lands after auth", a wait, its Safe
  Push enabled. The node says "…, or Safe Push starts beside it".
- A robot start whose plan changed under it (`plan_changed`: a robot started after the popover) is decided again once:
  it starts, or its popover asks the new confirmation, instead of an error toast.
- `--keep-running` of `brd safe-push` goes with `--cancel-running`; `brd land` takes it too.

Capabilities: `branch/patronus`, `branch/next-step`, `branch/whole-stack`, `cli/agent-cli`.
