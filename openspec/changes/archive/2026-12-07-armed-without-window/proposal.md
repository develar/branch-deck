# Proposal

## Why

The start by an approval ran only while a window watched the session of its repository: a closed window stopped the
listing and the readiness, so an approval that came meanwhile started nothing until the window opened again. The
whole stack had no Safe Push When Approved of its own pull request in its menu.

## What Changes

- While a session has an open marked pull request, the registry keeps it watched (`operations::armed::keep_watched`), so
  the scheduler asks its facts and the approval starts the Safe Push with the window closed; once none is marked, the
  session goes as before.
- The whole stack: Safe Push of its header marks the pull request of its stack branch, and its menu offers Safe Push
  When Approved and its cancel.

Capabilities: `branch/patronus`.
