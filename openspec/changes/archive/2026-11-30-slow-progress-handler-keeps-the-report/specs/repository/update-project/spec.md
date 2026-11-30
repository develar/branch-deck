## MODIFIED Requirements

### Requirement: Header: The progress is read from git's `--progress` lines, best effort

The progress MUST be read from `--progress` lines on stderr in the C locale (git has no machine-readable progress),
best effort: a line it doesn't know changes nothing, and nothing but the progress depends on it. The error of a failed
fetch MUST keep git's messages without the progress updates. A handler of the lines, however long it takes, MUST NOT
cost the output of git: after git exits its pipes are awaited half a second, counted only while the run waits.

#### Scenario: A line it doesn't know
- **WHEN** stderr has a line that is no known progress line
- **THEN** it changes nothing
  [@test] crates/sync-core/src/transfer_progress_test.rs (`other_lines_change_nothing`)

#### Scenario: The C locale
- **WHEN** the fetch runs
- **THEN** git runs untranslated, in the C locale
  [@test] crates/git-ops/src/remote_command_test.rs (`remote_command_runs_untranslated`)

#### Scenario: A failed fetch
- **WHEN** the fetch fails
- **THEN** its error keeps git's messages without the progress updates
  [@test] crates/git-executor/src/git_command_executor_test.rs (`failed_command_reports_messages_without_progress_updates`)

#### Scenario: A handler of the lines slower than the wait after git exits
- **WHEN** a handler of the progress lines takes longer than the half second the pipes are awaited after git exits
- **THEN** every line reaches it and the run gets the whole stdout of git: a push that the remote took is pushed
  [@test] crates/git-executor/src/git_command_executor_test.rs (`a_handler_slower_than_the_wait_after_git_exits_still_gets_every_line_and_the_report`)
  [@test] crates/operations/src/land_execute_test.rs (`a_rebuild_onto_a_new_baseline_while_the_push_sends_starts_on_the_pushed_commits`)
