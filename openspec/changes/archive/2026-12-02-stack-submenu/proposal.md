# Proposal

## Why

The menu of a branch of a stack had 21 items. Its stack items sat in three groups: Push with Children beside the push,
Stack On… and Unstack in the shape group, Collapse Stack and "Whole Stack ›" in a group of their own. Take Out of Stack
would have been one more.

## What Changes

- One "Stack ›" ends the shape group on a branch of a stack. It holds Take Out of Stack, Unstack from ‹parent›, Push
  with Children and Collapse/Expand Stack, then the section "Whole Stack" with the actions of the whole stack of its
  root, flat, with no third level of submenus. Stack On… stays at the top level: a branch of no stack needs it too.
- A submenu has titled sections (`MenuItem.section`). A submenu that only gathers items (`MenuItem.gathering`) leaves
  its items as they are on the surfaces without submenus: the command palette names them as before ("Unstack from
  login", "Whole Stack › Review Whole Stack"), and the "⋯" of a review keeps Unstack, Take Out and Push with Children.
- The menu of `air-agents-guide` in the stack that prompted it goes from 21 items to 18.

Capabilities: `branch/branch-row`, `branch/whole-stack`, `repository/command-palette`.
