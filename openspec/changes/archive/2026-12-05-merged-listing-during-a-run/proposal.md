# Proposal

## Why

Under load, `landed.spec.ts:165` ("should land a pull request squashed on GitHub under a noreply address as its merge
commit") failed 15 of 16 runs: after a reload the header said `conflict` for good, though the listing had the merged
pull request that pairs the squash. A sync starts before the first listing of the session, so its run began with no
merged pull requests. The listing came while that run replayed, before its update check asked them: the session saw a
check that had asked nothing and synced nothing more, and the check then asked the merged pull requests the run began
with, none. The header stayed on a check of facts the session no longer had, until the next sync.

## What Changes

- The merged pull requests a run pairs with follow every listing until its update check asks them: a listing that
  comes while the run replays is the one its check pairs with. Once asked they stay for the run, and a listing with
  others asks a sync, as before.

Capabilities: `repository/landed-commits`.
