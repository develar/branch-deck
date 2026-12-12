## MODIFIED Requirements

### Requirement: What is outgoing: A push outside the sync reads the ancestors only when needed

The sync knows the commits of the ancestors; a push outside it MUST read them from the parent's virtual branch, only
while the remote lacks a commit of the branch or of its ancestors or has one the branch lacks; the baseline MUST be
read by author only while commits are left dropped, one walk more. A remote commit without a copy in the branch or its
ancestors MUST be looked for in the history above the remote branch by its paths, then by its patch id, never by the
patch ids of every baseline commit above the remote branch: one walk limited to one path of each such commit, none
while every remote commit has a copy in the branch. A branch the sync built without a remote branch MUST take no walk:
its unpushed commits are the commits the sync built.

#### Scenario: The walks a remote status takes
- **WHEN** the remote status of a branch is computed
- **THEN** a remote branch that is the branch takes no walk but the push time
- **AND** a remote commit without a copy in the branch is looked for above the remote branch by one walk limited to its paths
- **AND** the baseline is read by author, one walk more, only while commits are left dropped
  [@test] crates/sync-core/src/detection_remote_status_test.rs (`one_walk_tells_what_is_behind_and_the_fast_forward`)

#### Scenario: A branch the sync built without a remote branch takes no walk
- **GIVEN** a sync that builds branches none of which has a remote branch, one stacked on another
- **WHEN** it computes their remote statuses
- **THEN** it runs no `rev-list`: the unpushed commits are the commits it built, the user's counted by author
- **AND** each status is the one the walk of a push outside the sync tells, the stacked branch without its parent's commits
  [@test] crates/sync-core/src/detection_remote_status_test.rs (`a_branch_the_sync_built_without_a_remote_branch_has_the_status_of_its_walk`)

#### Scenario: A push outside the sync reads the parent's virtual branch
- **GIVEN** a stacked branch whose parent was rebuilt
- **WHEN** a push outside the sync computes its status
- **THEN** it reads the commits of the ancestors from the parent's virtual branch, and tells the same as the sync
  [@test] crates/sync-core/src/detection_remote_status_test.rs (`a_child_of_an_amended_parent_is_restacked`)

### Requirement: What is outgoing: A remote commit the branch has only through the baseline is landed

A remote commit the branch has by content only through a commit of the baseline, none of its own or of the branches it
is built on above the baseline, MUST be landed too (`commitsLanded`; listed in `landedCommits` when a baseline commit
has its identity): the branch is not up to date and its push replaces them without `--force`, whether the trees differ
or not.

#### Scenario: A child rebuilt on the baseline after its parent landed
- **GIVEN** the parent of a stack landed by a rebase merge, the child rebuilt on the baseline, its remote branch still built on the old one with the parent's old commits
- **WHEN** the remote status of the child is computed
- **THEN** those commits are landed: a pull request from that remote branch shows the landed changes again, so the branch is not up to date
- **AND** its push replaces them without `--force`, whether the trees differ or not
  [@test] crates/sync-core/src/detection_remote_status_test.rs (`a_child_rebuilt_on_the_baseline_after_its_parent_landed_replaces_the_parents_old_copies`)
  [@test] crates/bd-remote/src/push_test.rs (`a_child_rebuilt_on_the_baseline_after_its_parent_landed_is_pushed`, `a_push_replaces_the_remote_commits_the_baseline_landed_without_force`)

#### Scenario: A branch only rebuilt on a newer baseline
- **GIVEN** a branch only rebuilt on a newer baseline, its ancestors too
- **WHEN** its remote status is computed
- **THEN** it stays up to date: the remote's copies of the parent's commits have their content in the parent, none landed
  [@test] crates/sync-core/src/detection_remote_status_test.rs (`a_child_of_a_reworded_parent_is_restacked`)

#### Scenario: The landed copies are found by their paths
- **WHEN** the remote status tells such landed copies
- **THEN** they are found by one walk of the history above the remote branch limited to their paths and by the patch ids of the commits of it with their paths; the baseline is read for the baseline commits of those copies, one walk, only when there are some
  [@test] crates/sync-core/src/detection_remote_status_test.rs (`one_walk_tells_what_is_behind_and_the_fast_forward`)

#### Scenario: A copy squash-merged by someone else far above the remote branch
- **GIVEN** a pushed commit that landed as a squash merge by someone else, between other baseline commits, and the branch rebuilt on that baseline with a new commit
- **WHEN** its remote status is computed
- **THEN** the remote commit is landed, counted and not listed (its baseline commit has another identity), and nothing is dropped
  [@test] crates/sync-core/src/detection_remote_status_test.rs (`a_remote_commit_squash_merged_by_someone_else_far_above_the_remote_base_is_landed`)
