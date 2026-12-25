## 1. Implementation

- [x] 1.1 `crates/sync-utils/src/process_scan.rs`: `environment`, `ProcessInfo::names`, `ProcessScan::endable`
- [x] 1.2 `crates/lease-pool/src/host_marks.rs`: the run of a process by its environment, cached by the pid and the start;
  the end of the processes of a run
- [x] 1.3 `crates/host-agent/src/cores.rs`, `outsiders.rs`, `series.rs`: the samples and the outsiders
- [x] 1.4 `crates/host-agent/src/supervise.rs`, `run_requests.rs`: the cancel, the end of a run
- [x] 1.5 `crates/lease-pool/src/host_slots.rs`: the give-back
- [x] 1.6 Tests, `docs/design/host-runs.md`, the skill of `brd-host`
