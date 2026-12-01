## MODIFIED Requirements

### Requirement: In the App: A newer commit supersedes the read ahead in flight

A newer commit of the table of the same repository that moved a watched branch no open window shows, or whose table
no longer has a watched branch, MUST supersede the read ahead in flight: its queries of accio are killed, and the newer
one reads what is left to read. A commit that moved no watched branch, or only one an open window shows, MUST NOT
supersede it, and reads nothing: a sync runs on each focus of a window, and a cold query of the index costs minutes.

#### Scenario: A commit while a plan is read ahead
- **WHEN** a newer commit of the table of the same repository that moved a watched branch comes while a read ahead is in flight
- **THEN** its queries of accio are killed, and the newer one reads what is left to read
  [@test] crates/app-api/src/reads/review_prefetch_test.rs (`a_newer_commit_supersedes_the_read_ahead_in_flight`)

#### Scenario: A commit that moved no watched branch
- **WHEN** a commit of the table that moved no watched branch comes while a read ahead is in flight, as the sync on a focus of a window
- **THEN** the read ahead goes on, its query is not killed, and the plan is read once
  [@test] crates/app-api/src/reads/review_prefetch_test.rs (`a_commit_that_moved_no_watched_branch_leaves_the_read_ahead_in_flight`)

#### Scenario: A commit that moved only a branch a window shows
- **WHEN** a commit of the table moved only a branch an open window shows while another is read ahead
- **THEN** the read ahead of the other goes on, its query is not killed
  [@test] crates/app-api/src/reads/review_prefetch_test.rs (`a_commit_that_moved_only_a_branch_a_window_shows_leaves_the_read_ahead_in_flight`)
