## ADDED Requirements

### Requirement: Notes: brd notes names where the notes of a session go

`brd notes --holder <name>` MUST make the notes of that holder without a lease once, `holder-<name>/` with its record
in `notes` of the pool directory, and find them again from the shared checkout or any lease, moving `touched_at`, with
no link and nothing written in a checkout or `info/exclude`. Without `--holder` it MUST name the notes of the lease of
-C, and elsewhere be `invalid_arguments` that names `brd notes --holder <your name>`.

#### Scenario: The notes of a lead and its lanes
- **GIVEN** a lead in the shared checkout without a lease, and a lane in a lease
- **WHEN** the lead runs `brd notes --holder lead`, and the lane `brd notes --holder lead` in its lease
- **THEN** the first makes the notes in the pool directory, nothing changes in the shared checkout, and the second
  names the same `path` with `made: false`
- **AND** `brd notes` without `--holder` in the shared checkout is `invalid_arguments`
  [@test] crates/bd-lease/src/notes_test.rs (`a_session_without_a_lease_gets_notes_of_its_holder_that_its_lanes_share`)
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_notes_of_a_holder_are_made_once_and_found_again`)

#### Scenario: brd notes in a lease
- **WHEN** `brd notes` runs in a leased worktree without `--holder`
- **THEN** it names the notes of the lease, which `notes.local` links to
  [@test] crates/bd-lease/src/notes_test.rs (`brd_notes_in_a_lease_names_the_notes_of_the_lease`)

#### Scenario: brd notes writes no ref, config, index or working tree
- **WHEN** `brd notes --holder probe` runs
- **THEN** no ref, config, index, working tree or `info/exclude` changes, and the notes are in the pool directory
  [@test] crates/bd-cli/src/agent_help_test.rs (`read_only_commands_write_no_ref_config_index_or_working_tree`)

### Requirement: Notes: No brd before reads the notes of a holder

The record of the notes of a holder MUST have no `slot`, which every brd before requires, so none lists them or expires
them by the time of their first run.

#### Scenario: A brd before
- **GIVEN** the notes of a holder
- **THEN** their record has no `slot` and does not parse as the record a brd before requires, and the directory has
  its record beside it
  [@test] crates/lease-pool/src/lease_notes_test.rs (`a_brd_before_reads_no_record_of_the_notes_of_a_holder`)

### Requirement: Notes: brd lease notes lists the notes of a holder apart

`brd lease notes` MUST list the notes of holders without a lease in `holder_notes`, apart from `notes` of the leases,
found by `--holder`, by `--lease-id holder-<name>` and in the list of every note, with `--list` their files.

#### Scenario: The notes of a holder beside those of the leases
- **GIVEN** the notes of the holder `lead` and a lease of another holder
- **WHEN** `brd lease notes --holder lead --list`, `--lease-id holder-lead` and `brd lease notes` run
- **THEN** the first two name them in `holder_notes` with their files and `notes` empty; the last lists the lease in
  `notes` and them in `holder_notes`
  [@test] crates/bd-lease/src/notes_test.rs (`a_session_without_a_lease_gets_notes_of_its_holder_that_its_lanes_share`)

### Requirement: Notes: The holder of notes has a plain name

The holder of notes MUST be 1 to 64 lowercase ASCII letters, digits, `.`, `_` or `-`, a letter or a digit first and
last, else `invalid_arguments` and nothing made: no path, no flag, one spelling on a file system that ignores case.
Notes of that holder of another repository, in a pool directory that two share (`branchdeck.leasePool`), MUST be
refused (`invalid_arguments`) and kept as they are.

#### Scenario: A name that is no plain name
- **WHEN** `brd notes --holder` runs with `../up`, `Lead`, `two words` or a name of 65 characters
- **THEN** it is `invalid_arguments`, and no notes are made
  [@test] crates/lease-pool/src/lease_notes_test.rs (`a_holder_name_that_is_no_plain_name_makes_no_notes`)
  [@test] crates/bd-lease/src/notes_test.rs (`brd_notes_refuses_a_holder_that_is_no_plain_name`)

#### Scenario: Notes of that holder of another repository
- **GIVEN** a pool directory that two repositories share, and the notes of the holder `lead` of the other one
- **WHEN** `brd notes --holder lead` runs
- **THEN** it is refused, and the notes of the other stay as they are
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_notes_of_a_holder_of_another_repository_are_refused`)

### Requirement: Notes: The notes of a holder expire after their last use

The notes of a holder MUST expire `branchdeck.leaseNotesKeep` after their last use, the later of their last `brd notes`
and the newest write in them, deleted by `brd lease trim` (`expired_notes`, `returned_at` that last use; `--plan` only
names them) and the keeper of a host, never with `0`. The expiry MUST walk the notes only once their last
`brd notes` is past the keep, and stop at the first write that holds them. `brd lease disk` MUST count them.

#### Scenario: A write holds the notes
- **GIVEN** the notes of a holder whose last `brd notes` is past the keep, with a newer write in them
- **WHEN** they are expired before and after the keep of that write, and after a later `brd notes`
- **THEN** the write and the run each hold them for the keep, a plan deletes nothing, and then they go
  [@test] crates/lease-pool/src/lease_notes_test.rs (`the_notes_of_a_holder_expire_after_their_last_use`)
  [@test] crates/bd-lease/src/notes_test.rs (`the_notes_of_a_holder_expire_through_the_trim_after_their_last_use`)

#### Scenario: The disk report counts the notes of a holder
- **WHEN** a holder has notes and `brd lease disk` runs
- **THEN** its pool counts them in `notes_bytes`
  [@test] crates/bd-lease/src/notes_test.rs (`the_disk_report_counts_the_notes_of_a_holder`)

## MODIFIED Requirements

### Requirement: Error codes: The outputs match brd schema

The outputs MUST match `brd schema` (`lease_get`, `lease_pick`, `lease_return`, `lease_status`, `lease_adopt`,
`lease_clean`, `lease_reclaim`, `lease_trim`, `lease_disk`, `lease_notes`, and `notes` of `brd notes`).

#### Scenario: The outputs of the lease commands
- **WHEN** a command of `brd lease` prints its output
- **THEN** it matches its output of `brd schema`
  [@test] crates/bd-lease/src/lease_test.rs (`lease_outputs_match_the_schema`)
  [@test] crates/bd-lease/src/takeover_test.rs (`a_get_takes_over_an_idle_lease_whose_commits_landed`, `reclaim_returns_the_idle_leases_whose_work_landed_and_keeps_the_rest`)
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_get_that_must_add_a_slot_waits_for_the_one_that_adds_a_slot`)
  [@test] crates/bd-lease/src/lease_clean_test.rs (`clean_skips_a_busy_slot_and_a_dry_run_deletes_nothing`, `clean_leased_applies_only_the_cargo_rules_of_a_leased_slot`)
  [@test] crates/bd-lease/src/notes_test.rs (`a_session_without_a_lease_gets_notes_of_its_holder_that_its_lanes_share`)

#### Scenario: Every output in the schema
- **WHEN** `brd schema` runs
- **THEN** it lists every output
  [@test] crates/bd-cli/src/schema_test.rs (`schema_lists_every_output`)
