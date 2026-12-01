## MODIFIED Requirements

### Requirement: The fetch, the outputs and the changes: A path outside the fetch is skipped

A path that is absolute, has `..` or `\`, is outside those, or is inside a `.git` directory in any case (`.GIT`,
`.git.`, `git~1`) MUST be skipped, and the fetch then fails with `fetch_failed` (exit 255). A `:` in a part MUST be a
character of its name, as in the trace of a test `module::test`, but on a client on Windows, where it names a drive
or a stream of NTFS and the path is skipped.

#### Scenario: A path that the fetch must not write
- **WHEN** the agent names a path that is absolute, has `..` or `\`, is outside what the record asks for, or is inside
  a `.git` directory in any case (`.GIT`, `.git.`, `git~1`)
- **THEN** the fetch skips it and then fails with `fetch_failed` (exit 255)
  [@test] crates/host-client/src/fetch_test.rs (`a_fetch_takes_only_what_the_record_names_and_never_writes_through_a_link`)

#### Scenario: A path with a colon
- **WHEN** the agent names a path whose part has a `:`, such as `traces/sync_core::push_test::a_push/trace.json`
- **THEN** a client on macOS or Linux writes it under that name, and a client on Windows skips it
  [@test] crates/host-client/src/fetch_test.rs (`a_colon_in_a_fetched_path_is_a_character_of_its_name_but_on_windows`)
