# Proposal

## Why

The master of a large repository moves every few minutes, and the agents beside the app build the checked out branch on
it (`brd update`). Each move dropped the landing needs of every branch: the whole table said "Checking…" until the
needs of the new baseline came, about a minute on the monorepo, again and again.

## What Changes

- The answer before stands for each branch it still answers while the needs of a moved baseline are computed, as it
  does for tips that moved. A need of a branch the baseline now has whole, a landed commit, a new or restacked branch
  still wait as for the first answer; a start still waits for the fresh needs.

Capabilities: `branch/next-step`.
