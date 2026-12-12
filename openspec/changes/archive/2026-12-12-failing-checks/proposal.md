# Proposal

## Why

Patronus retries a failed TeamCity check, so a robot runs on for an hour or more after a check failed in every attempt
so far, and it says that the robot will fail (`robot_is_failing`) only once no attempt is left. Until then `brd status`
said only `robot_running`: the user learned of the failure only by asking.

## What Changes

- A check of a running robot whose finished attempts all failed is a failing check: its name, how many attempts failed,
  the attempt limit, whether another attempt runs or waits, the build of the last failed attempt, and the first failed
  tests and builds of that attempt with their counts.
- `brd status` and `brd status --brief` name the failing checks of the running robot of each branch and whole stack
  (`failing_checks`).
- The checks of a running robot are kept in the object cache for a minute, as its list is; the failures of an attempt
  for good, by its id.

Capabilities: `branch/patronus`, `cli/agent-cli`.
