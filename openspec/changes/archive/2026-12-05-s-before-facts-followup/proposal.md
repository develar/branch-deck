# Proposal

## Why

The popover of S that waits for the fact of its step said the plan's words ("Reading JIRA-456…", "Checking the
code-owner review…"), not the step's that its slot says ("Waits for the answer of Patronus"). A click that waits for
the plan of its start ("Checking…") could not be taken back: it started whenever the facts came, after the user had
moved on. That a fact ending in a failure ends the wait of the popover, and the focus of the popover while it waits,
were untested.

## What Changes

- The wait of the step comes before the plan's own waits, and stands while the plan is not read yet: the popover and
  the button of a click say the words of the step, after what the plan refuses.
- A click that waits for its plan ends on Escape or a press outside every control (`cancelLandAsking`): it starts
  nothing and says nothing; a press of another control (another start, the repository selector) is its own action beside
  it. Its end and its cancel touch only that click (`beginLandAsking`, `endLandAsking`).
- Tests: the cancel, the wait for Patronus in the popover with its focus (WebKit too), the failure of Patronus that
  ends the wait.

Capabilities: `branch/patronus`, `branch/next-step`.
