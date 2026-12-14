## Decision

Read only the branch side before matching patches.
Use `patch_equivalents` against the baseline side, with the same stack and recheck exclusions.
Return the first equivalent in the upstream walk, including when commit times are equal.
Use the full cherry-mark scan when a commit has no usable path.

The lasting description is in `docs/design/integration-detection.md` and `docs/design/git-operations.md`.
