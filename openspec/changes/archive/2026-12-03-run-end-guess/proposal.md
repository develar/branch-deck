# Proposal

## Why

The page guessed when the session committed a table (`ended` of `projectView`, kept over a reload by `sawRunEnd`) and
settled or read state on that guess. A reload of a warm window catches up from the same seed and ends no run, so an
archived branch whose integration detection did not report stayed a spinning placeholder, its commits out of reach,
until the next sync; the preview of the group of a typed message and the dry run of a move asked again only after the
runs the page saw end (`syncCount`), not after the table that came with a catch-up.

## What Changes

- The session names the archived branches a run that committed left without integration
  (`ArchivedSection.unchecked`, set by `TableState::finish_sync`): the patch, the catch-up of a reload and the frame of
  the warm start carry it, a later result takes the name out, a failed or deferred run restores the names before it.
  The page shows them "Not checked" as the section says; `settleArchivedPlaceholders` and its call on a guessed run end
  are gone.
- The preview of the group of a typed message and the dry run of a move ask again when the commits of the table or
  their grouping change (`commitsRevision`), not when the page saw a run end.
- `pnpm lint:arch` refuses a read of `syncCount` outside its store, its projection and the two counts that are no read
  of the table (`run-end-read`), and a command or a call left running in a projection of the view (`projection-read`).

Capabilities: `branch/branch-row`, `commit/commit-row`.
