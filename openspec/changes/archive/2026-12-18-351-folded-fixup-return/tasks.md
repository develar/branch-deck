## 1. Implementation

- [x] 1.1 `crates/git-ops/src/autosquash_targets.rs`: extract `fixup_targets_by_subject` and `find_folded_target` sharing
  prefix, `leaf_of`, subject-prefix, and hash-prefix matching with `fixup_targets`, with tests in
  `crates/git-ops/src/autosquash_targets_test.rs`
- [x] 1.2 `crates/git-ops/src/landed_pairing.rs` and `crates/git-ops/src/object_texts.rs`: add `folded_fixup_diffs` /
  `FoldedFixupDiff` (relative to pre-fold target or direct containment, bidirectional/cancelled-key equality, reverted
  mode check, no empty-commit piggybacking) and `read_texts_or_missing` / `BlobText`, with unit tests
- [x] 1.3 `crates/lease-pool/src/landed_work.rs`: update `folded_fixups` to use `autosquash_subject`, `HEAD ^tip`
  pre-fold resolution, newest matching target in `tip ^base`, one batched `folded_fixup_diffs`, and at most one batched
  `read_texts_or_missing`, with expanded unit tests
- [x] 1.4 `crates/bd-lease/src/lease_test.rs` and `crates/bd-cli/src/process_budget_test.rs`: add end-to-end Issue #351
  folded-fixup return, unfolded-deletion refusal, and process budget tests
- [x] 1.5 `docs/design/git-operations.md` and `openspec/specs/cli/lease/spec.md`: update rung 6 docs, `targets:`, and
  `[@test]` links
