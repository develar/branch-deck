# Proposal

## Why

A Safe Push asked before the facts of its next step came did nothing (`requestSafePush`): S on a row during the first
sync, before the row had a step, and S on the island header before the sync reported the stack branch, returned
without a word, and S on a row whose step waited for a fact (row 0) only said so in a notice and dropped the press. The
step is the fast path of a start; the plan Rust decides is its authority and waits for the facts itself.

## What Changes

- A start with no step yet, or with a step that waits for a fact and nothing of the subject over it
  (`startStepHold`), goes to the plan: S opens the popover, which waits in the words of the step and starts once the
  facts allow it; a click waits with its button busy. A refusal of the step (a robot, approvals, a draft, a busy row)
  is told as before.
- A start asked on the island header before the sync reported its stack branch waits for the sync to report it
  (`placeOnceReported`); a start while Patronus has not answered goes to the plan, which waits for it.
- S in the preview closes the preview whenever the step refuses nothing.
- The test server holds the report of the stack branches (`stackBranches` of `holdRemoteAnswers`), so a test presses
  S before it.

Capabilities: `branch/patronus`, `branch/next-step`.
