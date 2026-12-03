# Proposal

## Why

The page decided whether "Ungroup" is in the branch menu and what it is named by a rule of its own
(`getRemovePrefixLabel` over the subject parts and the issue groups), while Rust offered Ungroup of every branch. The
same rule named the way back of a selection, of the commit menu and of a drop on the unassigned commits. A rule of the
domain is Rust's (docs/design/rust-domain-authority.md), so the app and `brd` read one answer.

## What Changes

- `domain_policy::move_back` decides where a move back takes each commit (`way_back`) and whether Ungroup of a branch
  moves anything back (`ungroups`); the view sends the commits a move back takes into a branch with the structure of
  their branch (`BranchStructure.waysBack`, sparse: a prefix commit it does not list goes to the unassigned commits, so
  the first patches of a large table stay within B15), and offers Ungroup only where it moves something.
- The page words it (`src/presenters/move-back.ts`): the labels stay as they were ("Ungroup", "Ungroup: Move Back to
  ‹branch›", "Ungroup: Move to Unassigned", "Remove Prefix", "Move Back", "Move Back to ‹branch›", "Move to Unassigned").
- The branch menu decides the presence of no item; the requirement that left Ungroup to the page says so.

Capabilities: `branch/branch-row`, `branch/move-commits`, `branch/issue-groups`.
