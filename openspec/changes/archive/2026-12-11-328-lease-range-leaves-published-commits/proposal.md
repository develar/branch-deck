# Proposal

## Why

`brd fold` in a lease took its range from the lease's home branch alone, the local `main` of the source checkout
(#328). When that `main` is behind `origin/main` and the lease works on `origin/main`, the commits `origin/main` has and
the home branch lacks counted as the lease's: a published `fixup!` and its target were folded, and the lease's own
commits ended up on a rewritten main. `reword`, `drop`, `squash` and `fixup` read the same range.

## What Changes

- In a lease, the range of `brd fold`, `fixup`, `squash`, `reword` and `drop` is the commits that neither the home
  branch nor a published ref reaches. The published refs are the upstream of the home branch and `master` and `main`
  of every remote `git remote` names (`history_rewrite::baseline::published_refs`), read by the one `log` of
  `CommitsAhead::read_for`; the history a reword replays reads the same refs (`Snapshot::ahead_of`).
- Only refs that exist are published: the last `for-each-ref` lists each candidate by its exact name, so an upstream
  whose ref is gone (pruned) or not fetched yet (a clone of an empty repository) publishes nothing.
- A published commit is no fold target and no fixup to fold, and the other rewrites refuse it as
  `not_ahead_of_baseline`, as a commit the home branch has.
- A home branch ahead of its upstream, holding commits not pushed yet, has its upstream, so the range is what the home
  lacks, as before. Outside a lease nothing changes: the range is ahead of the baseline, which is the upstream or a
  remote's `master` or `main`.
- The other remote-tracking branches are not published: a push of the virtual branches leaves copies there that keep
  author and committer, so they may be the lease's own commits, rewritten and pushed again by design.
