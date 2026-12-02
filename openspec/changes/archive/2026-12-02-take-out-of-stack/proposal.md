# Proposal

## Why

A branch could not leave its stack alone. The root of a stack offered no Unstack, in its menu or by a drag: it has no
parent to unstack from. The Unstack of a branch in the middle took the branches stacked on it along. To land one piece
of a stack on its own, its branches had to be restacked one by one.

## What Changes

- **Take Out of Stack** (`brd take-out <branch>`, the rewrite `takeOut`, the action `take-out`) of a branch others are
  stacked on. The branch becomes a root. The branches stacked on it go onto its parent; of a root, they become roots,
  so a fork splits into its pieces. It is one rewrite of `restack_core` with one stack-parent update and one undo.
- Rust offers it only where it differs from Unstack: on a branch others are stacked on, parked ones included. A leaf
  keeps its Unstack.
- The unstack zone of the drag bar becomes the stack-off zone. It runs what the menu offers: Take Out of Stack of a
  branch others are stacked on, the root included, else Unstack.

Capabilities: `branch/stacked-branches`, `branch/stack-parents`, `branch/move-commits`, `cli/agent-cli`.
