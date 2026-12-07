## MODIFIED Requirements

### Requirement: Get: A get of a free slot runs a fixed number of git processes

A get of a free slot MUST run a fixed number of git processes: the repository, the source HEAD, the pool config, one
`status` unless the proof of the return spares it, and the HEAD of the slot, plus one `reset` when the slot is at
another commit. A return that finds the slot clean MUST run one `check-ignore` more on macOS, for its proof.

#### Scenario: The git of a get and a return
- **WHEN** a get leases a free slot and its return runs
- **THEN** they run the fixed processes
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_and_return`)

#### Scenario: A slot written since its return
- **WHEN** a tracked file of a free slot was written since its return, with the same content
- **THEN** the get runs the one `status` on macOS too, finds the slot clean and reuses it
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_of_a_slot_written_since_its_return`)

### Requirement: Get: A get prints each step on stderr as it starts

A get MUST print each step on stderr as it starts, with the time since the get began (`brd lease get: [<time>]
<step>`): the reserves, the waits, the stop of the Bazel servers, the replay of the file events of a slot, the `status`
of a slot, the delete of the trash, the clone, the refresh of its index, the checkout, the download of the files of
Git LFS and the seed. The JSON goes to stdout at the end, its `steps` each with when it started (`at_ms`).

#### Scenario: The steps of a get
- **WHEN** a get runs
- **THEN** its steps arrive on stderr in order and the JSON on stdout at the end
- **AND** the core tells the same steps to its caller (`LeaseGetParams::progress`)
- **AND** the answer lists them in that order, each with when it started
  [@test] crates/bd-lease/src/clones_lock_test.rs (`the_steps_of_a_get_arrive_in_order`)

#### Scenario: A step names when it started
- **WHEN** a step starts 3 min 12 s after the get began
- **THEN** its line is `brd lease get: [3 min 12 s] <step>`, so a slow step shows in the gap to the next line
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_step_on_stderr_names_when_it_started`)

## ADDED Requirements

### Requirement: Get: A return that finds the slot clean records its proof

On macOS a return whose `status` found nothing MUST record a proof of the clean slot: the mark of the event log of the
volume taken before that `status`, the mark of the slot, the stat of its index after the `status` and of `info/exclude`
before it, and the paths it changes itself (its clean rules, the seeded paths, `notes.local`) that git ignores, from
one `check-ignore`. A return that found changes, a host slot and a write of the index meanwhile MUST record none.

#### Scenario: The proof of a clean return
- **WHEN** a return finds the slot clean and deletes an ignored tree by its clean rules
- **THEN** the proof names that tree as `out/dev-run/` and the link of the notes as `notes.local`
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_free_slot_proven_clean_since_its_return_is_leased_without_a_status`)
  [@test] crates/lease-pool/src/lease_test.rs (`a_return_names_what_git_ignores_of_what_it_changes`)

#### Scenario: A return that discards changes
- **WHEN** a return with `--confirm-preserved` discards the changes of the slot
- **THEN** it records no proof, and the next get runs the `status`
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_return_that_discards_changes_records_no_proof`)

### Requirement: Get: A free slot proven clean since its return is leased without a status

A get MUST skip the `status` of a reserved free slot when the proof of its return holds: no file event under the slot
since the mark falls outside the paths the proof names as ignored, no ignore file changed, and the marks of the slot,
its index and `info/exclude` are as the proof recorded them. The replay MUST run outside the pool lock, as the step
`ProveClean` ("looking for file events in <slot> since its clean return").

#### Scenario: No event since the return
- **WHEN** a get reserves a free slot whose return recorded a proof and nothing changed since
- **THEN** the get runs no `status`: its steps are the reserve, `ProveClean` and the checkout
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_free_slot_proven_clean_since_its_return_is_leased_without_a_status`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_and_return`)

#### Scenario: Elsewhere than macOS
- **WHEN** a get reuses a free slot on Linux or Windows, which keep no event log
- **THEN** the return recorded no proof, and the get runs the `status`
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_free_slot_proven_clean_since_its_return_is_leased_without_a_status`)

### Requirement: Get: A change the proof does not cover runs the status

The proof MUST NOT hold, and the get MUST run the `status`, after a file event outside the ignored paths, an event on a
`.gitignore` outside an ignored tree, a lost subtree or a mount under the slot, a move of HEAD or its reflog, a change
of the index, `info/exclude` or the global ignore file, a refusal of the history or its deadline, and at once for a
mark more than 15 million events old. An event under an ignored tree, a `.gitignore` there too, MUST refuse nothing.

#### Scenario: Each change by its reason
- **WHEN** a write outside the ignored paths, a `.gitignore`, a `git add`, a commit, a change of `info/exclude` or of
  the global ignore file, or a mark from the future comes after the return
- **THEN** the proof refuses with that reason and the get runs the `status`
- **AND** a write under the ignored tree, a `.gitignore` there too, refuses nothing: git reads no file in an ignored
  directory
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_change_since_the_return_runs_the_status`)
  [@test] crates/lease-pool/src/lease_test.rs (`an_event_refuses_the_proof_unless_the_return_left_its_path_ignored`)

#### Scenario: A mark too old to replay
- **GIVEN** the mark of the proof lies more than 15 million events behind the event log, whose replay would take longer
  than its deadline of 2 s
- **WHEN** a get reserves the slot
- **THEN** the proof refuses at once, with no replay, and the get runs the `status`
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_change_since_the_return_runs_the_status`)

### Requirement: Get: The proof records the global ignore file of git

The return MUST record in the proof the path and the stat of the global ignore file of git, as its one read of the
config names it: `core.excludesFile`, else `$XDG_CONFIG_HOME/git/ignore`, else `~/.config/git/ignore`. The get MUST
compare only that stat, read no config, and run the `status` when it moved.

#### Scenario: The global ignore file of the config
- **GIVEN** the config names a file as `core.excludesFile`
- **WHEN** a return records its proof
- **THEN** the proof names that file with its stat, and a change of it makes the next get run the `status`
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_free_slot_proven_clean_since_its_return_is_leased_without_a_status`, `a_change_since_the_return_runs_the_status`)

### Requirement: Get: The replay of a proof reads the events up to a cookie

The replay MUST read on after the history until the event of a cookie file that it writes in `.cookies` of the pool
directory once its stream runs, and delete the cookie after it. The log names the events of a stream in the order of
their ids, so a write that returned before the get is named even when the log had not shown it as the history ended.
No cookie by the deadline is a late history.

#### Scenario: A write right before the get
- **WHEN** a file of a free slot is written right before the get
- **THEN** the replay names it, and the get runs the `status`
  [@test] crates/fs-walk/src/changes_test.rs (`a_replay_up_to_now_names_a_write_right_before_it`)
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_change_since_the_return_runs_the_status`)

### Requirement: Get: The proof lives until the next get of the slot

The reserve of a free slot MUST take its proof out of the state, whether it holds or not, so a leased slot has none and
every return writes its own; a clean of a free slot MUST drop it too.

#### Scenario: The get takes the proof
- **WHEN** a get reserves a free slot with a proof
- **THEN** the state holds no proof of the slot after it
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_free_slot_proven_clean_since_its_return_is_leased_without_a_status`)
