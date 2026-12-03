## MODIFIED Requirements

### Requirement: Message editing: Rust groups the message as it was and as typed

Rust MUST group the message as it was and as typed (`preview_group`: the subject as git reads it, by `CommitGrouper`'s
rule with the stacked branches, issue groups and stack parents of the last grouping; the typed one once the typing
pauses, again when the commits of the table or their grouping change, `commitsRevision`, a catch-up of a reload
included): an explicit prefix, else the issue group of the subject's key, else the key.

#### Scenario: The group of a subject
- **WHEN** Rust groups a subject (`preview_group`)
- **THEN** its group is its explicit prefix, else the issue group of the subject's key, else the key
  [@test] crates/history-rewrite/src/commit_grouper_test.rs (`the_preview_of_a_subject_is_its_prefix_else_the_issue_group_of_its_key_else_the_key`)

#### Scenario: The typed message
- **WHEN** the user types a message
- **THEN** Rust groups the typed one once the typing pauses, and again when the commits of the table or their grouping
  change, also by the catch-up of a reload that ends no run
  [@test] src/model/store.test.ts (`ends the first sync once: a reload that installs the seed again after its end catches up from it and ends no run`)
