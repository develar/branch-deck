## 1. Implementation

- [x] 1.1 `crates/git-ops/src/lease_slot.rs`: `fsmonitor_vouches`, `SlotDaemon::asks_fsmonitor`, the value of
  `core.fsmonitor` in `LeaseFsmonitor::Repository`, with tests in `lease_slot_test.rs`
- [x] 1.2 `crates/lease-pool/src/lease.rs`: `warm_index` at the end of a get; `CleanProof` without the daemon, with tests
  in `crates/bd-lease/src/lease_test.rs`, `clean_proof_test.rs` and `crates/bd-cli/src/process_budget_test.rs`
- [x] 1.3 `docs/design/git-operations.md`: the end of a get, the clean proof
