## RENAMED Requirements

- FROM: `### Requirement: Report: A sync reports an update made elsewhere once`
- TO: `### Requirement: Report: A sync reports what landed since the previous sync once`

## MODIFIED Requirements

### Requirement: Report: A sync reports what landed since the previous sync once

Each sync MUST remember where the branch is; when the merge base moved since the previous sync (an update made
elsewhere, a push of the branch itself), the commits that were local then and match the upstream now MUST be added,
once. A rewrite that keeps the merge base MUST add nothing.

#### Scenario: An update made elsewhere
- **GIVEN** the merge base moved since the previous sync, by an update made outside Branch Deck
- **WHEN** the next sync runs
- **THEN** the commits that were local then and match the upstream now are added to the report, once
  [@test] crates/update-core/src/landed_test.rs (`update_made_elsewhere_is_reported_by_the_next_sync_once`)

#### Scenario: A push of the branch itself
- **GIVEN** commits of the branch were pushed into the upstream as they are, so HEAD stays and the merge base moved onto it
- **WHEN** the next sync runs
- **THEN** the pushed commits are added to the report once, each with itself as its baseline commit, and the commits not
  pushed count as staying local
  [@test] crates/update-core/src/landed_test.rs (`a_push_of_the_branch_itself_is_reported_by_the_next_sync_once`)

### Requirement: Report: An applied update adds what it landed to the report

An applied update MUST add what it landed to the report in `branch-deck/landed.json` of the worktree's git directory
and return it, and before it what landed since the previous record that no sync saw; the next sync MUST NOT add it
again.

#### Scenario: The update applies
- **WHEN** an update that landed commits applies
- **THEN** it returns what landed and adds it to the report in `branch-deck/landed.json` of the worktree's git directory
- **AND** the sync after it does not add it again
  [@test] crates/update-core/src/landed_test.rs (`whole_branch_landed_by_a_rebase_upstream`)

#### Scenario: A push, then an update before a sync
- **GIVEN** the branch was pushed as it is, and the upstream moved on after it, with no sync in between
- **WHEN** Update Project applies
- **THEN** the report has the pushed commits
- **AND** the sync after it does not add them again
  [@test] crates/update-core/src/landed_test.rs (`a_push_then_an_update_before_a_sync_reports_the_push`)

### Requirement: Detection: Landed commits are grouped by branch

The landed commits MUST be grouped by branch, unassigned ones apart, each branch with the commits that stay local. An
own commit of no branch that the upstream has as it is (the same object: the user pushed it) MUST be left out.

#### Scenario: Part of a branch landed
- **WHEN** some commits of a branch landed and the others did not
- **THEN** the branch lists the landed commits with the commits that stay local
  [@test] crates/update-core/src/landed_test.rs (`part_of_a_branch_landed`)

#### Scenario: Commits without a branch
- **WHEN** unassigned commits landed
- **THEN** they are grouped apart from the branches

#### Scenario: An own commit of no branch pushed as it is
- **WHEN** a push of the branch itself lands a commit of no branch with a commit of a branch
- **THEN** the report lists the branch and not the commit of no branch
  [@test] crates/update-core/src/landed_test.rs (`a_push_of_the_branch_itself_is_reported_by_the_next_sync_once`)

### Requirement: After the update: A report found by a sync says it in the merge toast

A report a sync found after an update elsewhere (`brd update`, the IDE, `git pull`) or a push of the branch itself MUST
have no toast of its own: the open toast of a merge of its branches says it in place, in the words of its Activity entry
(`foundLandedNews`).

#### Scenario: The toast of a merge is open
- **GIVEN** the toast of a merge of the branch is open
- **WHEN** a sync finds what landed after an update elsewhere (`brd update`, the IDE)
- **THEN** the toast says in place "auth landed in origin/master" / "Found by a sync"
  [@test] src/lib/landing-toast.test.ts (`says in place what a sync found landed after an update elsewhere (brd update, the IDE)`)
  [@test] tests/e2e/update-project/landing-toast.spec.ts (`should say in the toast of a merge what a sync found landed after an update outside the app`)

#### Scenario: No toast of a merge is open
- **WHEN** a sync finds what landed after an update elsewhere or a push and no toast of a merge is open
- **THEN** nothing shows but the island and Activity
