# Proposal

## Why

#352: When an open shown review of a branch (commits `A`, `B`, head at `B`) was extended with a follow-up `C` that
modified or reverted lines `A` added, a subsequent `extend_shown_review` could run with `fixes.sources = [B]` on top of
`<copy of C>`. Because `replay_fixes` ran `git replay --onto=<tip> <source> ^<target_ref>` without excluding commits
already on `base..head` (by ancestry, `CommitKey`, or patch id), `git replay` either silently reverted `C` or conflicted
and entered `replay_by_commits`, where `take_landed` copied `A`'s pre-`C` file from `origin/master` over `<copy of C>`
and posted a false conflict comment. Additionally, `extend_plan` did not preserve the initial reviewed head `B` in
`review.landed` when `head` moved to `<copy of C>`, `pending_fixes` broke `start_time` ties non-deterministically, and
`PullRequestsFact::answer` overwrote `shown_reviews` without protecting newer writes from stale listings.

## What Changes

- Retain `remote_review.base` in `sync_core::review_head::extend_review`, check/fetch it alongside `old_head` in the
  existing `cat-file --batch-check` / `fetch`, and pass `base.as_deref()` into `git_ops::fix_replay::replay_fixes`.
- Pre-filter candidate commits in `replay_fixes` (`source ^target_ref ^tip`) against `base..onto` (falling back to
  `onto ^target_ref`) by ancestry, `CommitKey`, and `landed_pairing::patch_ids` (`PatchContext::Default`,
  `PatchIdMode::Stable`) before running `git replay`, replaying only surviving contiguous runs and updating the head
  sets as each source applies.
- Preserve `pull_request.head_ref_oid` in `RecordShown.landed` in `operations::shown::extend_plan` (and the opened head
  in `open_plan` when emitting `RecordShown` for an opening draft) when `review.landed` is empty.
- Tie-break `domain_policy::shown::pending_fixes` deterministically by `(start_time, finish_time.unwrap_or(start_time), id)`,
  and guard newer `PullRequestWrite::Shown` entries against stale listings via `shown_written` in
  `repository_model::pull_request_facts::PullRequestsFact`.

Capabilities: `branch/shown-reviews`.
