## MODIFIED Requirements

### Requirement: Fan-in: Without a usable index the usages are null and the note says why

Without accio, or without a usable index of the repository, the `usages` MUST be `null` and `index_note` MUST say why:
"accio is not installed", else the reason accio gives, or explain a format mismatch without the shard path. A plan MUST
never build, wait for or refresh an index itself: every query runs with `--no-build`; in the app a stale index is
rebuilt beside it ([Symbol Navigation](../../commit/symbol-navigation/spec.md)).

#### Scenario: Without an index
- **WHEN** accio is not installed or has no index of the repository
- **THEN** the `usages` are `null` and `index_note` says "accio is not installed", else the reason accio gives ("no index of this repository", "accio is building the index of this repository")
- **AND** every query runs with `--no-build`
  [@test] crates/review-plan/src/fan_in_test.rs (`without_an_index_the_usages_are_missing_and_the_note_says_why`)
  [@test] crates/file-diffs/src/accio_test.rs (`an_index_accio_cannot_use_answers_no_index_with_its_reason`)

#### Scenario: An index of another format
- **WHEN** the index of the repository is from another accio than `<executable>`
- **THEN** a newer one says "the index of this repository is from a newer accio than <executable>: update accio"
- **AND** an older one says "the index of this repository is from an older accio than <executable>: run accio index", without the shard path
- **AND** in the app an older one accio says is stale is rebuilt, and the note says "accio is rebuilding the index of this repository; the review asks it again once it is built"
  [@test] crates/file-diffs/src/accio_test.rs (`an_index_format_mismatch_says_which_accio_version_to_run`)
  [@test] crates/file-diffs/src/accio_test.rs (`a_stale_index_is_rebuilt_once_below_the_app_and_the_queries_meanwhile_say_so`)

## ADDED Requirements

### Requirement: In the App: A plan that waits for a rebuild of the index is read again once it ends

A plan of a window whose index did not answer while the app rebuilds the index of the repository MUST be sent whole,
with its note, and read again once the rebuild ends, before the command ends; a newer plan of the window or its close
MUST end the wait, which then answers `canceled`.

#### Scenario: The rebuild ends
- **GIVEN** a window that asks a plan while the app rebuilds the index of the repository
- **WHEN** the rebuild ends
- **THEN** the window got the plan whole with the note, then the plan again with what the index answers now
  [@test] crates/app-api/src/reads/review_prefetch_test.rs (`a_window_whose_plan_waits_for_a_rebuild_of_the_index_gets_it_with_its_usages`)

#### Scenario: The window asks another plan
- **GIVEN** a plan that waits for the rebuild of the index
- **WHEN** its window asks another plan
- **THEN** the plan that waited answers `canceled`, and the newer one answers
  [@test] crates/app-api/src/reads/review_prefetch_test.rs (`a_newer_plan_of_the_window_ends_the_wait_for_the_rebuild`)
