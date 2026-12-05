# Proposal

## Why

The screenshots of the popover of a start that waits showed three faults. The status of a wait stood in the row of the
buttons and pushed the start onto a line of its own. Once Patronus failed, the popover said two things: the step's
refusal ("Patronus: …", the start disabled) and the plan's line of an unknown review, "the robot checks the approvals
when it starts", which reads as a start that may go. And its Dry Run was enabled while the step waited for Patronus,
which runs a Dry Run too.

## What Changes

- The status of the popover (a wait, a refusal, an operation on the row) is a line of its own above the buttons, which
  stand in one row.
- When the step refuses the start (Rust: row 0, a read that failed, `StepKind::Unavailable`), the popover says the
  refusal alone with the step's way out (Refresh Patronus, Copy Login Command: `failureHelpOf`); the plan's
  confirmations (an unknown review, a replaced robot, kept robots, dismissed approvals, unknown rules, generated files)
  are moot and not shown.
- Dry Run of the popover follows the step's Dry Run blocker (`startStepBlocker(step, "dryRun")`): disabled with its reason
  while the step waits for Patronus or refuses it, enabled while it waits only for the pull requests, the approvals or the
  landing needs.

Capabilities: `branch/patronus`, `branch/next-step`.
