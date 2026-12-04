# Proposal

## Why

A measurement of 362 E2E tests (the specs of `patronus`, `next-step`, `stacked-branches`, `landing` and
`pull-requests`) counted 104.5 git processes per test, 52% of them the same command in the same repository again. The
first sync of n new branches walked each of them (`rev-list ^baseline [^parent] <tip>`, 7.1 per test), one process per
branch, against the rule "one process per phase, never per item", though the sync had just built those very commits;
and what only the config decides (the remotes, the git directories, the upstream of the baseline that the target of a
read of the profiles or of the review readiness is of) was read again by every sync, every input check, every landing
needs and every read of a fact (7.6 `remote`, 6.3 for the target per test). On the monorepo every one of those
processes costs.

## What Changes

- A branch the sync built without a remote branch takes no walk: its unpushed commits are the commits the sync built
  above what it is built on, the user's counted by author (`BuiltCommits`, `RemoteStatusMemo::status_of_built`).
- The app and the E2E server run the syncs, the inputs and the landing needs of a session with the git directories and
  the remotes they keep while the config stays as it is (`RepositoryStateCache::with_kept_facts`, executor facts read by
  `read_remotes`, `origin_push_url`, `read_sync_inputs` and the guards), and keep the upstream of a baseline while the
  config and `HEAD` stay as they are (`RepositoryStateCache::target_branch`, `ServiceHost::target` of both hosts).
- The E2E server reads the config of a run once, as the app's run does, and answers the Patronus pre-check of all its
  branches with one `for-each-ref`.

Capabilities: `repository/outgoing`.
