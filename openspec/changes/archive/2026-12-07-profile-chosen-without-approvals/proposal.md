# Proposal

## Why

The popover of a Safe Push whose approvals are missing offers the profile ("the profile you choose has to skip the
code-owner review"), but a profile chosen there did nothing useful: with Safe Push When Approved the mark of the pull
request swallowed it and the Select went back to "Default checks", and without it the missing approvals refused the
start. Only "Safe Push Without Review…" of the menu started it.

## What Changes

- A profile chosen in that popover while the approvals are missing makes it the popover of a start without review:
  "Safe Push Without Review", the profiles grouped by what Patronus says of them, "Default checks" taking it back.
- The readiness line says "Broad Change has to skip the code-owner review" of a profile not known to skip it.

Capabilities: `branch/patronus`.
