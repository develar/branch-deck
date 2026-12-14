## Why

The first integration check computes patch IDs for the whole baseline for each archived branch.
A Safe Push waited more than 28 minutes while the repository had 1,907 archived branches.

## What changes

Use the existing lookup by changed paths for the first check.
Keep the full scan for commits without usable paths.
Keep the branch counts and the newest equivalent in Git walk order.

## Capabilities

- `branch/branch-row`: bound the patch IDs of the first archive check to matching paths.

## Impact

The change affects archive detection and the shared result of `git_ops::patch_equivalents`.
