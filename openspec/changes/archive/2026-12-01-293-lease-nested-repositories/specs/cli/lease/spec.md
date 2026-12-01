## MODIFIED Requirements

### Requirement: Get: A slot whose add never finished is removed by the next get that adds a slot

A free slot whose add never finished (no name, never returned, no live lease) holds no work: a get that failed or died
after it registered the slot left it, its tree half written perhaps. No get MUST reserve it as free, run a `status` in
it, end a wait for the clones lock for it, or clone it. A get that holds the clones lock MUST remove each one as the
trim removes a free slot and name it (`removed_unfinished`), its own whose add failed too; one with a process in it
MUST stay (`busy`).

#### Scenario: No free slot but an unfinished one
- **WHEN** a get finds no free slot but one whose add never finished
- **THEN** it runs no `status` in that slot, removes it (its directory, its registration and its entry), names it in
  `removed_unfinished`, and adds a slot
  [@test] crates/bd-lease/src/unfinished_test.rs (`a_slot_whose_add_never_finished_is_removed_by_the_next_get_that_adds_a_slot`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_that_removes_an_unfinished_slot`)

#### Scenario: An add that fails under the clones lock
- **WHEN** the add of a new slot fails after its registration (its checkout, its clean)
- **THEN** the get removes the slot, its registration and its entry, fails with "the add of <path> failed, and the slot
  was removed", and leaves no branch of `-b`, so the same get passes once the cause is gone
- **AND** a get that fails after the clones lock (the pull of Git LFS, the seed, the branch) leaves the slot to the
  next get that adds a slot
  [@test] crates/bd-lease/src/unfinished_test.rs (`a_get_whose_add_fails_removes_its_slot_and_leaves_no_branch`)

#### Scenario: A process in the unfinished slot
- **WHEN** a process works in the unfinished slot
- **THEN** the slot stays, skipped as `busy`, and the new slot is not cloned from it
  [@test] crates/bd-lease/src/unfinished_test.rs (`an_unfinished_slot_with_a_process_in_it_stays_and_is_no_template`)

#### Scenario: The next slot of the pool
- **WHEN** the shrink or the eviction looks for the slot the next get takes
- **THEN** it passes over a slot whose add never finished
  [@test] crates/lease-pool/src/lease_test.rs (`a_slot_whose_add_never_finished_is_not_the_next_free_slot`)

#### Scenario: An adopt killed during its move
- **WHEN** `brd lease adopt --move` dies during the move of a worktree
- **THEN** the slot it recorded has the name of the worktree already, so no get removes it; an adopt of an older brd
  left it without one, and the get removes it
  [@test] crates/bd-lease/src/lease_test.rs (`the_first_record_of_an_adopt_with_move_names_its_slot`)

### Requirement: Get: A clone keeps only the ignored files of its template

The clone MUST get the `.git` file of a `worktree add --no-checkout --lock`, the template's index with the stat data of
the cloned files and refreshed with the default check, then `checkout --force --detach` to the source HEAD, the removal
of the untracked files and nested repositories (`clean -ffd`) and a clean `status`: of the template only its ignored
files reach the lease. The checkout MUST NOT write a tracked file that the clone kept unchanged.

#### Scenario: The local work of the template
- **GIVEN** a template with local changes, staged files, untracked files and ignored files
- **WHEN** the get clones it
- **THEN** only its ignored files reach the lease
  [@test] crates/bd-lease/src/lease_test.rs (`a_new_slot_is_a_clone_of_the_source_without_its_local_work`)

#### Scenario: A nested repository of the template
- **GIVEN** a template with an untracked nested repository (a `git init` inside it)
- **WHEN** the get clones it
- **THEN** the clean of the clone removes its copy, the slot is clean, and the template keeps its own
  [@test] crates/bd-lease/src/lease_test.rs (`a_clone_removes_a_nested_repository_of_its_source`)

#### Scenario: An unchanged tracked file
- **GIVEN** a tracked file of the template that the source HEAD does not change
- **WHEN** the get clones the template
- **THEN** the file of the slot keeps the birth time of the template, and a `status` that may write the index writes
  nothing
  [@test] crates/bd-lease/src/lease_test.rs (`a_clone_keeps_the_cloned_files_that_the_checkout_does_not_change`)

#### Scenario: The stat data without a hash
- **WHEN** the clone kept the mtime, the size and the mode of the file of an entry, and the entry is not racy
- **THEN** the entry takes the ctime, the device, the inode, the owner and the group of the file without a hash
- **AND** a symbolic link takes the stat data of the link itself, not of its target
- **AND** the index of a SHA-256 repository is read with its object ids of 32 bytes and its SHA-256 checksum
- **AND** a racy entry, an entry of another size, a split index, a sparse index or an unknown extension is left to the
  refresh, which hashes it; the extensions that cache stat data are dropped
  [@test] crates/git-ops/src/cloned_index_test.rs (`the_stat_data_of_the_copied_files_goes_into_the_index_without_a_hash`, `a_symbolic_link_takes_the_stat_data_of_the_link_and_not_of_its_target`, `a_sha256_index_takes_the_stat_data_of_the_copied_files`, `a_racy_entry_and_a_changed_file_are_left_to_the_refresh`, `a_stat_cache_goes_and_an_index_it_does_not_know_stays`)

#### Scenario: A prune while the clone is away
- **WHEN** a `worktree prune` runs beside the clone, the user's or a gc's
- **THEN** it never deletes the registration, which is unlocked once the clone is at its path
  [@test] crates/git-ops/src/lease_slot_test.rs (`a_prune_while_a_cloned_slot_is_away_keeps_its_registration_until_the_unlock`)

### Requirement: Get: The branch option creates the branch in the slot

`--branch <name>` (`-b`) MUST create the branch at the source HEAD and check it out in the slot, as the last git of the
get, after its detached checkout and its seed, in one ref transaction with HEAD (`attach_new_branch`), so a get that
fails leaves none; a branch that exists, also one made beside the get since its check, MUST be `branch_exists` (exit
4), an invalid name `invalid_arguments` (exit 2).

#### Scenario: A lease on a new branch
- **WHEN** a get runs with `-b` and a new name
- **THEN** the slot has the branch checked out at the source HEAD, and the branch stays after the return
  [@test] crates/bd-lease/src/lease_test.rs (`a_lease_on_a_new_branch_keeps_the_branch_after_the_return`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_of_a_new_slot_by_a_clone_on_a_new_branch`)

#### Scenario: A get that fails
- **WHEN** a get with `-b` fails after it reserved its slot (the add of a new slot, the pull of Git LFS)
- **THEN** no branch of that name exists
  [@test] crates/bd-lease/src/unfinished_test.rs (`a_get_whose_add_fails_removes_its_slot_and_leaves_no_branch`)
  [@test] crates/bd-lease/src/lfs_test.rs (`a_new_slot_whose_lfs_pull_failed_is_never_reused`)

#### Scenario: A branch that exists or an invalid name
- **WHEN** the branch exists, or its name is invalid
- **THEN** the get fails with `branch_exists` (exit 4), or `invalid_arguments` (exit 2)

### Requirement: Return: Every discard of a slot removes the untracked files in passes

Every discard of a slot (a return, a takeover, a reclaim, the give-back of a host slot) and the clean of a clone MUST
remove the untracked files so: a `status` in the untracked mode of the repository lists them, with none no `clean`
runs, and after a `clean` one more `status` MUST find none (at most four passes), else it fails naming a path. The
clean of a clone MUST run `clean -ffd`, which removes its nested repositories; a discard `clean -fd`, which keeps the
holder's, which no patch keeps.

#### Scenario: The clean of a clone
- **WHEN** a template has an untracked `.gitignore`
- **THEN** the clone is clean
  [@test] crates/bd-lease/src/lease_test.rs (`a_clone_of_a_template_with_an_untracked_gitignore_is_clean`)

#### Scenario: A nested repository in a clone and in a discard
- **WHEN** a cloned slot or a discarded one holds an untracked nested repository
- **THEN** the clean of the clone removes it, and the discard keeps it and fails naming its path
  [@test] crates/git-ops/src/lease_slot_test.rs (`the_clean_of_a_clone_removes_a_nested_repository_and_a_discard_names_it`)

#### Scenario: The git of a discard
- **WHEN** a host slot is given back, or a new slot is cloned
- **THEN** the discard runs its `status` and runs no `clean` when it lists none
  [@test] crates/bd-cli/src/process_budget_test.rs (`the_host_slots_lend_give_back_and_shrink`, `a_lease_get_of_a_new_slot_by_a_clone`)

## ADDED Requirements

### Requirement: Get: A clone leaves out the linked worktrees and the pool inside its template

A clone MUST leave out whole, untracked or ignored, the linked worktrees of the repository inside its template, as the
`gitdir` files of the admin directories name them (read without git, for each clone), and the pool when it lies inside
the template: the copy of a linked worktree names the admin directory of the original, so a git in it would write the
index and HEAD of that worktree. A path left out whole MUST win over the `except` entries of a rule.

#### Scenario: A linked worktree inside the source
- **WHEN** the source holds a linked worktree of the repository, untracked (`.claude/worktrees/<name>`, where Claude
  Code makes them) or ignored
- **THEN** the clone leaves it out, the get passes, the slot is clean, and the worktree of the source stays registered
  with its index
- **AND** a worktree whose directory is gone, one outside the template and the template itself are none
  [@test] crates/bd-lease/src/lease_test.rs (`a_clone_leaves_out_the_linked_worktrees_inside_its_source`)
  [@test] crates/git-ops/src/lease_slot_test.rs (`the_worktrees_under_a_directory_are_those_its_admin_directories_name_below_it`)

#### Scenario: A path left out whole and by a rule
- **WHEN** a path is left out whole and by a rule with `except` entries
- **THEN** it is left out whole, in either order
  [@test] crates/lease-pool/src/clone_dir_test.rs (`a_path_left_out_whole_wins_over_its_kept_entries_in_either_order`)

#### Scenario: Another nested repository
- **WHEN** the template holds a nested repository that is no worktree of the repository
- **THEN** it is cloned, and the clean of the clone removes it when it is untracked; an ignored one stays as warm output,
  as an ignored worktree of another repository does
