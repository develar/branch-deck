## MODIFIED Requirements

### Requirement: What is outgoing: A push outside the sync reads the ancestors only when needed

The sync knows the commits of the ancestors; a push outside it MUST read them from the parent's virtual branch, only
while the remote lacks a commit of the branch or of its ancestors or has one the branch lacks; the baseline MUST be
read only while commits are left dropped, one walk more. A branch the sync built without a remote branch MUST take no
walk: its unpushed commits are the commits the sync built.

#### Scenario: The walks a remote status takes
- **WHEN** the remote status of a branch is computed
- **THEN** a remote branch that is the branch takes no walk but the push time
- **AND** the baseline is read, one walk more, only while commits are left dropped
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
