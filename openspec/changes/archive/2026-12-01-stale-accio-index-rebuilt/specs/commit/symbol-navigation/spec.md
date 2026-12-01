## RENAMED Requirements

- FROM: `### Requirement: The index is never built or waited for`
- TO: `### Requirement: A query never builds or waits for the index`

## MODIFIED Requirements

### Requirement: A query never builds or waits for the index

Nothing MUST run when accio is missing, and without a usable index of the repository accio MUST answer at once
(`--no-build`): a query never builds, waits for or refreshes an index. Its exit 3 (0 before accio 0.51.2) with the
answer `available: false` MUST be read as no index, with the reason of the answer, never as a failure.

#### Scenario: Accio is missing
- **WHEN** accio is not installed
- **THEN** nothing of accio runs

#### Scenario: Accio has no usable index of the repository
- **WHEN** accio cannot use an index of the repository
- **THEN** it answers at once (`--no-build`) that it has no index, with its reason, and exits 3
- **AND** the lookup answers no index with that reason, also of an accio that exits 0 with it, and of none when the
  answer does not parse
- **AND** the query builds, waits for or refreshes no index
  [@test] crates/file-diffs/src/accio_test.rs (`an_index_accio_cannot_use_answers_no_index_with_its_reason`)

#### Scenario: The renames of a subject
- **WHEN** the diffs of a subject ask accio of the names it renamed and accio cannot use an index of the repository
- **THEN** the query runs with `--no-build` and answers for each pair that it has no index, which the diffs read as no answer, never as "no use"
  [@test] crates/file-diffs/src/accio_test.rs (`the_renames_of_a_subject_are_asked_in_one_process`)
  [@test] crates/file-diffs/src/accio_test.rs (`renames_without_an_index_answer_no_index_and_a_canceled_query_is_killed`)

## ADDED Requirements

### Requirement: The app rebuilds a stale index once, below the app

A search of the app that meets a stale index of the repository (`state` `incomplete` or `unopenable` of `available:
false`, from an accio of `answers.unavailable` 1) MUST start one `accio index --quiet --layer` of it at the lowest
priority, once per repository and build of accio, its queries answering meanwhile that the index is being rebuilt. No
other index, and nothing of `brd`, MUST be rebuilt.

#### Scenario: A stale index
- **WHEN** a search of the app meets an index of the repository accio says is stale
- **THEN** one `accio index --quiet --layer --project <root>` runs at nice 19, however many queries meet it
- **AND** the queries answer that the index is being rebuilt while it runs
- **AND** a rebuild that left the index stale does not start again for the same build of accio
  [@test] crates/file-diffs/src/accio_test.rs (`a_stale_index_is_rebuilt_once_below_the_app_and_the_queries_meanwhile_say_so`)

#### Scenario: An index that is not stale, or a search that rebuilds none
- **WHEN** the index is missing, being built, of a newer accio or of no repository, accio says no state, or `brd` searches
- **THEN** no `accio index` runs and the reason is accio's
  [@test] crates/file-diffs/src/accio_test.rs (`an_index_that_is_not_stale_is_never_rebuilt`)
