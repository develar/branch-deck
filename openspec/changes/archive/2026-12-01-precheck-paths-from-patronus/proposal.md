# Proposal

## Why

Patronus now names the files of each reviewer group of its pre-check (`paths`, `branchWide` of
`POST /pre-merge-approval-required-check`, flag `review.precheck.paths.enabled`, on by default), from the rules it
checked: owners, per-owner overrides, review classes, delegation. Branch Deck guessed them for a server without the
feature: for a group without paths it read the `OWNERSHIP` files of the baseline and gave the group the changed paths
whose owner has its name. The guess is less exact than Patronus and costs a `cat-file --batch` per check.

## What Changes

- The files of a reviewer group are the ones Patronus names, all of them for a branch-wide group; a group Patronus
  names no paths of (a legacy review rule) has no files: no count in the popover, its chip marks nothing.
- No `OWNERSHIP` read in the pre-check; the kept answers move to a new key (`review_answer.v2`), as their stored form
  changed.

Capabilities: `branch/patronus`, `branch/branch-review`.
