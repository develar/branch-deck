## ADDED Requirements

### Requirement: What is outgoing: A commit another branch of the user has moved there

A commit of the user on the remote branch that the branch lacks and another local branch has (author, author time and
subject match), virtual or unapplied, MUST be moved (`movedCommits`, each with its branch), not behind: a push replaces
it without a question and without `--force`. A commit of another author MUST stay behind although a branch here has a
copy of it, and so MUST a commit no local branch has. The sync and a status outside it MUST say the same.

#### Scenario: Commits taken into a branch of their own
- **GIVEN** a pushed branch two of whose commits are now another branch
- **WHEN** its remote status is computed, by the sync or outside it
- **THEN** both are moved, each naming that branch, and none is behind
- **AND** a pick of the remote commits takes neither
  [@test] crates/sync-core/src/commit_homes_test.rs (`my_commits_another_branch_has_moved_there`)

#### Scenario: One commit moved, one lost
- **WHEN** another branch has one of the two commits and no branch the other
- **THEN** the first is moved, the second behind, and a push asks first
  [@test] crates/sync-core/src/commit_homes_test.rs (`a_commit_no_branch_has_is_still_dropped`)

#### Scenario: A commit of someone else
- **WHEN** another branch here has a copy of a commit of another author on the remote branch
- **THEN** that commit stays behind, as someone else's
  [@test] crates/sync-core/src/commit_homes_test.rs (`a_commit_of_someone_else_never_moves`)

#### Scenario: An unapplied branch has them
- **WHEN** an unapplied branch has the commits
- **THEN** they moved there, and the words say that it is unapplied
  [@test] crates/sync-core/src/commit_homes_test.rs (`an_unapplied_branch_is_a_home`)
  [@test] src/lib/remote-status.test.ts (`says where the user's commits a push takes off the remote branch moved to, never that it drops them`)

#### Scenario: The cost
- **WHEN** no commit of the user is left behind
- **THEN** nothing is read of the other branches; else they are read once for all of them
  [@test] crates/sync-core/src/process_budget_test.rs (`the_home_of_the_commits_a_push_would_drop_costs_one_walk`)

### Requirement: What is outgoing: Moved commits whose branch is gone are behind again

Once the branch the commits moved to is gone, they MUST be behind again, although neither the branch nor its remote
branch moved: at the next sync, and at once after the delete of an unapplied branch, which runs no sync. A push whose
plan counted them as moved MUST do nothing when that branch is gone as it runs.

#### Scenario: The next sync
- **GIVEN** a status remembered with moved commits
- **WHEN** their branch is gone and a sync runs, in the same process or a new one
- **THEN** they are behind
  [@test] crates/sync-core/src/commit_homes_test.rs (`a_home_that_is_gone_drops_its_commits_again`)

#### Scenario: The delete of an unapplied branch
- **WHEN** the unapplied branch they moved to is deleted
- **THEN** the branch and the stack branch show them behind at once
  [@test] crates/repository-model/src/table_test.rs (`the_delete_of_an_unapplied_branch_drops_the_commits_that_had_moved_to_it`)

#### Scenario: Gone between the plan and the push
- **WHEN** the branch is deleted after the plan and before the push
- **THEN** nothing is canceled, pushed or started, and the refusal names the branch that is gone
  [@test] crates/operations/src/land_execute_test.rs (`a_start_whose_push_replaces_commits_of_a_branch_that_is_gone_does_nothing`)

### Requirement: Push: A push of a branch whose commits moved says where they are

The status text MUST count the moved commits ("3 moved"), the push description MUST name the branches that have them
("3 commits moved to signing: the push takes them off this remote branch."), and the toast after the push MUST say
"replaced 3 moved commits" without a warning.

#### Scenario: The words of the push
- **WHEN** a push takes commits that moved off the remote branch
- **THEN** its status text, description and toast say so, and no word says that it drops them
  [@test] src/lib/remote-status.test.ts (`says where the user's commits a push takes off the remote branch moved to, never that it drops them`)
  [@test] src/lib/push-summary.test.ts (`says that a push of a branch whose commits moved to another branch replaced them, without a warning`)
