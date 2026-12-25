# Proposal

## Why

The refusal of a push that drops remote commits said "push it from its row, which shows them". The stack branch of a
whole stack has no row: its Safe Push, its restart, the creation of its pull request and its push could not go on, and
"Pick Remote Commits" of its header did nothing.

## What Changes

- The reason names its subject, a branch or the whole stack.
- The popover of a Safe Push lists the commits, with "Replace and Safe Push".
- A restart opens the dialog of the remote commits, with "Replace and Restart".
- The dialog of a new pull request says it before the text is written, with "Replace Remote Commits".
- "Review Remote Commits…" of a whole stack, in its menus and its header, in place of a pick into a stack branch.
- Each replaces only the remote head whose commits it showed.

Capabilities: `branch/patronus`, `branch/pull-requests`, `branch/whole-stack`, `branch/stack-island`,
`branch/stacked-branches`.
