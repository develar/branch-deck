## Why

The path lookup uses `0x01` as a record delimiter.
A path with that byte made an integrated commit appear orphaned during review.

## What changes

Leave these paths unchecked by the lookup and retain the full cherry-mark check.
Compare the optimized result with Git for unusual path bytes.

## Capabilities

- `branch/branch-row`: preserve integration results for paths with the candidate delimiter.

## Impact

The change affects the shared path lookup and archive integration checks.
