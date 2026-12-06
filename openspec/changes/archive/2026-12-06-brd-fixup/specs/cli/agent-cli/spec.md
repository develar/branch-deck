## MODIFIED Requirements

### Requirement: `brd reword`: What it can't reword is refused with its code

A commit that is not ahead of the baseline (on the baseline, unknown) MUST be `not_ahead_of_baseline` (exit 2); a
revision (`HEAD~1`) MUST name the commit it names before the rewrite, resolved once, and one that names no commit, or a
commit without exactly one text, MUST be `invalid_arguments`; a plan entry
without exactly one text, an empty plan, an empty subject, a subject of several lines and a commit named twice
`invalid_plan`.

#### Scenario: A commit not ahead of the baseline
- **WHEN** the commit is on the baseline or unknown
- **THEN** it is `not_ahead_of_baseline` (exit 2)
  [@test] crates/bd-rewrite/src/reword_test.rs (`reword_of_a_commit_not_ahead_of_the_baseline_is_refused`)

#### Scenario: Ids and texts it cannot reword
- **WHEN** a revision names no commit, a commit has not exactly one text, or a plan is empty, names a commit twice or
  has an empty subject or one of several lines
- **THEN** it is `invalid_arguments` or `invalid_plan`
  [@test] crates/sync-core/src/reword_test.rs (`refuses_ids_and_texts_it_cannot_reword`)
  [@test] crates/bd-rewrite/src/reword_test.rs (`a_reword_plan_rewrites_two_commits_at_once_and_undo_restores_them`, `reword_of_a_commit_not_ahead_of_the_baseline_is_refused`)

#### Scenario: A revision
- **WHEN** `brd reword HEAD~1 --subject '…'` runs
- **THEN** it rewords the commit `HEAD~1` names before the rewrite
  [@test] crates/bd-rewrite/src/reword_test.rs (`reword_takes_a_revision`)

### Requirement: `brd fold`: `--expect-head` refuses another HEAD and a held lock is `locked`

`--expect-head` (an id or a revision such as `HEAD`, resolved once before the plan) MUST refuse with `head_moved` on
another HEAD, also one another process moved it to after the plan, and
the fold MUST check that HEAD, the planned commits and the history it rewrites all end at the planned head; a held lock
is `locked`.

#### Scenario: Another HEAD or the lock held
- **WHEN** HEAD is another than `--expect-head`, or another process holds the lock
- **THEN** the fold is `head_moved` or `locked`
  [@test] crates/bd-rewrite/src/fold_test.rs (`fold_is_refused_on_another_head_or_while_the_lock_is_held`, `a_head_moved_after_the_plan_of_the_fold_is_folded_as_its_core_finds_it`)

#### Scenario: The branch moved since the plan
- **WHEN** the history the fold rewrites no longer ends at the planned head
- **THEN** it is refused
  [@test] crates/history-rewrite/src/autosquash_test.rs (`refuses_when_the_branch_moved_since_the_plan`)

## ADDED Requirements

### Requirement: `brd fixup`: Its contract is the spec of Squash Fixups

`brd fixup <commit>` (what the index stages, committed as the fixup of an older commit; `--fold`, `--expect-head`,
`--dry-run`) SHALL behave as [Squash Fixups](../../commit/fixups/spec.md) requires; its `<commit>` and its
`--expect-head` take an id or a revision, as `brd reword` does.

#### Scenario: A fixup
- **WHEN** an agent runs `brd fixup <commit>`
- **THEN** it runs as that spec says
