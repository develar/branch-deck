## RENAMED Requirements

- FROM: `### Requirement: run: A run of artifacts goes only to an agent of the feature on the platform of the client`
- TO: `### Requirement: run: A run of artifacts goes only to an agent that takes its set and to a host that runs its binaries`

## MODIFIED Requirements

### Requirement: run: --artifacts sends the prebuilt files that the host lacks

`run --artifacts <path>` MUST take a directory, whose content is the set, or a manifest, a JSON array of `{"path",
"file"}`, each file or directory relative to the manifest. A directory MUST keep its symbolic links as they are, never
followed, its executable bits and its empty directories. The client MUST hash each file by its SHA-256 before the start
and start the run with the set, which has no limit of its size or its count of files. Beside the pack it MUST ask the
host which objects it lacks (`HaveObjects`) and send only those, each once in a zstd stream: to an agent of the feature
`artifact_trees` the listing of the set first, then the small objects many in one stream (`PutObjects`), else one stream
an object (`PutObject`). An upload MUST say every 10 s how far it is. A path of another shape, a file that cannot be read
or changed after its hash, or a set that cannot be laid out MUST refuse with `usage`.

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
  its links, its executable bits and its empty directories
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

#### Scenario: A file that changes during the upload
- **WHEN** a file of the set is not as its hash found it when the upload reads it
- **THEN** the upload ends with an error that names the file, and the store gets no part of its stream
  [@test] crates/host-client/src/artifacts_test.rs (`the_contents_of_a_parcel_end_with_an_error_at_a_file_that_changed`)

#### Scenario: A manifest of another shape
- **WHEN** the manifest is no JSON array of `{"path", "file"}`, names a file that cannot be read, a path outside the set
  or one path twice
- **THEN** the run refuses with `usage`, and nothing goes to the host
  [@test] crates/host-client/src/artifacts_test.rs (`a_manifest_of_another_shape_or_a_missing_file_refuses_with_usage`)

### Requirement: run: A run of artifacts goes only to an agent that takes its set and to a host that runs its binaries

A run of `--artifacts` MUST refuse before the start with `predates`, exit 75, an agent without the feature `artifacts`,
which would run the command without the files, and an agent without `artifact_trees` for a set with a link, an empty
directory, a file over 2 GiB, more than 4096 files or paths too long for one message. It MUST refuse with `platform`,
exit 75, when the set has native binaries (Mach-O, ELF) of the `os` and `arch` of the client and none of those in the
hello of the agent; a set of data and scripts MUST go to any host. In a set a member that does not fit MUST take no such run, the first one neither; when none fits, the run
MUST refuse with the code of the first member.

#### Scenario: An older agent and another platform
- **WHEN** a run of an artifact set goes to an agent without the feature `artifacts`, or to one of another system or
  processor than its binaries
- **THEN** it refuses with `predates` or `platform`, exit 75, and the host got no start and no object
  [@test] crates/host-client/src/run_test.rs (`a_run_of_an_artifact_set_refuses_an_older_agent_and_another_platform_before_the_start`)
  [@test] crates/host-client/src/artifacts_test.rs (`only_an_agent_of_the_features_of_the_set_takes_it`)

#### Scenario: Data for a host of another platform
- **WHEN** a set without native binaries goes to a host of another system or processor, or one that has binaries of that
  host too
- **THEN** the run goes there
  [@test] crates/host-client/src/artifacts_test.rs (`a_set_goes_to_another_platform_unless_its_binaries_run_only_here`, `a_native_binary_names_its_platforms_by_its_header`)

#### Scenario: A set that an older agent cannot take
- **WHEN** a set of a link, of a file over 2 GiB or of more than 4096 files goes to an agent without `artifact_trees`
- **THEN** the run refuses with `predates`, which says why and names `brd-host upgrade <alias>`
  [@test] crates/host-client/src/artifacts_test.rs (`only_an_agent_of_the_features_of_the_set_takes_it`)
  [@test] crates/host-link/src/proto_test.rs (`a_set_of_any_size_can_be_laid_out_and_names_why_an_older_agent_cannot_take_it`)

#### Scenario: A set whose members do not fit
- **WHEN** a run of an artifact set goes to a set of hosts
- **THEN** a member that does not fit takes no run, the first one neither, and the line of the plan says why
- **AND** a set where none fits starts nothing and refuses with the `predates` or `platform` of its first member
  [@test] crates/host-client/src/choose_test.rs (`a_member_unfit_for_an_artifact_set_takes_no_run_of_one_the_first_neither`, `a_run_of_an_artifact_set_to_a_set_that_no_member_fits_refuses_with_the_first_one`)

### Requirement: serve: The object store keeps each object by the SHA-256 of its content

The agent MUST keep each object of the artifact sets in `~/.cache/brd-host/objects/<sha256>`, mode 0400.
`HaveObjects` MUST answer the objects that the store lacks. `PutObject` MUST decompress its zstd stream into a staged
file of its own and rename it into the store only with the size and the SHA-256 of the request, else refuse with
`bad_request`; an object that the store has MUST be read to its end and dropped. `PutObjects` MUST do so for many objects
whose contents come one after another in one stream, and store all of them or, when one does not match, none.

#### Scenario: An object and its repeat
- **WHEN** a client asks for an object that the store lacks, sends it, and asks again
- **THEN** the store has it, read-only, and the second `HaveObjects` names it no more, so a repeat sends nothing
- **AND** a second `PutObject` of it is read to its end and answers that the store has it already
  [@test] crates/host-agent/tests/serve/artifacts.rs (`an_object_goes_into_the_store_once_and_only_with_its_own_sha256`)
  [@test] crates/host-link/src/proto_test.rs (`the_requests_of_the_objects_and_their_reply_have_a_tagged_json_shape`)

#### Scenario: An object of another SHA-256 or size
- **WHEN** the stream of a `PutObject` decompresses to another SHA-256 or size than the request, or does not decompress
- **THEN** the agent refuses with `bad_request`, and the store keeps no part of it
  [@test] crates/host-agent/src/objects_test.rs (`an_object_goes_in_by_its_stream_with_its_size_and_sha256_only`)
  [@test] crates/host-agent/tests/serve/artifacts.rs (`an_object_goes_into_the_store_once_and_only_with_its_own_sha256`)

#### Scenario: Many objects in one stream
- **WHEN** a `PutObjects` names objects, one of them empty and one that the store has
- **THEN** the store has them all at the end of the stream
- **AND** a stream with one object of another SHA-256, one that ends early or one that goes on after its last object is
  refused with `bad_request`, and the store keeps none of its objects
  [@test] crates/host-agent/src/objects_test.rs (`the_objects_of_one_stream_go_in_together_or_none_does`)

#### Scenario: A staged object that a stop left
- **WHEN** the hourly cleanup finds a staged object older than an hour
- **THEN** it removes it
  [@test] crates/host-agent/src/objects_test.rs (`the_cleanup_removes_a_staged_object_that_a_stop_left`)

### Requirement: serve: A run of an artifact set lays out its files before its heavy turn

A run of an artifact set MUST wait for the objects of its set in the phase `artifacts`, before its heavy turn and its
lend: up to 30 min, and up to 2 min without a new object or a chunk of one (`artifacts_missing`). Then it MUST copy each
object into `runs/<run>/artifacts/<path>` with its executable bit, a copy and never a link to the object, make the empty
directories and last the links of the set, and the end of the run MUST remove the tree. A start that names the listing of
its set MUST wait for the listing first and take the set from it.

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
