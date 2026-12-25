# Proposal

## Why

The header of a stack kept a grey push arrow while there was nothing to push, which a row in the same state never has. The
Review Changes icon stood on every row at rest, nine times the same, and the header had none. Of the keys of a row the
header had S alone.

## What Changes

- The header shows its push only while it can run or runs (`PushSlot.headerNone`, decided in Rust); the reason is in "⋯".
- Review Changes of a row, of the header and of the landed rows is one button, shown on hover and focus, its room kept.
- D, O, P and ⌘C work on the focused header.

Capabilities: `branch/stack-island`, `branch/branch-row`, `branch/stacked-branches`.
