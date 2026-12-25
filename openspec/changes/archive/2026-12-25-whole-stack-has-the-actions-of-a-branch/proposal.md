# Proposal

## Why

The actions of a whole stack had ids and a menu builder of their own, so an action a branch got never reached the stack,
and nothing told: no Safe Push without review from its pull request dialog, no copy of the name of its branch, and an
auto-merge of its pull request that no menu could cancel although Rust offered it.

## What Changes

- One `ActionId` of an action of a branch and of a whole stack; the key of the view says whose it is.
- One builder of the actions both have (`src/hooks/subjectActions.ts`); the items of the stack have ids of their own.
- The whole stack gets "Safe Push With Profile…", "Safe Push Without Review…" (its dialog too, also in the review window),
  "Check Approvals Again", "Cancel Auto-Merge" and "Copy ›".
- Tests that no action of a branch is forgotten for its stack, and that a menu shows every action Rust offers.

Capabilities: `branch/whole-stack`.
