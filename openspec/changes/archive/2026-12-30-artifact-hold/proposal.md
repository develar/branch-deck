## Why

On 2026-12-30 a run sent 7 GB of files to the Studio while the benchmark of another session held it: a run waited for a
measurement only after its files. Its number was at risk and neither run said so. The wait of the run also said "waits
for a host slot", though it waited for the end of the measurement.

## What Changes

- A run of an artifact set waits for the measurement before its files, and its upload holds the next measurement back.
- The client asks `TakesFiles` before it sends (feature `artifact_hold`); a `--max` that ends first ends the run.
- The state of a run of an artifact set names the measurement that it waits for.

## Impact

- `cli/host`; `crates/host-link`, `crates/host-client`, `crates/host-agent`; Host Runs, the guide and the skill.
