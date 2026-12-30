## MODIFIED Requirements

### Requirement: serve: A run of an artifact set lays out its files before its heavy turn

A run of an artifact set MUST wait for its objects in the phase `artifacts`, before its heavy turn and its lend: up to
30 min, and up to 2 min without a chunk of one (`artifacts_missing`). It MUST copy each into
`runs/<run>/artifacts/<path>`, never link it, and make the links of the set last. The tree goes at the end of the run.
No upload MUST run beside an exclusive run: the run waits for it first, in the step `exclusive`, then holds the next back.

#### Scenario: The files of a run
- **WHEN** a run of an artifact set starts and its client sends the objects after the start
- **THEN** its command finds a copy of each file under `BD_HOST_ARTIFACTS`, the executable ones executable, and its
  phases are `artifacts`, then those of a run that is not heavy
- **AND** a write of the command to its copy leaves the object as it was, and the tree goes at the end of the run
  [@test] crates/host-agent/tests/serve/artifacts.rs (`a_run_finds_the_copies_of_its_objects_in_bd_host_artifacts_and_the_tree_goes_at_its_end`)
  [@test] crates/host-agent/src/objects_test.rs (`the_tree_of_a_run_is_a_copy_of_its_objects_that_the_run_may_change`)

#### Scenario: Objects that never come
- **WHEN** no object of the set comes for 2 min, or the set is not whole within 30 min
- **THEN** the run ends with `artifacts_missing` before its heavy turn and its slot, and nothing ran
  [@test] crates/host-agent/tests/serve/artifacts.rs (`a_run_whose_objects_never_come_ends_with_artifacts_missing_before_its_slot`)
  [@test] crates/host-agent/src/objects_test.rs (`a_set_whose_objects_do_not_come_ends_with_artifacts_missing`)

#### Scenario: A set in a listing
- **WHEN** a start names the listing of a set of more than 4096 files with links and empty directories
- **THEN** its command finds every file, link and directory, and the store keeps the listing and the objects that it
  names while the run goes on
  [@test] crates/host-agent/tests/serve/artifacts.rs (`a_run_of_a_listing_finds_a_tree_of_any_size_with_its_links`)
  [@test] crates/host-agent/src/objects_test.rs (`a_listing_lays_out_links_and_empty_directories_and_its_objects_stay_for_the_run`)

#### Scenario: A set that cannot be laid out
- **WHEN** a set names a path outside it or not in its one form, one path twice or inside a file or a link of the set, or
  a name that is no SHA-256
- **THEN** the agent refuses the start with `bad_request`, or ends the run with it when the set came in a listing
  [@test] crates/host-link/src/proto_test.rs (`a_listing_holds_a_set_whose_paths_go_through_no_link`)
  [@test] crates/host-link/src/proto_test.rs (`an_artifact_set_names_inner_paths_once_and_its_objects_once_each`, `the_artifact_set_is_an_optional_field_of_a_start_and_a_spec_without_it_parses`)

#### Scenario: The files of a run and a measurement
- **WHEN** a run of an artifact set starts while an exclusive run holds the host
- **THEN** it says `waits <time> for a measurement: …`, and `TakesFiles` answers with heartbeats until the exclusive run
  ended, then `Done`; for a run that ended before it answers `artifacts_missing`
- **AND** an exclusive run that comes during the upload waits for it, and names the run as `takes the files of its
  artifact set, then <command>`
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_run_of_an_artifact_set_takes_its_files_after_a_measurement_and_holds_the_next_one_back`)

### Requirement: run: --artifacts sends the prebuilt files that the host lacks

`run --artifacts <path>` MUST take a directory, whose content is the set, or a manifest, a JSON array of `{"path",
"file"}`, each file or directory relative to the manifest. The client MUST hash each file by its SHA-256 before the start
and send beside the pack only the objects that the host lacks (`HaveObjects`), each once in a zstd stream. A set has no
limit of its size or count. A path that is neither, or a set that cannot be read or laid out, MUST refuse with `usage`.

#### Scenario: A run of a set whose host has some objects
- **WHEN** a run of a set of two binaries of one content and a file that the host has goes
- **THEN** the start carries the set, the client asks for the objects once and sends the binary alone, and the phases
  of the client are `hash` first and `objects`
- **AND** to a host that has every object it sends none
  [@test] crates/host-client/src/run_test.rs (`a_run_of_an_artifact_set_sends_only_the_objects_that_the_host_lacks`)
  [@test] crates/host-client/src/artifacts_test.rs (`a_manifest_names_the_files_of_the_set_and_each_gets_its_sha256`)

#### Scenario: The command of a run of artifacts
- **WHEN** `brd-host run <alias> --artifacts <manifest> -- <command>` runs a tool of the set
- **THEN** the command finds the tool under `$BD_HOST_ARTIFACTS` and runs it, and a second run of it sends no object
  [@test] crates/bd-host/tests/cli.rs (`a_run_of_artifacts_finds_them_on_the_host_and_another_tree_refuses_with_tree_changed`)

#### Scenario: A directory
- **WHEN** `brd-host run <alias> --artifacts <directory>` goes, or a manifest names a directory
- **THEN** the command finds its whole content at the root of `$BD_HOST_ARTIFACTS`, or below the path of its entry, with
  its links as they are, never followed, its executable bits and its empty directories
- **AND** a run after an edit of one file sends that file and the listing alone
  [@test] crates/bd-host/tests/cli.rs (`a_run_of_a_directory_finds_its_content_with_its_links_and_an_edit_sends_one_file`)
  [@test] crates/host-client/src/artifacts_test.rs (`a_directory_is_a_set_with_its_links_and_empty_directories`)

#### Scenario: Many small files
- **WHEN** the host lacks many small objects of a set and its agent has the feature `artifact_trees`
- **THEN** the start names the listing of the set alone, the listing goes before the objects, and the small objects share
  a stream
- **AND** an agent without the feature gets the set in the start and one object a stream
  [@test] crates/host-client/src/run_test.rs (`an_agent_of_artifact_trees_gets_the_listing_first_and_the_small_objects_in_one_stream`)
  [@test] crates/host-client/src/artifacts_test.rs (`small_objects_share_a_parcel_and_an_older_agent_gets_one_at_a_time`)

#### Scenario: A long upload
- **WHEN** the upload of the objects takes longer than 10 s
- **THEN** a line every 10 s says how much of it went
  [@test] crates/host-client/src/run_test.rs (`a_long_upload_of_an_artifact_set_says_how_far_it_is`)

#### Scenario: A file that changes during the upload
- **WHEN** a file of the set is not as its hash found it when the upload reads it
- **THEN** the upload ends with an error that names the file, and the store gets no part of its stream
  [@test] crates/host-client/src/artifacts_test.rs (`the_contents_of_a_parcel_end_with_an_error_at_a_file_that_changed`)

#### Scenario: A manifest of another shape
- **WHEN** the manifest is no JSON array of `{"path", "file"}`, names a file that cannot be read, a path outside the set
  or one path twice
- **THEN** the run refuses with `usage`, and nothing goes to the host
  [@test] crates/host-client/src/artifacts_test.rs (`a_manifest_of_another_shape_or_a_missing_file_refuses_with_usage`)

#### Scenario: A measurement holds the files back
- **WHEN** the agent has the feature `artifact_hold`
- **THEN** the client asks `TakesFiles` after the start and sends no file before its answer; after 2 s it says once that
  the files go once no measurement holds the host
- **AND** a call whose `--max` ends in that wait cancels the run and refuses with `slot_timeout` (75): nothing ran
  [@test] crates/host-client/src/run_test.rs (`a_measurement_holds_the_files_back_and_the_max_of_the_call_ends_that_wait`)

### Requirement: wait: wait says each state of the run as it changes

A wait MUST watch the run on one connection (`Request::Watch`), and ask for `Request::Runs` every 5 s only of an agent
without the feature `watch`. It MUST say one line `brd-host: <hh:mm:ss> run <run> <state>` for each state it sees,
the first at once, and nothing else. The state comes from the ended steps and the heavy turn that `Reply::Runs` of any agent carries, as
the table below names it.

#### Scenario: A wait from the heavy turn to the end
- **WHEN** a heavy run goes from the heavy turn through its slot and its command to its end during one wait
- **THEN** the wait says one line for each state it saw, with the local time
- **AND** it says neither the output of the run nor the lines of the heavy turn
  [@test] crates/host-client/src/wait_test.rs (`a_wait_says_each_state_of_the_run_then_takes_its_log_fetches_and_forgets_it_by_its_record`)
  [@test] crates/host-client/src/state_test.rs (`the_state_of_a_run_comes_from_its_ended_steps_and_the_heavy_queue`)

#### Scenario: One connection of a watch
- **WHEN** the agent has the feature `watch`
- **THEN** the wait opens one `Request::Watch` and asks no `Runs`; the agent answers `Reply::Runs` of the run and the
  heavy turn at once, again at each change of the files of the run and at least every 5 s, and once with its end,
  after which it closes the connection; a run that it does not keep refuses with `unknown_run`
- **AND** a watch whose link breaks opens another one and says each state once; past the `--max` the wait leaves with
  `still_running` and drops the connection
  [@test] crates/host-client/src/wait_test.rs (`a_wait_watches_the_run_on_one_connection_when_the_agent_can`, `a_watch_whose_link_breaks_watches_again_and_says_each_state_once`, `a_watch_past_the_max_leaves_the_run_going_with_still_running`)
  [@test] crates/host-agent/tests/serve/follow.rs (`a_watch_says_the_state_of_a_run_on_one_connection_until_its_end`)

#### Scenario: A wait for a run of an artifact set
- **WHEN** a run of an artifact set waits for its files in its phase `artifacts`
- **THEN** its info says that it has a set (`RunInfo::artifacts`, `false` from an older agent), and the wait says that it waits for the files of its set, not for a host
  slot; once `artifacts` ended, its states are those of any run
  [@test] crates/host-client/src/state_test.rs (`the_state_of_a_run_comes_from_its_ended_steps_and_the_heavy_queue`)
  [@test] crates/host-agent/tests/serve/artifacts.rs (`a_run_whose_objects_never_come_ends_with_artifacts_missing_before_its_slot`)

| The run | State |
|---|---|
| else of an artifact set, before `artifacts` ended | `waits for the files of its artifact set on <alias>` |
| in the queue of the heavy turn, behind `n` runs | `waits for the heavy turn of <alias>, <n> runs ahead: …` (`first in its queue`, `1 run ahead`) |
| of an artifact set before `artifacts` ended, or not heavy before `exclusive` ended, while an exclusive run holds the host | `waits for the end of a measurement that holds <alias>` |
| else, before `slot` ended | `waits for a host slot of <alias>` |
| `slot` ended | `checks out its commit and prepares on <alias>` |
| `prepare` ended | `runs its command on <alias>` |
| `command` ended | `ended its command; <alias> stages its files` |
| the run ended | `ended on <alias>` |
