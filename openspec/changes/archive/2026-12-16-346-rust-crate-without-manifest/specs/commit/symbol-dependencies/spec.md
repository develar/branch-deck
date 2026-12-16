## MODIFIED Requirements

### Requirement: Summaries: A use in the item's own crate counts as before, and an unknown crate searches all

A use in the item's own crate MUST count as before. A file in a directory HEAD lacks (a module a commit deletes) MUST
be in the crate of its nearest directory HEAD has. A path of no known `Cargo.toml` (a crate Bazel builds without one,
a path of the baseline after the base) MUST be in the crate of the directory above its `src`, named by that directory
(`-` as `_`), as Bazel names a crate by its target. Where the crate is not known (`report`, `off`, a path outside a
`src` of no `Cargo.toml`), every file of the language MUST be searched.

#### Scenario: A free call in the same crate
- **WHEN** a commit removes a `pub` function and a file of its own crate calls it
- **THEN** that call is a use
  [@test] crates/trial-check/src/dangling_references_test.rs (`a_free_call_in_the_same_crate_is_a_use_with_removed_by_and_declared_in`)

#### Scenario: An item of a deleted module
- **WHEN** a commit deletes a module and its `pub(crate)` item, so that its directory is gone at HEAD
- **THEN** the file is in the crate of its nearest directory HEAD has, and the item is not searched in another crate
  [@test] crates/trial-check/src/dangling_references_test.rs (`a_crate_item_of_a_deleted_module_is_not_searched_in_another_crate`)

#### Scenario: A crate without a manifest
- **GIVEN** `code-gates`, a crate of no `Cargo.toml`, declares `pub(crate) fn check` in `src/markers.rs`, and `dist`,
  another crate, calls a `check` of its own in `src/main.rs` and `src/class_files/tests.rs`
- **WHEN** a branch deletes `markers.rs`, and a branch outside it moves the files of `dist` that call `check` into a
  third crate, so that HEAD lacks them and the tree of the first branch has them
- **THEN** the files of `dist` are not searched for `check`, with a manifest of `code-gates` or without one: the first
  branch needs nothing of the second
- **AND** a call of `markers::check` in `src/main.rs` of `code-gates`, which a branch outside removes, still dangles
  [@test] crates/trial-check/src/landing_gate_test.rs (`a_rust_item_removed_from_one_crate_dangles_in_no_file_of_another_crate`, `a_rust_item_dangles_where_a_branch_outside_removes_its_call_in_the_same_crate`)

#### Scenario: The crate is not known
- **WHEN** the mode is `report` or `off`, or a path outside a `src` has no `Cargo.toml`
- **THEN** every file of the language is searched
