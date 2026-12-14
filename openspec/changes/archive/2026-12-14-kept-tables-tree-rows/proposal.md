# Proposal

## Why

The IntelliJ look reached the branch table, but not the tables of the kept branches: Unapplied and Archived still
showed a visible header "Branch Name · Remote · Actions" and a line between rows, and the Remote cell said "Not pushed"
where the row above it said "not pushed". One page showed two looks.

## What Changes

- `KeptBranchTable` (Unapplied, Archived) takes the rows of the branch table: the column heads for screen readers
  only, no line between rows, the inset and the rounded highlight of `bd-branch-rows`, an expanded row tinted as one of
  the branch table.
- The Remote cell of an unapplied branch reads as the Status of a branch row: muted `text-xs` after a dot in the push
  colour, in its words: "not pushed", "up to date", "2 commits to push", "remote differs".

Capabilities: `branch/unapply`.
