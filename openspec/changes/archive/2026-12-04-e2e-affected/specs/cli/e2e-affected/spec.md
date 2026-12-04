## ADDED Requirements

### Requirement: Links: A changed target reaches the tests its specs link

A changed path that a spec lists in its `targets:` MUST reach the tests that the test links of that spec name by
their titles, every test of a spec file whose title in a link is no literal (`${…}`), and every test of a spec file
whose leading `// @spec` header names the spec.

#### Scenario: A presenter of a spec
- **WHEN** a presenter that a spec lists changes
- **THEN** the selection holds the titles of the spec's links in their files, every test of a file of a template
  title and every test of a spec file whose header names the spec
- **AND** a `// @spec` line after the leading comments of a file is no header
  [@test] crates/spec-links/src/affected_test.rs (`a_changed_target_reaches_the_titles_its_specs_link_and_every_test_of_a_spec_file_whose_header_names_one`)

### Requirement: Links: A file no spec lists reaches its nearest owners

A changed file of the page or of the E2E tests that no spec lists MUST reach, through the imports of `src/` and
`tests/e2e/` (`@/` and relative), the nearest importing files that a spec lists, and the spec files that import it. A
changed file of a crate that no spec lists MUST reach the specs that list a file of its package.

#### Scenario: A module of the page and a helper of the tests
- **WHEN** a module that no spec lists changes, imported by a target that another target imports, and by a helper that
  a spec file imports
- **THEN** the walk stops at the nearest target, and the spec file that imports the helper runs whole
- **AND** a module that nothing imports reaches no test
  [@test] crates/spec-links/src/affected_test.rs (`a_file_no_spec_lists_reaches_the_nearest_targets_that_import_it_and_the_spec_files_that_import_it`)

#### Scenario: A file of a crate
- **WHEN** a Rust file that no spec lists changes
- **THEN** it reaches the specs that list a file of its package, and none for a package that no spec lists
  [@test] crates/spec-links/src/affected_test.rs (`a_rust_file_no_spec_lists_reaches_the_specs_that_list_a_file_of_its_package`)

### Requirement: Links: What every test runs is the whole suite

A change of what every test runs (the configuration of the run, the setup and the fixtures of the tests, the test
server and its repositories, the build and the dependencies of the page, the start of every window, the bindings), or
of a file that one of them imports, MUST select the whole suite, with why; a selection of most spec files MUST stay a
selection.

#### Scenario: The configuration, a helper the fixtures import, the test server, most spec files
- **WHEN** `playwright.config.ts`, a helper that the fixtures import or a file of the test server changes
- **THEN** the whole suite runs, and the selection names the first reason
- **AND** a helper that most spec files import selects them, not the whole suite
  [@test] crates/spec-links/src/affected_test.rs (`what_every_test_runs_is_the_whole_suite_and_so_is_a_file_it_imports_and_a_selection_of_most_files_stays_one`)

### Requirement: Links: A spec file runs itself and prose reaches no test

A changed spec file MUST run itself whole, a snapshot or a data file of the tests the spec files of its nearest
directory that has some, and a spec its own tests. Prose, a test of Vitest or of Rust, the shell of the app and the
scripts MUST reach no E2E test.

#### Scenario: A spec file, a snapshot, a spec
- **WHEN** a spec file, a snapshot of its directory or a spec changes
- **THEN** the spec file runs whole, the snapshot runs the spec files of its directory, and the spec its linked tests
  [@test] crates/spec-links/src/affected_test.rs (`a_spec_file_runs_itself_a_snapshot_the_spec_files_of_its_directory_and_a_spec_its_own_tests`)

#### Scenario: Prose, tests, the shell and the scripts
- **WHEN** a doc, a change of OpenSpec, a test of Vitest or of Rust, a file of `src-tauri/` or a script changes
- **THEN** it reaches no E2E test, and a target of a spec without E2E tests says so
  [@test] crates/spec-links/src/affected_test.rs (`prose_a_test_of_vitest_or_rust_the_shell_the_scripts_and_a_spec_without_e2e_tests_reach_none`)

### Requirement: Run: The run takes the paths since the merge base and greps the titles

`pnpm e2e:affected` MUST take the paths that differ from the merge base of HEAD and `master` (or `--base <rev>`) in
its commits, the index, the working tree and the untracked files, print each with what it reaches and why, then run
Playwright on the selected spec files with a `--grep` of their titles and every other argument; none selected, it runs
nothing and exits 0.

#### Scenario: The grep of a selection
- **WHEN** a selection runs some spec files whole and others by the titles of their links
- **THEN** the `--grep` names each whole file by its path from `tests/e2e/`, with `/` or `\`, and each title literally
  [@test] scripts/e2e-affected.test.mjs (`the grep of a selection names every file run whole by its path and the titles of a file run in part`, `a selection whose files all run whole needs no grep`)
