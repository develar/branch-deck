# Proposal

## Why

A branch whose build needs a branch built on it offered the start of that branch, "Safe Push acp", in its own row. The row
didn't know whether acp could start: its code owners had not approved, so the click ended in a refusal, "Create a pull
request first", on every such row of the stack at once.

## What Changes

- A start whose every need is a cycle is a state, "Lands with acp" ("Lands with whole stack"), and goes to the row or the
  island header that starts it. The state of a branch of a hosted whole stack becomes the same one.
- A cycle beside another need is never the step.
- "⋯", the Safe Push popover, the Plan of Landing and the notice of a stack that is not built show another subject
  instead of starting it; the notice only where its own step refuses the start.
- `brd`: the step `with_stack` is `lands_with`, with the subject in `lands_with`.

Capabilities: `branch/landing-plan`, `branch/next-step`, `branch/branch-row`, `branch/patronus`.
