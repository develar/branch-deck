## 1. Implementation

- [x] 1.1 `crates/sync-core/src/review_head.rs` and `crates/git-ops/src/fix_replay.rs`: retain/fetch `base` alongside
  `head` in `extend_review` and pre-filter candidate commits against `base..head` by ancestry, `CommitKey`, and patch id
  in `replay_fixes` before running `git replay`, with regression tests in `crates/sync-core/src/review_head_test.rs` and
  updated process budgets in `crates/sync-core/src/process_budget_test.rs` and `crates/bd-cli/src/process_budget_test.rs`
- [x] 1.2 `crates/operations/src/shown.rs`, `crates/domain-policy/src/shown.rs`, and
  `crates/repository-model/src/pull_request_facts.rs`: preserve initial head in `RecordShown.landed`, tie-break
  `pending_fixes` deterministically, and guard `shown_reviews` against stale listings via `shown_written`, with tests in
  `shown_test.rs`, `pull_request_facts_test.rs`, and `crates/bd-remote/src/shown_review_test.rs`
- [x] 1.3 `openspec/specs/branch/shown-reviews/spec.md`, `docs/design/git-operations.md`, `docs/design/landing.md`, and
  `tests/e2e/pull-requests/shown-reviews.spec.ts`: update spec, design docs, and E2E tests
