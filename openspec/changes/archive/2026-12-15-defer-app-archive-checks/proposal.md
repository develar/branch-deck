# Keep app Sync independent of archive checks

## Why

App Sync waits for every archive check. A repository with two active branches queued 1,848 checks for 1,854 archives.
The detector saves result notes only after the whole scan. An interrupted scan can repeat completed work.

## What Changes

- Check archives required by metadata before app Sync finishes.
- Run unrelated checks after Sync and keep their pending states visible.
- Save the checks of a long scan every 16 results and once at the end. Drain and save completed work when the reporter stops.
- Cancel old reporters when another Sync starts or the session closes. Keep deleted archives deleted.

## Impact

The sync core, integration detector, and session actor change. Explicit `brd sync` keeps its full check.
Safe Push keeps its metadata-limited check. Release packaging stays outside this change.
