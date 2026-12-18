# Proposal

## Why

#351: `brd lease return` refused a lease whose picked `(b) fixup! <subject>` commit had been folded into its target on
the home branch by `brd fold`, forcing `--confirm-preserved`. `folded_fixups` in `crates/lease-pool/src/landed_work.rs`
only recognized bare `fixup! <subject>` with exact full-subject equality and compared the fixup directly to the folded
target with exact-count `interdiffs`. That missed prefixed and non-`fixup!` autosquash commits (`(b) fixup!`, `squash!`,
`amend!`, stacked prefixes, chained markers, subject prefixes, hash-prefix fixups) and failed whenever a fixup edited or
deleted lines introduced by its target or shared common lines (such as blank lines or `}`) with it.

## What Changes

- Match remaining autosquash commits (`fixup!`, `squash!`, `amend!`, before or after a `(prefix)`, chained markers,
  stacked prefixes whose leaf agrees, subject prefixes, and hash-prefix fixups via `HEAD ^tip`) with the same priority
  rules `brd fold` uses (`git_ops::autosquash_targets::fixup_targets_by_subject` and `find_folded_target`), skipping
  autosquash commits on the home branch as folded targets and running zero git processes when no remaining candidate is
  an autosquash commit.
- Prove folded fixups in one batched `diff-tree --stdin` (`git_ops::landed_pairing::folded_fixup_diffs`) covering each
  individual fixup and multi-fixup groups targeting the same folded commit: relative to the pre-fold target in
  `HEAD ^tip` when present, or by direct containment plus at most one batched `cat-file --batch`
  (`git_ops::object_texts::read_texts_or_missing`) verifying unmatched removals on paths the target touched are absent
  from both the target and its parent.
- Require exact net counts on keys touched in both directions across a multi-fixup slice, require matching modes on
  reverted mode changes, reject empty/net-zero commits in a fixup slice, and apply multi-fixup group proofs only when 2+
  members remain unproven individually so unfolded deletions, edits, or empty fixups stay `unlanded_commits`.

Capabilities: `cli/lease`.
