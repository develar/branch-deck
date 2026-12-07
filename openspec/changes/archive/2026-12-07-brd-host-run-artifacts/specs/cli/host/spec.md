## ADDED Requirements
### Requirement: run: --artifacts sends the prebuilt files that the host lacks

`run --artifacts <manifest>` MUST read a JSON array of `{"path", "file"}`, each file relative to the manifest, hash each
file by its SHA-256 before the start and start the run with the set. Beside the pack it MUST ask the host which objects
it lacks (`HaveObjects`) and send only those, each once as a zstd stream (`PutObject`). A manifest of another shape, a
file that cannot be read or a set that cannot be laid out MUST refuse with `usage`.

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

#### Scenario: A manifest of another shape
- **WHEN** the manifest is no JSON array of `{"path", "file"}`, names a file that cannot be read, a path outside the set
  or one path twice
- **THEN** the run refuses with `usage`, and nothing goes to the host
  [@test] crates/host-client/src/artifacts_test.rs (`a_manifest_of_another_shape_or_a_missing_file_refuses_with_usage`)

### Requirement: run: A run of artifacts goes only to an agent of the feature on the platform of the client

A run of `--artifacts` MUST refuse before the start an agent without the feature `artifacts` with `predates`, and an
agent of another `os` or `arch` in its hello with `platform`, exit 75 each, so no older agent runs the command without
the files. In a set a member that does not fit MUST take no such run, the first one neither; when none fits, the run
MUST refuse with the code of the first member.

#### Scenario: An older agent and another platform
- **WHEN** a run of an artifact set goes to an agent without the feature `artifacts`, or to one of another system or
  processor
- **THEN** it refuses with `predates` or `platform`, exit 75, and the host got no start and no object
  [@test] crates/host-client/src/run_test.rs (`a_run_of_an_artifact_set_refuses_an_older_agent_and_another_platform_before_the_start`)
  [@test] crates/host-client/src/artifacts_test.rs (`only_an_agent_of_the_feature_and_of_this_platform_takes_an_artifact_set`)

#### Scenario: A set whose members do not fit
- **WHEN** a run of an artifact set goes to a set of hosts
- **THEN** a member that does not fit takes no run, the first one neither, and the line of the plan says why
- **AND** a set where none fits starts nothing and refuses with the `predates` or `platform` of its first member
  [@test] crates/host-client/src/choose_test.rs (`a_member_unfit_for_an_artifact_set_takes_no_run_of_one_the_first_neither`, `a_run_of_an_artifact_set_to_a_set_that_no_member_fits_refuses_with_the_first_one`)

### Requirement: run: --expect-commit refuses a run of another tree with tree_changed

`run --expect-commit <commit>` MUST compare the commit that the run ships with the one named and refuse another one with
`tree_changed`, exit 75, before it asks the host anything, so artifacts built of one tree never run with the sources of
another.

#### Scenario: A change after the snapshot
- **WHEN** a run of `--expect-commit` of the commit of `brd-host snapshot` goes, then the tree changes and the same run
  goes again
- **THEN** the first one runs, and the second refuses with `tree_changed`, exit 75, and nothing went to the host
  [@test] crates/host-client/src/run_test.rs (`a_run_of_another_tree_than_its_expected_commit_refuses_with_tree_changed`)
  [@test] crates/bd-host/tests/cli.rs (`a_run_of_artifacts_finds_them_on_the_host_and_another_tree_refuses_with_tree_changed`)

### Requirement: snapshot: snapshot prints the commit that a run of the working tree ships

`brd-host snapshot` MUST print the commit that `run` of the working tree of the checkout would ship now: HEAD of a clean
tree, else the commit of the working tree on it, the same for the same tree on the same HEAD, with the git of that
commit alone and no ref, index or file of the checkout changed.

#### Scenario: A clean and a changed tree
- **WHEN** `brd-host snapshot` runs in a clean checkout, then after a change of a file
- **THEN** it prints HEAD, then the commit of the changed tree, and the same commit again for the same tree
- **AND** its git is `rev-parse`, `log`, `config` and `status`, and for a changed tree `hash-object`, `fast-import` and
  the `update-ref` that drops its temporary ref
  [@test] crates/host-client/src/run_test.rs (`a_run_of_another_tree_than_its_expected_commit_refuses_with_tree_changed`)
  [@test] crates/bd-host/tests/cli.rs (`a_run_of_artifacts_finds_them_on_the_host_and_another_tree_refuses_with_tree_changed`)

## MODIFIED Requirements

### Requirement: run: The command line of run

`brd-host run` MUST take the alias of a host or the name of a set of hosts, the options of its synopsis and, after `--`, the command with its
arguments. `--fetch` MUST be repeatable, `--nice` MUST take 0 to 19, and `--max` and `--max-queue` a duration as `brd-host
wait` takes it.

#### Scenario: The synopsis of run
- **WHEN** a caller runs `brd-host run`
- **THEN** it takes this command line

```sh
brd-host run <alias|set> [--head] [--apply] [--fetch <dir>]... [--no-outputs] [--heavy] [--exclusive]
                  [--measure-as <class>] [--group <group>] [--nice <0-19>] [--repo <path>] [--affinity <key>]
                  [--max <duration>] [--max-queue <duration>] [--artifacts <manifest>] [--expect-commit <commit>]
                  [--report-fd <n>] -- <command> <args>
brd-host snapshot
```

### Requirement: The report of a run: The phases are the steps of both ends in their order

The steps MUST be `hash`, `pack`, `upload` and `objects` of the client; `artifacts`, `heavy`, `exclusive`, `git`, `slot`,
`pack_wait`, `checkout`, `prepare`, `command`, `measure` and `stage` of the host; `fetch` and `total` of the client. A run
that ends early has only the steps up to its last one; a step that a run does not need it does not have.

#### Scenario: The steps of a run
- **WHEN** a run goes through
- **THEN** its phases are `pack`, `upload`, `slot`, `pack_wait`, `checkout`, `prepare`, `command`, `measure`, `stage`,
  `fetch` and `total`, with `heavy` first of the host for a heavy run, and `git` only when it waited for an upgrade of
  git, and `hash`, `objects` and `artifacts` first of their ends for a run of an artifact set
- **AND** only a heavy run has `heavy`, only a run that is not heavy and waited for an exclusive run `exclusive`, and only
  a run of an artifact set `hash`, `objects` and `artifacts`
- **AND** `measure` is the measure of the cores outside the command: the cores of the host and the first look at the
  Bazel servers of the slot before it, the last sample and the record of the measure after it, so a volume that hangs
  those looks shows in a step and not in the gap before `total`
  [@test] crates/host-client/src/phases_test.rs (`the_phases_are_the_steps_of_both_ends_in_their_order`)
  [@test] crates/host-agent/tests/serve.rs (`serve_answers_a_run_on_the_loopback_with_a_real_pool`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`heavy_runs_of_the_host_run_one_at_a_time_and_a_run_that_is_not_heavy_goes_beside_them`)
  [@test] crates/bd-host/tests/cli.rs (`a_run_of_artifacts_finds_them_on_the_host_and_another_tree_refuses_with_tree_changed`)

#### Scenario: A run that ends early
- **WHEN** a run ends before its last step
- **THEN** its phases have only the steps up to its last one
  [@test] crates/host-client/src/phases_test.rs (`the_phases_are_the_steps_of_both_ends_in_their_order`)
