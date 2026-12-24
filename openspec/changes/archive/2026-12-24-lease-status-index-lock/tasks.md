## 1. Implementation

- [x] 1.1 `crates/git-ops/src/lease_slot.rs`: `clear_index_lock` before each `status` of the pool and in a move that
  keeps the slot, with tests in `crates/bd-lease/src/lease_test.rs`
- [x] 1.2 `docs/design/git-operations.md`: the `status` of the pool, the move of a get
