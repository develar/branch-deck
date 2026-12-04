---
name: The affected E2E tests
description: Requirements for `pnpm e2e:affected`, which runs the E2E tests a change can reach by the targets, the test links and the `// @spec` headers of the specs and the imports of the page and the tests, and the whole suite for what every test runs.
style: plain-1
targets:
  - crates/spec-links/src/affected.rs
  - crates/spec-links/src/main.rs
  - scripts/e2e-affected.mjs
  - package.json
---

# The affected E2E tests

Status: Implemented
Date: 2026-12-04

## Purpose

The whole E2E suite runs 1,383 tests of 108 spec files, more than eight minutes on the developer Mac, and an iteration
on a few files of the page needs only the tests they can break. The repository already keeps the links from the code to
those tests: the `targets:` of every spec, its test links by the titles of the tests, the `// @spec` headers of the
spec files. `pnpm e2e:affected` follows them from the changed paths and runs what they reach; the whole suite stays the
check before landing.

## Goals

- One reader of the links: the parser of `pnpm lint:specs` (`crates/spec-links`), so a link it accepts selects its test.
- Every selection says, path by path, what it reached and why, and the whole suite says its reason.
- A change the links cannot narrow (the configuration, the setup, the test server, the start of the page) runs the whole
  suite rather than a guess.

## Non-goals

- A gate: a selection misses a test that breaks through a spec that lists not the changed file nor any file that
  imports it, and behaviour that reaches the page from a crate that no spec lists; `pnpm e2e` runs before landing.
- A smoke set when nothing is selected: the run before landing is the check.
- The reads of the Rust crates the test server links: a crate reaches the specs of its package, not those of the crates
  that depend on it.

## Requirements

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

## User Experience

- `pnpm e2e:affected [--base <rev>] [--print] [<playwright arguments>]`; `--base HEAD` takes only what is not committed.
- Each changed path on a line of stderr: `e2e:affected:   <path> → <n> spec file(s) | the whole suite | no E2E test:
  <why>`, then the selection (`<n> of the <total> spec files, <m> of them only the tests the links of their specs
  name:` and each file, with `(<k> test(s) by title)`), or `the whole suite of <total> spec files: <path>: <why>`, then
  the command, the grep as `--grep <<n> characters>`.
- Nothing selected: `no E2E test to run: no changed path reaches a spec file (the whole suite, `pnpm e2e`, stays the
  check before landing)`, exit 0.

## Testing / Local Run

- `cargo nextest run -p spec-links -E 'test(/affected/)'`, `node --test scripts/e2e-affected.test.mjs`.
- `pnpm e2e:affected --print` on a change, then without `--print`.

## Measurements

- One selection of this repository (the specs, 1,148 files of the page and the tests): about 0.3 s of CPU on the
  developer Mac (2026-12-04).
- Each of the 1,148 TypeScript files of `src/` and `tests/e2e/` changed alone: 217 tests of Vitest and 33 other files
  reach no E2E test, 53 the whole suite (by `WHOLE` or an importer of it), the rest a selection: 271 of 1–5 spec files,
  219 of 6–15, 193 of 16–30, 124 of 31–54, 38 of 55 or more.
- The files of `src/` of the 25 commits of master before 1c3c84849 that touched `src/presenters` or `src/components`,
  `src/lib/bindings.ts` aside (the iteration on the page after the backend is done): the whole suite for 2
  (`src/index.css`), 2–959 of the 1,383 tests for the others (median 580); a presenter of the review 62 tests of 9
  spec files, which ran in 2.3 min against 8.3 for the suite. The selections held 50 of the 52 spec files those
  commits changed.

## References

- [Checks](../../../../docs/contributing/checks.md) ("The affected E2E tests")
- [Writing E2E Tests](../../../../docs/contributing/e2e-tests.md)
- [The check of the specs](../specs-lint/spec.md)
