## Why

A check of a running Safe Push can fail on every finished attempt while Patronus retries it. The robot still runs, but
the card does not say how many attempts remain or link to the failed build, and the actions only offer the agent prompt
when the robot's separate failure fact is set.

## What Changes

- The `Failing` row shows attempts left, links the check name to its latest failed build when available, and separates
  short failed-test names from their full names in the title.
- A running robot retrying a check whose finished attempts all failed offers `Start in Air` and both agent prompts.
- Its failure details retain the last failed attempt while the current attempt has no failure yet, and their change
  invalidates the robot actions.
- The check-failure toast remains unchanged, with `Cancel Safe Push` first.

## Capabilities

### Modified Capabilities

- `branch/patronus`: Failing: The row of a running robot names its failing checks.
- `branch/safe-push-failure-prompt`: Copying: A failed or failing robot offers Start in Air and both prompts.